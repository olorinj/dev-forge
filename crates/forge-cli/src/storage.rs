use crate::terminal::{log_err, log_info, log_ok, log_warn};
use anyhow::{bail, Result};
use std::collections::HashSet;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use sysinfo::Disks;

const SYSTEM_MOUNTS: &[&str] = &[
    "/bin", "/boot", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/libx32", "/proc", "/root",
    "/run", "/sbin", "/sys", "/usr", "/snap",
];

const NETWORK_FILESYSTEMS: &[&str] = &[
    "cifs",
    "smb",
    "smb3",
    "smbfs",
    "nfs",
    "nfs4",
    "sshfs",
    "fuse.sshfs",
    "davfs",
    "fuse.davfs",
    "afs",
];

pub fn is_network_filesystem(fstype: &str, mount_point: &str) -> bool {
    let fs_lower = fstype.trim().to_lowercase();
    if NETWORK_FILESYSTEMS.contains(&fs_lower.as_str()) {
        return true;
    }
    let m_lower = mount_point.trim().to_lowercase();
    for &net_fs in &["cifs", "smb", "nfs", "sshfs", "davfs"] {
        if fs_lower.contains(&format!(".{}", net_fs))
            || fs_lower.contains(net_fs)
            || m_lower.contains(&format!("/{}", net_fs))
        {
            return true;
        }
    }
    false
}

#[derive(Debug, Clone)]
pub struct StorageCandidate {
    pub mount_point: PathBuf,
    pub available_bytes: u64,
    pub transport: String,
    pub speed_tier: u8,
    pub is_network: bool,
    pub fstype: String,
}

pub fn is_system_mount(mount_str: &str) -> bool {
    let clean = mount_str.trim_end_matches('/');
    const WHITELIST: &[&str] = &["/run/media", "/media", "/Volumes", "/mnt"];
    for &wl in WHITELIST {
        if clean == wl || clean.starts_with(&format!("{}/", wl)) {
            return false;
        }
    }
    for &sys_m in SYSTEM_MOUNTS {
        if clean == sys_m || clean.starts_with(&format!("{}/", sys_m)) {
            return true;
        }
    }
    false
}

pub fn get_drive_speed_tier(transport: &str, is_rotational: bool, path_str: &str) -> u8 {
    let tran_lower = transport.to_lowercase();
    let path_lower = path_str.to_lowercase();

    if tran_lower == "nvme" || path_lower.contains("nvme") {
        return 100;
    }
    if !is_rotational {
        if tran_lower == "usb" || path_lower.contains("usb") {
            return 70; // External USB SSD
        }
        if tran_lower == "mmc" || path_lower.contains("mmcblk") {
            return 60;
        }
        return 80; // Solid State Drive (SATA/SCSI)
    }
    if tran_lower == "usb" || path_lower.contains("usb") {
        return 20; // External USB HDD
    }
    30 // Internal SATA/SAS HDD
}

pub fn detect_device_transport(path_name: &str, given_tran: &str) -> String {
    if !given_tran.is_empty() {
        return given_tran.to_string();
    }
    let dev_name = path_name.trim_start_matches("/dev/");
    let base_disk = if dev_name.starts_with("nvme") {
        if let Some(idx) = dev_name.rfind('p') {
            &dev_name[..idx]
        } else {
            dev_name
        }
    } else {
        dev_name.trim_end_matches(|c: char| c.is_ascii_digit())
    };

    let sys_path = PathBuf::from(format!("/sys/block/{}", base_disk));
    if let Ok(target) = std::fs::canonicalize(&sys_path) {
        let target_str = target.to_string_lossy().to_lowercase();
        if target_str.contains("usb") {
            return "usb".to_string();
        }
        if target_str.contains("nvme") {
            return "nvme".to_string();
        }
    }
    String::new()
}

