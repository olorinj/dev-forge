use crate::storage::select_fastest_staging_dir;
use crate::terminal::{log_err, log_info, log_ok, log_warn};
use crate::vagrant::{cmd_halt, cmd_up, run_vagrant_streaming};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

const VBOX_NAMES: [(&str, &str); 3] = [
    ("forge-linux", "FORGE-LINUX"),
    ("forge-windows", "FORGE-WINDOWS"),
    ("forge-runner", "FORGE-RUNNER"),
];

fn normalize_machine_name(machine: &str) -> Option<&'static str> {
    match machine.trim().to_lowercase().as_str() {
        "linux" | "forge-linux" => Some("forge-linux"),
        "windows" | "forge-windows" => Some("forge-windows"),
        "runner" | "forge-runner" => Some("forge-runner"),
        _ => None,
    }
}

pub fn get_vbox_name(canonical: &str) -> Option<&'static str> {
    for (m, vb) in VBOX_NAMES {
        if m == canonical {
            return Some(vb);
        }
    }
    None
}

pub fn get_vboxmanage_cmd() -> Option<String> {
    for candidate in &["VBoxManage", "vboxmanage", "VBoxManage.exe"] {
        if let Ok(output) = Command::new(candidate).arg("--version").output() {
            if output.status.success() {
                return Some(candidate.to_string());
            }
        }
    }

    let default_paths = [
        PathBuf::from("/usr/bin/VBoxManage"),
        PathBuf::from("/usr/local/bin/VBoxManage"),
        PathBuf::from("C:\\Program Files\\Oracle\\VirtualBox\\VBoxManage.exe"),
    ];
    for p in &default_paths {
        if p.exists() {
            return Some(p.to_string_lossy().to_string());
        }
    }

    None
}

pub fn query_vm_state_and_disk(vbox_name: &str) -> (Option<String>, Option<PathBuf>) {
    let vbox_cmd = match get_vboxmanage_cmd() {
        Some(c) => c,
        None => return (None, None),
    };

    let output = match Command::new(&vbox_cmd)
        .args(["showvminfo", vbox_name, "--machinereadable"])
        .output()
    {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
        _ => return (None, None),
    };

    let mut state = None;
    let mut disk_path = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("VMState=") {
            let val = trimmed.split('=').nth(1).unwrap_or("").trim_matches('"');
            state = Some(val.to_string());
        } else if trimmed.starts_with("\"SATA Controller-0-0\"=")
            || trimmed.starts_with("SATA Controller-0-0=")
        {
            let val = trimmed.split('=').nth(1).unwrap_or("").trim_matches('"');
            if !val.is_empty() && !val.eq_ignore_ascii_case("none") {
                disk_path = Some(PathBuf::from(val));
            }
        }
    }

    (state, disk_path)
}

fn clean_guest_storage(machine: &str) -> bool {
    log_info(&format!(
        "[{}] Ejecutando limpieza interna profunda y TRIM en el guest...",
        machine
    ));

    if machine == "forge-linux" || machine == "forge-runner" {
        let clean_script = "echo '[dev-forge] Limpiando caches de compilador y paquetes...' && \
             sudo apt-get clean 2>/dev/null || true; \
             rm -rf /tmp/cargo-target/* /tmp/go-cache/* /tmp/build/* ~/.cache/* 2>/dev/null || true; \
             sudo journalctl --vacuum-time=1d 2>/dev/null || true; \
             echo '[dev-forge] Ejecutando fstrim en sistemas de archivos montados...' && \
             sudo fstrim -av 2>/dev/null || true";
        run_vagrant_streaming(&["ssh", machine, "-c", clean_script], &[]).unwrap_or(false)
    } else {
        let clean_script = "Write-Host '[dev-forge] Limpiando archivos temporales y WinSxS en Windows...'; \
             Remove-Item -Path $env:TEMP\\* -Recurse -Force -ErrorAction SilentlyContinue; \
             Remove-Item -Path 'C:\\Windows\\Temp\\*' -Recurse -Force -ErrorAction SilentlyContinue; \
             Dism.exe /online /Cleanup-Image /StartComponentCleanup /ResetBase; \
             if (Test-Path 'C:\\Windows\\System32\\sdelete.exe') { \
               Write-Host '[dev-forge] Rellenando sectores libres con ceros (sdelete)...'; \
               & C:\\Windows\\System32\\sdelete.exe -accepteula -z C: \
             } else { \
               Write-Warning '[dev-forge] sdelete.exe no encontrado; se omite zeroing.' \
             }";
        run_vagrant_streaming(&["winrm", machine, "-c", clean_script], &[]).unwrap_or(false)
    }
}

