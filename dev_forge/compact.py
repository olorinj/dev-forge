"""Virtual disk compaction and storage optimization for dev-forge virtual machines."""

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Dict, Optional, Tuple

from dev_forge.banner import log_err, log_info, log_ok, log_warn
from dev_forge.storage import select_fastest_staging_dir
from dev_forge.vagrant import get_forge_dir, run_vagrant_streaming

VM_CANONICAL_NAMES: Dict[str, str] = {
    "linux": "forge-linux",
    "forge-linux": "forge-linux",
    "windows": "forge-windows",
    "forge-windows": "forge-windows",
    "runner": "forge-runner",
    "forge-runner": "forge-runner",
}

VBOX_NAME_MAP: Dict[str, str] = {
    "forge-linux": "FORGE-LINUX",
    "forge-windows": "FORGE-WINDOWS",
    "forge-runner": "FORGE-RUNNER",
}


def normalize_machine_name(machine: str) -> Optional[str]:
    """Normalize user input machine alias to canonical Vagrant machine name."""
    clean = machine.strip().lower()
    return VM_CANONICAL_NAMES.get(clean)


def get_vboxmanage_cmd() -> Optional[str]:
    """Locate VBoxManage executable on host path."""
    for cmd in ["VBoxManage", "vboxmanage", "VBoxManage.exe"]:
        found = shutil.which(cmd)
        if found:
            return found
    return None


def get_vm_state_and_disk(vbox_name: str) -> Tuple[Optional[str], Optional[Path]]:
    """Query VirtualBox for VM running state and attached primary SATA disk path."""
    vbox_cmd = get_vboxmanage_cmd()
    if not vbox_cmd:
        return None, None

    try:
        res = subprocess.run(
            [vbox_cmd, "showvminfo", vbox_name, "--machinereadable"],
            capture_output=True,
            text=True,
            check=False,
        )
        if res.returncode != 0:
            return None, None

        state: Optional[str] = None
        disk_path: Optional[Path] = None

        for line in res.stdout.splitlines():
            line = line.strip()
            if line.startswith("VMState="):
                state = line.split("=", 1)[1].strip('"')
            elif line.startswith('"SATA Controller-0-0"=') or line.startswith("SATA Controller-0-0="):
                raw_path = line.split("=", 1)[1].strip('"')
                if raw_path and raw_path.lower() != "none":
                    disk_path = Path(raw_path)

        return state, disk_path
    except Exception as e:
        log_warn(f"No se pudo consultar estado de '{vbox_name}' mediante VBoxManage: {e}")
        return None, None


def clean_guest_storage(machine: str) -> bool:
    """Execute deep disk cleaning and sector trimming/zeroing inside the running guest."""
    log_info(f"[{machine}] Ejecutando limpieza interna profunda y TRIM en el guest...")
    forge_dir = get_forge_dir()
    env = os.environ.copy()
    env["VAGRANT_CWD"] = str(forge_dir)
    env["VAGRANT_DOTFILE_PATH"] = str(forge_dir / ".vagrant")

    if machine in ("forge-linux", "forge-runner"):
        # Linux guest cleanup
        clean_script = (
            "echo '[dev-forge] Limpiando caches de compilador y gestor de paquetes...' && "
            "sudo apt-get clean 2>/dev/null || true; "
            "rm -rf /tmp/cargo-target/* /tmp/go-cache/* /tmp/build/* ~/.cache/* 2>/dev/null || true; "
            "sudo journalctl --vacuum-time=1d 2>/dev/null || true; "
            "echo '[dev-forge] Ejecutando fstrim en sistemas de archivos montados...' && "
            "sudo fstrim -av 2>/dev/null || true"
        )
        cmd = ["vagrant", "ssh", machine, "-c", clean_script]
    else:
        # Windows guest cleanup
        clean_script = (
            "Write-Host '[dev-forge] Limpiando archivos temporales y WinSxS en Windows...'; "
            "Remove-Item -Path $env:TEMP\\* -Recurse -Force -ErrorAction SilentlyContinue; "
            "Remove-Item -Path 'C:\\Windows\\Temp\\*' -Recurse -Force -ErrorAction SilentlyContinue; "
            "Dism.exe /online /Cleanup-Image /StartComponentCleanup /ResetBase; "
            "if (Test-Path 'C:\\Windows\\System32\\sdelete.exe') { "
            "  Write-Host '[dev-forge] Rellenando sectores libres con ceros (sdelete)...'; "
            "  & C:\\Windows\\System32\\sdelete.exe -accepteula -z C: "
            "} else { "
            "  Write-Warning '[dev-forge] sdelete.exe no encontrado; se omite zeroing.' "
            "}"
        )
        cmd = ["vagrant", "winrm", machine, "-c", clean_script]

    try:
        proc = subprocess.run(cmd, cwd=forge_dir, env=env, check=False)
        return proc.returncode == 0
    except Exception as e:
        log_warn(f"[{machine}] Error durante la limpieza interna del guest: {e}")
        return False