pub fn parse_lsblk_pairs(line: &str) -> Vec<(&str, &str)> {
    let mut pairs = Vec::new();
    let mut rest = line.trim();
    while !rest.is_empty() {
        if let Some(eq_idx) = rest.find("=\"") {
            let key = rest[..eq_idx].trim();
            let after_quote = &rest[eq_idx + 2..];
            if let Some(end_quote) = after_quote.find('"') {
                let value = &after_quote[..end_quote];
                pairs.push((key, value));
                rest = after_quote[end_quote + 1..].trim();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    pairs
}

pub fn is_user_writable(dir_path: &Path) -> bool {
    let check_path = if dir_path.exists() {
        dir_path.to_path_buf()
    } else {
        match dir_path.parent() {
            Some(parent) => parent.to_path_buf(),
            None => return false,
        }
    };
    let test_file = check_path.join(".dev-forge-write-test");
    match std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&test_file)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&test_file);
            true
        }
        Err(_) => false,
    }
}

pub fn purge_local_caches_for_emergency_space() -> u64 {
    let home = match directories::BaseDirs::new() {
        Some(b) => b.home_dir().to_path_buf(),
        None => return 0,
    };
    let mut total_freed = 0u64;
    let forge_boxes = home.join(".dev-forge").join("boxes");
    let forge_cache = home.join(".dev-forge").join("cache");

    for target in [&forge_boxes, &forge_cache] {
        if target.is_dir() {
            if let Ok(entries) = std::fs::read_dir(target) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if let Ok(meta) = path.symlink_metadata() {
                        if meta.is_file() {
                            total_freed += meta.len();
                            let _ = std::fs::remove_file(&path);
                        } else if meta.is_dir() {
                            let _ = std::fs::remove_dir_all(&path);
                        }
                    }
                }
            }
        }
    }

    if total_freed > 0 {
        log_ok(&format!(
            "Purga preventiva de auxilio completada: liberados {:.2} GB en ~/.dev-forge",
            total_freed as f64 / (1024.0 * 1024.0 * 1024.0)
        ));
    }
    total_freed
}

#[cfg(target_os = "linux")]
fn inspect_linux_storage() -> Vec<StorageCandidate> {
    use std::process::Command;

    let output = match Command::new("lsblk")
        .args([
            "-P",
            "-b",
            "-o",
            "NAME,PATH,MOUNTPOINT,FSTYPE,SIZE,FSAVAIL,ROTA,TRAN",
        ])
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => return Vec::new(),
    };

    let mut candidates = Vec::new();

    for line in output.lines() {
        let mut mount = String::new();
        let mut avail: u64 = 0;
        let mut rota = false;
        let mut tran = String::new();
        let mut path_name = String::new();
        let mut fstype = String::new();

        for (k, v) in parse_lsblk_pairs(line) {
            match k {
                "MOUNTPOINT" => mount = v.to_string(),
                "FSAVAIL" => avail = v.parse::<u64>().unwrap_or(0),
                "ROTA" => rota = v == "1",
                "TRAN" => tran = v.to_string(),
                "PATH" | "NAME" => path_name = v.to_string(),
                "FSTYPE" => fstype = v.to_string(),
                _ => {}
            }
        }

        if !mount.is_empty() && avail > 0 {
            let mount_path = Path::new(&mount);
            if !is_system_mount(&mount) && mount_path.is_dir() && is_user_writable(mount_path) {
                let real_tran = detect_device_transport(&path_name, &tran);
                let tier = get_drive_speed_tier(&real_tran, rota, &path_name);
                let is_net = is_network_filesystem(&fstype, &mount);
                candidates.push(StorageCandidate {
                    mount_point: PathBuf::from(mount),
                    available_bytes: avail,
                    transport: real_tran,
                    speed_tier: tier,
                    is_network: is_net,
                    fstype: fstype.clone(),
                });
            }
        }
    }

    if let Some(base_dirs) = directories::BaseDirs::new() {
        let home = base_dirs.home_dir().to_path_buf();
        if is_user_writable(&home) && !candidates.iter().any(|c| c.mount_point == home) {
            let disks = Disks::new_with_refreshed_list();
            for disk in disks.list() {
                if home.starts_with(disk.mount_point()) {
                    let avail = disk.available_space();
                    let tran = if home.to_string_lossy().contains("nvme") {
                        "nvme"
                    } else {
                        "internal"
                    };
                    candidates.push(StorageCandidate {
                        mount_point: home.clone(),
                        available_bytes: avail,
                        transport: tran.to_string(),
                        speed_tier: 80,
                        is_network: false,
                        fstype: "ext4".to_string(),
                    });
                    break;
                }
            }
        }
    }

    candidates
}