pub fn convert_vmdk_to_vdi(
    vbox_name: &str,
    vmdk_path: &Path,
    explicit_staging: Option<&Path>,
) -> Result<PathBuf> {
    let vbox_cmd = get_vboxmanage_cmd().context("VBoxManage no está disponible")?;
    let orig_parent = vmdk_path.parent().unwrap_or_else(|| Path::new("."));
    let vmdk_size = std::fs::metadata(vmdk_path).map(|m| m.len()).unwrap_or(0);

    // Seleccionar unidad óptima por velocidad y capacidad
    let staging_dir = select_fastest_staging_dir(vmdk_size, orig_parent, explicit_staging)?;
    let mut staged_vdi = staging_dir.join(format!(
        "{}.vdi",
        vmdk_path.file_stem().unwrap_or_default().to_string_lossy()
    ));
    if staged_vdi.exists() {
        let stem = vmdk_path.file_stem().unwrap_or_default().to_string_lossy();
        staged_vdi = staging_dir.join(format!("{}-converted.vdi", stem));
    }

    log_info(&format!(
        "[{}] Convirtiendo disco {} -> {} (VDI)...",
        vbox_name,
        vmdk_path.display(),
        staged_vdi.display()
    ));

    let clone_status = Command::new(&vbox_cmd)
        .args([
            "clonemedium",
            "disk",
            &vmdk_path.to_string_lossy(),
            &staged_vdi.to_string_lossy(),
            "--format",
            "VDI",
        ])
        .status()?;

    if !clone_status.success() {
        bail!(
            "Fallo al clonar {} a VDI mediante VBoxManage",
            vmdk_path.display()
        );
    }

    // Compactar el VDI en la unidad rápida
    let _ = compact_vdi_disk(&staged_vdi);

    log_info(&format!(
        "[{}] Purgando medio VMDK anterior ({}) de VirtualBox...",
        vbox_name,
        vmdk_path.display()
    ));

    let _ = Command::new(&vbox_cmd)
        .args([
            "closemedium",
            "disk",
            &vmdk_path.to_string_lossy(),
            "--delete",
        ])
        .status();

    if vmdk_path.exists() {
        let _ = std::fs::remove_file(vmdk_path);
    }

    let mut final_vdi = staged_vdi;

    // Si se clonó en otra unidad, evaluar mover de vuelta a orig_parent si el espacio liberado lo permite
    if staging_dir != orig_parent && final_vdi.exists() {
        let vdi_size = std::fs::metadata(&final_vdi).map(|m| m.len()).unwrap_or(0);
        let disks = sysinfo::Disks::new_with_refreshed_list();
        let mut orig_free = 0;
        for d in disks.list() {
            if orig_parent.starts_with(d.mount_point()) {
                orig_free = d.available_space();
                break;
            }
        }

        if orig_free >= (vdi_size as f64 * 1.1) as u64 {
            let target_path = orig_parent.join(final_vdi.file_name().unwrap_or_default());
            log_info(&format!(
                "[{}] Trasladando VDI compactado ({:.2} GB) de vuelta a la carpeta original ({})...",
                vbox_name,
                vdi_size as f64 / (1024.0 * 1024.0 * 1024.0),
                target_path.display()
            ));
            log_info(&format!(
                "[{}] Copiando VDI entre unidades de almacenamiento (esto puede tardar unos minutos según la velocidad del bus)...",
                vbox_name
            ));
            if std::fs::rename(&final_vdi, &target_path).is_ok()
                || (std::fs::copy(&final_vdi, &target_path).is_ok()
                    && std::fs::remove_file(&final_vdi).is_ok())
            {
                final_vdi = target_path;
                let _ = std::fs::remove_dir(&staging_dir);
            }
        } else {
            log_info(&format!(
                "[{}] Carpeta original aún sin espacio suficiente. Conservando VDI en: {}",
                vbox_name,
                final_vdi.display()
            ));
        }
    }

    log_info(&format!(
        "[{}] Reasociando nuevo disco VDI al controlador SATA...",
        vbox_name
    ));

    let attach_status = Command::new(&vbox_cmd)
        .args([
            "storageattach",
            vbox_name,
            "--storagectl",
            "SATA Controller",
            "--port",
            "0",
            "--device",
            "0",
            "--type",
            "hdd",
            "--medium",
            &final_vdi.to_string_lossy(),
            "--nonrotational",
            "on",
            "--discard",
            "on",
        ])
        .status()?;

    if !attach_status.success() {
        bail!(
            "Fallo al asociar {} a la máquina {}",
            final_vdi.display(),
            vbox_name
        );
    }

    log_ok(&format!(
        "[{}] Disco migrado a VDI nativo con éxito en: {}",
        vbox_name,
        final_vdi.display()
    ));
    Ok(final_vdi)
}

fn compact_vdi_disk(vdi_path: &Path) -> Result<(u64, u64)> {
    let vbox_cmd = get_vboxmanage_cmd().context("VBoxManage no está disponible")?;
    let size_before = std::fs::metadata(vdi_path)?.len();

    log_info(&format!(
        "Ejecutando compactación física sobre {} ({:.1} MB)...",
        vdi_path.file_name().unwrap_or_default().to_string_lossy(),
        size_before as f64 / (1024.0 * 1024.0)
    ));

    let status = Command::new(&vbox_cmd)
        .args([
            "modifymedium",
            "disk",
            &vdi_path.to_string_lossy(),
            "--compact",
        ])
        .status()?;

    if !status.success() {
        bail!(
            "Fallo en VBoxManage modifymedium --compact sobre {}",
            vdi_path.display()
        );
    }

    let size_after = std::fs::metadata(vdi_path)?.len();
    Ok((size_before, size_after))
}

