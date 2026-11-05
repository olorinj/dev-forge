use crate::terminal::{log_info, log_warn};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use sysinfo::Disks;

const SYSTEM_MOUNTS: &[&str] = &[
    "/bin", "/boot", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/libx32", "/proc", "/root",
    "/run", "/sbin", "/sys", "/usr", "/snap",
];

#[derive(Debug, Clone)]
pub struct StorageCandidate {
    pub mount_point: PathBuf,
    pub available_bytes: u64,
    pub transport: String,
    pub speed_tier: u8,
}

pub fn get_drive_speed_tier(transport: &str, is_rotational: bool, path_str: &str) -> u8 {
    let tran_lower = transport.to_lowercase();
    let path_lower = path_str.to_lowercase();

    if tran_lower == "nvme" || path_lower.contains("nvme") {
        return 100;
    }
    if !is_rotational {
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

#[cfg(target_os = "linux")]
fn inspect_linux_storage() -> Vec<StorageCandidate> {
    use std::process::Command;

    // Use lsblk with key-value pairs (pairs format) to avoid extra dependencies like serde_json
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

        // Parse KEY="VALUE" pairs
        for part in line.split(' ') {
            if let Some(idx) = part.find("=\"") {
                let k = &part[..idx];
                let rest = &part[idx + 2..];
                let v = rest.trim_end_matches('"');
                match k {
                    "MOUNTPOINT" => mount = v.to_string(),
                    "FSAVAIL" => avail = v.parse::<u64>().unwrap_or(0),
                    "ROTA" => rota = v == "1",
                    "TRAN" => tran = v.to_string(),
                    "PATH" | "NAME" => path_name = v.to_string(),
                    _ => {}
                }
            }
        }

        if !mount.is_empty() && avail > 0 {
            let is_sys = SYSTEM_MOUNTS
                .iter()
                .any(|&s| mount == s || mount.starts_with(&format!("{}/", s)));
            if !is_sys && Path::new(&mount).is_dir() {
                let tier = get_drive_speed_tier(&tran, rota, &path_name);
                candidates.push(StorageCandidate {
                    mount_point: PathBuf::from(mount),
                    available_bytes: avail,
                    transport: tran,
                    speed_tier: tier,
                });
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
        let mount_str = mount.to_string_lossy().to_string();

        let is_sys = SYSTEM_MOUNTS
            .iter()
            .any(|&s| mount_str == s || mount_str.starts_with(&format!("{}/", s)));

        if !is_sys && mount.is_dir() {
            let avail = disk.available_space();
            if avail > 0 {
                candidates.push(StorageCandidate {
                    mount_point: mount.to_path_buf(),
                    available_bytes: avail,
                    transport: "unknown".to_string(),
                    speed_tier: 50,
                });
            }
        }
    }

    candidates
}

pub fn get_storage_candidates() -> Vec<StorageCandidate> {
    #[cfg(target_os = "linux")]
    {
        let linux_candidates = inspect_linux_storage();
        if !linux_candidates.is_empty() {
            return linux_candidates;
        }
    }

    inspect_generic_storage()
}

pub fn select_fastest_staging_dir(required_bytes: u64, preferred_dir: &Path) -> Result<PathBuf> {
    let safety_margin = (required_bytes as f64 * 1.1) as u64;

    // 1. Verify preferred dir first
    let disks = Disks::new_with_refreshed_list();
    for disk in disks.list() {
        if preferred_dir.starts_with(disk.mount_point()) && disk.available_space() >= safety_margin
        {
            return Ok(preferred_dir.to_path_buf());
        }
    }

    log_warn(&format!(
        "El directorio preferido ({}) no dispone de espacio suficiente (requerido: {:.2} GB). Buscando unidad más rápida con capacidad...",
        preferred_dir.display(),
        safety_margin as f64 / (1024.0 * 1024.0 * 1024.0)
    ));

    let candidates = get_storage_candidates();
    let mut valid_candidates: Vec<StorageCandidate> = candidates
        .into_iter()
        .filter(|c| c.available_bytes >= safety_margin)
        .collect();

    if valid_candidates.is_empty() {
        // Fallback to preferred or any candidate with space
        return Ok(preferred_dir.to_path_buf());
    }

    // Sort descending by speed_tier first, then available_bytes
    valid_candidates.sort_by(|a, b| {
        b.speed_tier
            .cmp(&a.speed_tier)
            .then_with(|| b.available_bytes.cmp(&a.available_bytes))
    });

    let best = &valid_candidates[0];
    log_info(&format!(
        "Unidad óptima seleccionada: {} [Tipo: {}, Tier: {}, Libre: {:.2} GB]",
        best.mount_point.display(),
        best.transport,
        best.speed_tier,
        best.available_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
    ));

    let staging_path = best.mount_point.join(".dev-forge-staging");
    std::fs::create_dir_all(&staging_path)
        .with_context(|| format!("No se pudo crear carpeta de staging en {:?}", staging_path))?;

    Ok(staging_path)
}