fn inspect_generic_storage() -> Vec<StorageCandidate> {
    let disks = Disks::new_with_refreshed_list();
    let mut candidates = Vec::new();

    for disk in disks.list() {
        let mount = disk.mount_point();
        let mount_str = mount.to_string_lossy();

        if !is_system_mount(&mount_str) && mount.is_dir() && is_user_writable(mount) {
            let avail = disk.available_space();
            if avail > 0 {
                let dev_name = disk.name().to_string_lossy();
                let real_tran = detect_device_transport(&dev_name, "");
                let tran_to_use =
                    if real_tran.is_empty() && mount_str.to_lowercase().contains("usb") {
                        "usb".to_string()
                    } else {
                        real_tran
                    };
                let is_rotational = disk.is_removable() || tran_to_use == "usb";
                let tier = get_drive_speed_tier(&tran_to_use, is_rotational, &dev_name);
                let fstype_str = disk.file_system().to_string_lossy();
                let is_net = is_network_filesystem(&fstype_str, &mount_str);
                candidates.push(StorageCandidate {
                    mount_point: mount.to_path_buf(),
                    available_bytes: avail,
                    transport: tran_to_use,
                    speed_tier: tier,
                    is_network: is_net,
                    fstype: fstype_str.to_string(),
                });
            }
        }
    }

    candidates
}

pub fn get_storage_candidates() -> Vec<StorageCandidate> {
    let mut candidates = Vec::new();
    let mut seen = HashSet::new();

    #[cfg(target_os = "linux")]
    {
        for c in inspect_linux_storage() {
            let key = c
                .mount_point
                .canonicalize()
                .unwrap_or_else(|_| c.mount_point.clone());
            if seen.insert(key) {
                candidates.push(c);
            }
        }
    }

    for c in inspect_generic_storage() {
        let key = c
            .mount_point
            .canonicalize()
            .unwrap_or_else(|_| c.mount_point.clone());
        if seen.insert(key) {
            candidates.push(c);
        }
    }

    candidates
}