def convert_vmdk_to_vdi(vbox_name: str, vmdk_path: Path, explicit_staging: Optional[Path] = None) -> Optional[Path]:
    """Convert an existing VMDK disk to VDI, reattach it to the VM, and close old VMDK.

    Uses smart storage tiering to stage the clone on the fastest storage device with
    sufficient capacity if the original disk does not have enough free space.
    """
    vbox_cmd = get_vboxmanage_cmd()
    if not vbox_cmd:
        log_err("VBoxManage no está disponible para clonar disco.")
        return None

    vmdk_size = vmdk_path.stat().st_size if vmdk_path.exists() else 0
    orig_parent = vmdk_path.parent

    # Select optimal staging directory based on drive speed and available space
    staging_dir = select_fastest_staging_dir(vmdk_size, orig_parent, explicit_staging=explicit_staging)
    staged_vdi_path = staging_dir / f"{vmdk_path.stem}.vdi"
    if staged_vdi_path.exists():
        staged_vdi_path = staging_dir / f"{vmdk_path.stem}-converted.vdi"

    log_info(f"[{vbox_name}] Convirtiendo disco {vmdk_path.name} -> {staged_vdi_path} (VDI)...")
    res_clone = subprocess.run(
        [vbox_cmd, "clonemedium", "disk", str(vmdk_path), str(staged_vdi_path), "--format", "VDI"],
        capture_output=True,
        text=True,
        check=False,
    )
    if res_clone.returncode != 0:
        log_err(f"Fallo al clonar {vmdk_path} a VDI:\n{res_clone.stderr}")
        return None

    # Compact the new VDI while on staging directory
    compact_vdi_disk(staged_vdi_path)

    # Detach original VMDK and close/delete it to reclaim space in orig_parent
    log_info(f"[{vbox_name}] Purgando medio VMDK anterior de VirtualBox ({vmdk_path.name})...")
    res_close = subprocess.run(
        [vbox_cmd, "closemedium", "disk", str(vmdk_path), "--delete"],
        capture_output=True,
        text=True,
        check=False,
    )
    if res_close.returncode != 0:
        log_warn(f"Aviso al cerrar medio en VirtualBox: {res_close.stderr.strip()}")
        if vmdk_path.exists():
            try:
                vmdk_path.unlink()
            except Exception:
                pass

    final_vdi_path = staged_vdi_path

    # If staged on a different drive, evaluate moving it back to original directory if space allows
    if staging_dir != orig_parent and staged_vdi_path.exists():
        vdi_size = staged_vdi_path.stat().st_size
        try:
            _, _, free_orig = shutil.disk_usage(orig_parent)
            if free_orig >= int(vdi_size * 1.1):
                target_dest = orig_parent / staged_vdi_path.name
                log_info(
                    f"[{vbox_name}] Trasladando VDI compactado ({vdi_size / (1024**3):.2f} GB) "
                    f"de vuelta a la carpeta de la VM ({target_dest.name})..."
                )
                log_info(
                    f"[{vbox_name}] Copiando VDI entre unidades de almacenamiento "
                    f"(esto puede tardar unos minutos según la velocidad del bus)..."
                )
                shutil.move(str(staged_vdi_path), str(target_dest))
                final_vdi_path = target_dest
                # Clean up staging dir if empty
                try:
                    staging_dir.rmdir()
                except Exception:
                    pass
            else:
                log_info(
                    f"[{vbox_name}] Carpeta original aún sin espacio suficiente. "
                    f"Conservando VDI en unidad de alto rendimiento: {staged_vdi_path}"
                )
        except Exception as e:
            log_warn(f"No se pudo trasladar VDI a carpeta original: {e}")

    log_info(f"[{vbox_name}] Reasociando nuevo disco VDI ({final_vdi_path.name}) al controlador SATA...")
    res_attach = subprocess.run(
        [
            vbox_cmd,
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
            str(final_vdi_path),
            "--nonrotational",
            "on",
            "--discard",
            "on",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if res_attach.returncode != 0:
        log_err(f"Fallo al adjuntar VDI a la VM:\n{res_attach.stderr}")
        return None

    log_ok(f"[{vbox_name}] Disco migrado a VDI nativo con éxito en: {final_vdi_path}")
    return final_vdi_path


def compact_vdi_disk(vdi_path: Path) -> Tuple[bool, int, int]:
    """Run VBoxManage modifymedium --compact on a VDI disk and return (success, size_before, size_after)."""
    vbox_cmd = get_vboxmanage_cmd()
    if not vbox_cmd or not vdi_path.exists():
        return False, 0, 0

    size_before = vdi_path.stat().st_size
    log_info(f"Ejecutando compactación física sobre {vdi_path.name} ({size_before / (1024**2):.1f} MB)...")

    res = subprocess.run(
        [vbox_cmd, "modifymedium", "disk", str(vdi_path), "--compact"],
        capture_output=True,
        text=True,
        check=False,
    )
    if res.returncode != 0:
        log_err(f"Fallo al compactar disco:\n{res.stderr.strip()}")
        return False, size_before, size_before

    size_after = vdi_path.stat().st_size
    return True, size_before, size_after


def compact_single_machine(machine: str, staging_dir: Optional[Path] = None) -> bool:
    """Execute complete end-to-end compaction workflow for a single VM."""
    vbox_name = VBOX_NAME_MAP.get(machine)
    if not vbox_name:
        log_err(f"Nombre de máquina desconocido: {machine}")
        return False

    vbox_cmd = get_vboxmanage_cmd()
    if not vbox_cmd:
        log_err("VirtualBox (VBoxManage) no está instalado o no se encuentra en el PATH.")
        return False

    state, disk_path = get_vm_state_and_disk(vbox_name)
    if not disk_path or not disk_path.exists():
        log_info(f"[{machine}] Máquina virtual no creada o sin disco asignado en VirtualBox ({vbox_name}); se omite.")
        return True

    was_running = (state == "running")
    log_info(f"[{machine}] Estado inicial detectado: {state or 'desconocido'}")
    log_info(f"[{machine}] Disco asignado: {disk_path} ({disk_path.stat().st_size / (1024**3):.2f} GB)")

    # 1. Si la máquina está apagada, encenderla para ejecutar limpieza interna y zeroing
    if not was_running:
        log_info(f"[{machine}] Arrancando temporalmente para ejecutar limpieza interna...")
        if not run_vagrant_streaming(["up", machine]):
            log_warn(f"[{machine}] No se pudo arrancar la VM; se intentará compactar en frío.")
        else:
            clean_guest_storage(machine)
            log_info(f"[{machine}] Deteniendo VM tras limpieza interna...")
            run_vagrant_streaming(["halt", machine])
    else:
        # Ya estaba encendida: limpiar y apagar ordenadamente
        clean_guest_storage(machine)
        log_info(f"[{machine}] Deteniendo VM para compactación física...")
        if not run_vagrant_streaming(["halt", machine]):
            log_err(f"[{machine}] No se pudo apagar la VM limpiamente.")
            return False

    # 2. Verificar y migrar de VMDK a VDI si procede
    current_disk = disk_path
    if current_disk.suffix.lower() == ".vmdk":
        log_warn(f"[{machine}] El disco está en formato VMDK (no compactable directamente). Iniciando conversión a VDI...")
        new_vdi = convert_vmdk_to_vdi(vbox_name, current_disk, explicit_staging=staging_dir)
        if not new_vdi:
            log_err(f"[{machine}] Error durante la conversión VMDK -> VDI.")
            return False
        current_disk = new_vdi

    # 3. Compactación física con VBoxManage
    ok, size_before, size_after = compact_vdi_disk(current_disk)
    if not ok:
        log_err(f"[{machine}] No se pudo completar la compactación física.")
    else:
        reclaimed_mb = (size_before - size_after) / (1024**2)
        log_ok(
            f"[{machine}] Compactación exitosa: {size_before / (1024**3):.2f} GB -> "
            f"{size_after / (1024**3):.2f} GB (Liberados: {reclaimed_mb:.1f} MB)"
        )

    # 4. Restaurar estado de energía si estaba previamente encendida
    if was_running:
        log_info(f"[{machine}] Restaurando estado: levantando VM...")
        run_vagrant_streaming(["up", machine])
    else:
        log_info(f"[{machine}] La máquina permanece apagada (estado inicial).")

    return ok


def run_compact(target: str = "all", staging_dir: Optional[Path] = None) -> None:
    """Entry point for dev-forge compact subcommand."""
    clean_target = target.strip().lower()
    if clean_target in ("all", "todas"):
        targets = ["forge-linux", "forge-windows", "forge-runner"]
    else:
        canonical = normalize_machine_name(clean_target)
        if not canonical:
            log_err(f"Objetivo '{target}' no válido. Opciones: forge-linux, forge-windows, forge-runner, all")
            sys.exit(1)
        targets = [canonical]

    log_info(f"Iniciando proceso de optimización y compactación para: {', '.join(targets)}")
    success_count = 0
    for vm in targets:
        print("=" * 64)
        if compact_single_machine(vm, staging_dir=staging_dir):
            success_count += 1
        print("=" * 64)

    if success_count == len(targets):
        log_ok(f"Proceso de compactación finalizado con éxito para todas las máquinas ({success_count}/{len(targets)}).")
    else:
        log_warn(f"Proceso finalizado con advertencias ({success_count}/{len(targets)} completadas).")