pub fn compact_single_machine(machine: &str, staging_dir: Option<&Path>) -> Result<()> {
    let vbox_name = get_vbox_name(machine).context("Nombre de máquina desconocido")?;
    let (state, disk_path) = query_vm_state_and_disk(vbox_name);

    let disk_path = match disk_path {
        Some(p) if p.exists() => p,
        _ => {
            log_info(&format!(
                "[{}] Máquina virtual no creada o sin disco asignado en VirtualBox ({}); se omite.",
                machine, vbox_name
            ));
            return Ok(());
        }
    };

    let was_running = state.as_deref() == Some("running");
    log_info(&format!(
        "[{}] Estado detectado: {} | Disco: {} ({:.2} GB)",
        machine,
        state.as_deref().unwrap_or("desconocido"),
        disk_path.display(),
        std::fs::metadata(&disk_path)
            .map(|m| m.len() as f64 / (1024.0 * 1024.0 * 1024.0))
            .unwrap_or(0.0)
    ));

    // 1. Si está apagada, levantar temporalmente para limpiar y zeroing
    if !was_running {
        log_info(&format!(
            "[{}] Arrancando temporalmente para ejecutar limpieza interna...",
            machine
        ));
        if cmd_up(machine, false).is_err() {
            log_warn(&format!(
                "[{}] No se pudo iniciar la VM; se intentará compactación en frío.",
                machine
            ));
        } else {
            clean_guest_storage(machine);
            log_info(&format!("[{}] Deteniendo VM tras limpieza...", machine));
            let _ = cmd_halt(Some(machine), false);
        }
    } else {
        clean_guest_storage(machine);
        log_info(&format!(
            "[{}] Deteniendo VM para compactación física...",
            machine
        ));
        let _ = cmd_halt(Some(machine), false);
    }

    // 2. Comprobar si requiere conversión VMDK -> VDI
    let current_disk = if disk_path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .as_deref()
        == Some("vmdk")
    {
        log_warn(&format!(
            "[{}] Disco en formato VMDK (no compactable directamente). Migrando a VDI...",
            machine
        ));
        convert_vmdk_to_vdi(vbox_name, &disk_path, staging_dir)?
    } else {
        disk_path
    };

    // 3. Compactar VDI
    let (size_before, size_after) = compact_vdi_disk(&current_disk)?;
    let reclaimed_mb = (size_before.saturating_sub(size_after)) as f64 / (1024.0 * 1024.0);

    log_ok(&format!(
        "[{}] Compactación exitosa: {:.2} GB -> {:.2} GB (Liberados: {:.1} MB)",
        machine,
        size_before as f64 / (1024.0 * 1024.0 * 1024.0),
        size_after as f64 / (1024.0 * 1024.0 * 1024.0),
        reclaimed_mb
    ));

    // 4. Restaurar estado previo
    if was_running {
        log_info(&format!(
            "[{}] Restaurando estado: levantando VM...",
            machine
        ));
        let _ = cmd_up(machine, false);
    } else {
        log_info(&format!(
            "[{}] La máquina permanece apagada (estado inicial).",
            machine
        ));
    }

    Ok(())
}

pub fn execute_compact(target: &str, staging_dir: Option<&Path>) -> Result<()> {
    let clean = target.trim().to_lowercase();
    let targets: Vec<&'static str> = if clean == "all" || clean == "todas" {
        vec!["forge-linux", "forge-windows", "forge-runner"]
    } else if let Some(canon) = normalize_machine_name(&clean) {
        vec![canon]
    } else {
        bail!(
            "Objetivo '{}' no válido. Opciones: forge-linux, forge-windows, forge-runner, all",
            target
        );
    };

    log_info(&format!(
        "Iniciando proceso de optimización y compactación para: {}",
        targets.join(", ")
    ));

    let mut success_count = 0;
    for vm in &targets {
        println!("{}", "=".repeat(64));
        match compact_single_machine(vm, staging_dir) {
            Ok(_) => success_count += 1,
            Err(e) => log_err(&format!("[{}] Error durante la compactación: {:#}", vm, e)),
        }
        println!("{}", "=".repeat(64));
    }

    if success_count == targets.len() {
        log_ok(&format!(
            "Proceso de compactación finalizado con éxito para todas las máquinas ({}/{}).",
            success_count,
            targets.len()
        ));
    } else {
        log_warn(&format!(
            "Proceso finalizado con advertencias ({}/{} completadas).",
            success_count,
            targets.len()
        ));
    }

    Ok(())
}