pub fn select_fastest_staging_dir(
    required_bytes: u64,
    preferred_dir: &Path,
    explicit_staging: Option<&Path>,
) -> Result<PathBuf> {
    let safety_margin = (required_bytes as f64 * 1.1) as u64;

    // 0. Check explicit staging directory if provided
    if let Some(explicit) = explicit_staging {
        if is_user_writable(explicit) {
            let disks = Disks::new_with_refreshed_list();
            let mut found = false;
            for disk in disks.list() {
                if explicit.starts_with(disk.mount_point()) {
                    found = true;
                    if disk.available_space() >= safety_margin {
                        log_info(&format!(
                            "Usando directorio de staging explícito: {}",
                            explicit.display()
                        ));
                        let _ = std::fs::create_dir_all(explicit);
                        return Ok(explicit.to_path_buf());
                    } else {
                        log_warn(&format!(
                            "Ruta explícita {} no tiene espacio suficiente (requerido: {:.2} GB, libre: {:.2} GB).",
                            explicit.display(),
                            safety_margin as f64 / (1024.0 * 1024.0 * 1024.0),
                            disk.available_space() as f64 / (1024.0 * 1024.0 * 1024.0)
                        ));
                    }
                    break;
                }
            }
            if !found {
                let _ = std::fs::create_dir_all(explicit);
                return Ok(explicit.to_path_buf());
            }
        } else {
            log_warn(&format!(
                "Sin permisos de escritura en la ruta explícita: {}",
                explicit.display()
            ));
        }
    }

    // 1. Verify preferred dir first if user has write permissions
    if is_user_writable(preferred_dir) {
        let disks = Disks::new_with_refreshed_list();
        for disk in disks.list() {
            if preferred_dir.starts_with(disk.mount_point())
                && disk.available_space() >= safety_margin
            {
                return Ok(preferred_dir.to_path_buf());
            }
        }
    }

    log_warn(&format!(
        "El directorio preferido ({}) no dispone de espacio suficiente (requerido: {:.2} GB). Evaluando unidades del host...",
        preferred_dir.display(),
        safety_margin as f64 / (1024.0 * 1024.0 * 1024.0)
    ));

    // Interactive wait-to-mount loop
    let mut first_attempt = true;
    loop {
        let candidates = get_storage_candidates();
        let valid_candidates: Vec<StorageCandidate> = candidates
            .into_iter()
            .filter(|c| c.available_bytes >= safety_margin && is_user_writable(&c.mount_point))
            .collect();

        let mut local_valid: Vec<StorageCandidate> = valid_candidates
            .iter()
            .filter(|c| !c.is_network)
            .cloned()
            .collect();

        let mut network_valid: Vec<StorageCandidate> = valid_candidates
            .iter()
            .filter(|c| c.is_network)
            .cloned()
            .collect();

        if !local_valid.is_empty() {
            local_valid.sort_by(|a, b| {
                b.speed_tier
                    .cmp(&a.speed_tier)
                    .then_with(|| b.available_bytes.cmp(&a.available_bytes))
            });

            let best = &local_valid[0];
            log_info(&format!(
                "Unidad óptima seleccionada: {} [Tipo: {}, Tier: {}, Libre: {:.2} GB]",
                best.mount_point.display(),
                best.transport,
                best.speed_tier,
                best.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            ));

            let staging_path = best.mount_point.join(".dev-forge-staging");
            if std::fs::create_dir_all(&staging_path).is_ok() && is_user_writable(&staging_path) {
                return Ok(staging_path);
            }
            return Ok(best.mount_point.clone());
        }

        // If no local drive has space, but there is a network drive with enough space:
        if !network_valid.is_empty() {
            network_valid.sort_by_key(|a| std::cmp::Reverse(a.available_bytes));
            let net_best = &network_valid[0];
            let req_gb = safety_margin as f64 / (1024.0 * 1024.0 * 1024.0);
            let avail_gb = net_best.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0);

            eprintln!("\n{}", "=".repeat(64));
            log_warn(&format!(
                "No hay suficiente espacio en unidades locales ({:.2} GB requeridos).\nSe ha detectado la unidad de red '{}' ({}, {:.2} GB disponibles).",
                req_gb,
                net_best.mount_point.display(),
                if net_best.fstype.is_empty() { "red" } else { &net_best.fstype },
                avail_gb
            ));
            eprintln!("{}", "=".repeat(64));
            eprint!(">> ¿Desea realizar la operación de staging en esta ubicación de red? (s/N): ");
            let _ = io::stderr().flush();

            let mut net_input = String::new();
            if io::stdin().read_line(&mut net_input).is_ok() {
                let answer = net_input.trim().to_lowercase();
                if answer == "s" || answer == "si" || answer == "y" || answer == "yes" {
                    log_info(&format!(
                        "Utilizando unidad de red confirmada por el usuario: {}",
                        net_best.mount_point.display()
                    ));
                    let staging_path = net_best.mount_point.join(".dev-forge-staging");
                    if std::fs::create_dir_all(&staging_path).is_ok()
                        && is_user_writable(&staging_path)
                    {
                        return Ok(staging_path);
                    }
                    return Ok(net_best.mount_point.clone());
                }
            }
        }

        if first_attempt {
            first_attempt = false;
            log_warn("Espacio insuficiente en todas las unidades. Intentando purga preventiva de cachés locales...");
            let freed = purge_local_caches_for_emergency_space();
            if freed > 0 {
                continue;
            }
        }

        let req_gb = safety_margin as f64 / (1024.0 * 1024.0 * 1024.0);
        eprintln!("\n{}", "=".repeat(64));
        log_warn(&format!(
            "ESPACIO INSUFICIENTE: Se requieren al menos {:.2} GB libres contiguos.",
            req_gb
        ));
        eprintln!("  - Disco preferido: {}", preferred_dir.display());
        eprintln!("  - Por favor, conecta o monta un disco externo (HDD USB, SSD externo o partición con espacio).");
        eprintln!("  - Una vez montado con permisos de escritura, pulsa [ENTER] para reescanear.");
        eprintln!("  - (O escribe 'q' y pulsa ENTER para cancelar la operación de compactación).");
        eprintln!("{}", "=".repeat(64));
        eprint!(">> Presiona [ENTER] tras conectar/montar el disco (o 'q' para salir): ");
        let _ = io::stderr().flush();

        let mut input = String::new();
        if io::stdin().read_line(&mut input).is_err() {
            log_err("Operación cancelada por el usuario.");
            bail!("Operación cancelada por el usuario.");
        }
        let trimmed = input.trim();
        if trimmed.eq_ignore_ascii_case("q") {
            log_err("Operación cancelada por el usuario al no haber disco disponible.");
            bail!("Operación cancelada por el usuario al no haber disco disponible.");
        }

        log_info("Reescaneando almacenamiento del sistema...");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drive_speed_tiering() {
        let nvme = get_drive_speed_tier("nvme", false, "/dev/nvme0n1p1");
        let ssd = get_drive_speed_tier("sata", false, "/dev/sda1");
        let usb_ssd = get_drive_speed_tier("usb", false, "/dev/sdd1");
        let mmc = get_drive_speed_tier("mmc", false, "/dev/mmcblk0p1");
        let hdd = get_drive_speed_tier("sata", true, "/dev/sdb1");
        let usb_hdd = get_drive_speed_tier("usb", true, "/dev/sdc1");

        assert!(nvme > ssd);
        assert!(ssd > usb_ssd);
        assert!(usb_ssd > mmc);
        assert!(mmc > hdd);
        assert!(hdd > usb_hdd);
    }

    #[test]
    fn test_is_network_filesystem() {
        assert!(is_network_filesystem("cifs", "/mnt/familia"));
        assert!(is_network_filesystem("smbfs", "/Volumes/share"));
        assert!(is_network_filesystem("nfs", "/mnt/nfs_share"));
        assert!(is_network_filesystem("fuse.sshfs", "/home/user/remote"));
        assert!(is_network_filesystem("davfs", "/media/webdav"));

        assert!(!is_network_filesystem("ext4", "/mnt/data"));
        assert!(!is_network_filesystem("btrfs", "/"));
        assert!(!is_network_filesystem("ntfs", "/run/media/user/WD"));
        assert!(!is_network_filesystem("vfat", "/boot/efi"));
    }

    #[test]
    fn test_is_system_mount_whitelist() {
        // Removable external user mounts must NOT be blocked
        assert!(!is_system_mount("/run/media/olorinj/WD Elements AE"));
        assert!(!is_system_mount("/run/media/user/backup"));
        assert!(!is_system_mount("/run/media"));
        assert!(!is_system_mount("/media/olorinj/USB-DRIVE"));
        assert!(!is_system_mount("/media"));
        assert!(!is_system_mount("/Volumes/ExternalSSD"));
        assert!(!is_system_mount("/mnt/data"));
        assert!(!is_system_mount("/mnt"));

        // Critical system mounts must be blocked
        assert!(is_system_mount("/bin"));
        assert!(is_system_mount("/boot"));
        assert!(is_system_mount("/usr/bin"));
        assert!(is_system_mount("/run/systemd"));
        assert!(is_system_mount("/run/user/1000"));
        assert!(is_system_mount("/sys/firmware"));
    }

    #[test]
    fn test_parse_lsblk_pairs_with_spaces() {
        let line = r#"NAME="sda1" PATH="/dev/sda1" MOUNTPOINT="/run/media/olorinj/WD Elements AE" FSTYPE="ntfs" SIZE="2500474175488" FSAVAIL="506806968320" ROTA="1" TRAN="usb""#;
        let pairs = parse_lsblk_pairs(line);
        let map: std::collections::HashMap<_, _> = pairs.into_iter().collect();

        assert_eq!(map.get("NAME"), Some(&"sda1"));
        assert_eq!(
            map.get("MOUNTPOINT"),
            Some(&"/run/media/olorinj/WD Elements AE")
        );
        assert_eq!(map.get("TRAN"), Some(&"usb"));
        assert_eq!(map.get("FSAVAIL"), Some(&"506806968320"));
    }

    #[test]
    fn test_writability_and_purge() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(is_user_writable(tmp.path()));
        assert!(!is_user_writable(Path::new(
            "/root/forbidden-test-dir-12345"
        )));

        let _freed = purge_local_caches_for_emergency_space();
    }
}
