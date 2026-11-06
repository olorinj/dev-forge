"""Smart storage detection, staging tiering and interactive mount waiting."""

import json
import os
import shutil
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import List, Optional

from dev_forge.banner import log_err, log_info, log_ok, log_warn

# Mount points ignored for staging virtual disks
SYSTEM_MOUNTS = {
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/libx32",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/sys",
    "/usr",
    "/snap",
}

# Known network filesystems
NETWORK_FILESYSTEMS = {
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
}


def is_network_filesystem(fstype: str, mount_point: str) -> bool:
    """Check if filesystem is a remote/network mount (CIFS, NFS, SSHFS, etc.)."""
    fs_lower = (fstype or "").strip().lower()
    if fs_lower in NETWORK_FILESYSTEMS:
        return True
    m_lower = (mount_point or "").strip().lower()
    for net_fs in ("cifs", "smb", "nfs", "sshfs", "davfs"):
        if f".{net_fs}" in fs_lower or net_fs in fs_lower:
            return True
    return False


def is_system_mount(path_str: str) -> bool:
    """Check if path is a virtual filesystem or critical system root to ignore.

    Explicitly admits removable user storage locations like /run/media/ or /media/.
    """
    clean = path_str.rstrip("/")
    for wl in ("/run/media", "/media", "/Volumes", "/mnt"):
        if clean == wl or clean.startswith(f"{wl}/"):
            return False
    for sys_m in SYSTEM_MOUNTS:
        if clean == sys_m or clean.startswith(f"{sys_m}/"):
            return True
    return False


def detect_device_transport(path_name: str, given_tran: str) -> str:
    """Detect if the underlying disk is USB, NVMe, etc. using sysfs when tran is omitted."""
    if given_tran:
        return given_tran
    dev_name = Path(path_name).name
    import re
    if dev_name.startswith("nvme"):
        m = re.match(r"(nvme\d+n\d+)", dev_name)
        base = m.group(1) if m else dev_name
    else:
        m = re.match(r"([a-z]+)", dev_name)
        base = m.group(1) if m else dev_name

    sys_block = Path(f"/sys/block/{base}")
    if sys_block.exists():
        try:
            resolved = str(sys_block.resolve()).lower()
            if "usb" in resolved:
                return "usb"
            if "nvme" in resolved:
                return "nvme"
        except Exception:
            pass
    return ""


@dataclass
class StorageCandidate:
    """Represents a mounted filesystem candidate for scratch/staging operations."""

    mount_point: Path
    available_bytes: int
    is_rotational: bool
    transport: str  # e.g., 'nvme', 'sata', 'mmc', 'usb', 'unknown'
    speed_tier: int  # 100=NVMe, 80=SSD SATA, 60=MMC, 30=HDD/USB, 10=Fallback
    is_network: bool = False
    fstype: str = ""


def get_drive_speed_tier(transport: str, is_rotational: bool, path_str: str) -> int:
    """Calculate speed tier for a drive based on bus transport and rotational flag."""
    tran_lower = (transport or "").lower()
    path_lower = path_str.lower()

    if tran_lower == "nvme" or "nvme" in path_lower:
        return 100
    if not is_rotational:
        if tran_lower == "usb" or "usb" in path_lower:
            return 70  # External USB SSD
        if tran_lower == "mmc" or "mmcblk" in path_lower:
            return 60
        return 80  # Solid State Drive (SATA/SCSI/eSATA)
    # Rotational HDD
    if tran_lower == "usb" or "usb" in path_lower:
        return 20  # External USB HDD
    return 30  # Internal SATA/SAS HDD


def is_user_writable(dir_path: Path) -> bool:
    """Check if the current user can create files/directories inside dir_path."""
    try:
        if not dir_path.exists():
            # Check parent writability
            return is_user_writable(dir_path.parent)
        test_file = dir_path / ".dev-forge-write-test"
        test_file.touch(exist_ok=True)
        test_file.unlink(missing_ok=True)
        return True
    except Exception:
        return False


def purge_local_caches_for_emergency_space() -> int:
    """Purge downloaded boxes and compiler caches to reclaim local disk space.

    Returns the total number of bytes freed.
    """
    total_freed = 0
    home_dir = Path.home()
    forge_boxes = home_dir / ".dev-forge" / "boxes"
    forge_cache = home_dir / ".dev-forge" / "cache"

    for target in [forge_boxes, forge_cache]:
        if target.is_dir():
            try:
                for entry in target.iterdir():
                    if entry.is_file():
                        total_freed += entry.stat().st_size
                        entry.unlink(missing_ok=True)
                    elif entry.is_dir():
                        for sub in entry.rglob("*"):
                            if sub.is_file():
                                total_freed += sub.stat().st_size
                        shutil.rmtree(entry, ignore_errors=True)
            except Exception:
                pass

    if total_freed > 0:
        log_ok(f"Purga preventiva de auxilio completada: liberados {total_freed / (1024**3):.2f} GB en ~/.dev-forge")
    return total_freed


def inspect_linux_storage() -> List[StorageCandidate]:
    """Inspect all mounted filesystems on Linux using lsblk JSON output."""
    candidates: List[StorageCandidate] = []
    cmd = ["lsblk", "-J", "-b", "-o", "NAME,PATH,MOUNTPOINT,FSTYPE,SIZE,FSAVAIL,ROTA,TRAN,HOTPLUG"]

    try:
        res = subprocess.run(cmd, capture_output=True, text=True, check=False)
        if res.returncode != 0:
            return []
        data = json.loads(res.stdout)
    except Exception:
        return []

    def process_node(node: dict, inherited_tran: str = "", inherited_rota: bool = False):
        tran = node.get("tran") or inherited_tran or ""
        rota = bool(node.get("rota", inherited_rota))
        mount = node.get("mountpoint")
        avail = node.get("fsavail")
        path_name = node.get("path") or node.get("name") or ""
        fstype = node.get("fstype") or ""

        if mount and avail is not None and avail > 0:
            m_path = Path(mount)
            # Filter out virtual filesystems and critical system roots
            if not is_system_mount(str(m_path)) and m_path.is_dir() and is_user_writable(m_path):
                try:
                    st = os.statvfs(mount)
                    real_avail = st.f_bavail * st.f_frsize
                    real_tran = detect_device_transport(path_name, tran)
                    tier = get_drive_speed_tier(real_tran, rota, path_name)
                    is_net = is_network_filesystem(fstype, mount)
                    candidates.append(
                        StorageCandidate(
                            mount_point=m_path,
                            available_bytes=real_avail,
                            is_rotational=rota,
                            transport=real_tran,
                            speed_tier=tier,
                            is_network=is_net,
                            fstype=fstype,
                        )
                    )
                except Exception:
                    pass

        for child in node.get("children", []):
            process_node(child, inherited_tran=tran, inherited_rota=rota)

    for dev in data.get("blockdevices", []):
        process_node(dev)

    # Always ensure user home is evaluated if writable
    user_home = Path.home()
    if is_user_writable(user_home):
        try:
            st = os.statvfs(user_home)
            avail = st.f_bavail * st.f_frsize
            if not any(c.mount_point == user_home for c in candidates):
                candidates.append(
                    StorageCandidate(
                        mount_point=user_home,
                        available_bytes=avail,
                        is_rotational=False,
                        transport="nvme" if "nvme" in str(user_home) else "internal",
                        speed_tier=80,
                    )
                )
        except Exception:
            pass

    return candidates


def inspect_generic_storage() -> List[StorageCandidate]:
    """Inspect mounted volumes on Windows/macOS or when lsblk is unavailable."""
    candidates: List[StorageCandidate] = []

    check_paths: List[Path] = [Path.home()]
    if os.name == "nt":
        import string
        for letter in string.ascii_uppercase:
            drive_root = Path(f"{letter}:\\")
            if drive_root.is_dir():
                check_paths.append(drive_root)
    else:
        for p in [Path("/mnt/data"), Path("/run/media"), Path("/media"), Path("/Volumes")]:
            if p.is_dir():
                check_paths.append(p)
                try:
                    for sub in p.iterdir():
                        if sub.is_dir():
                            check_paths.append(sub)
                            try:
                                for user_sub in sub.iterdir():
                                    if user_sub.is_dir():
                                        check_paths.append(user_sub)
                            except Exception:
                                pass
                except Exception:
                    pass

    seen_mounts = set()
    for p in check_paths:
        try:
            if not is_user_writable(p):
                continue
            if not (os.path.ismount(p) or p == Path.home()):
                continue
            total, used, free = shutil.disk_usage(p)
            resolved = p.resolve()
            if resolved in seen_mounts:
                continue
            seen_mounts.add(resolved)
            # Check filesystem type if possible via /proc/mounts
            fstype = ""
            try:
                if Path("/proc/mounts").exists():
                    with open("/proc/mounts", "r", encoding="utf-8") as f:
                        for line in f:
                            parts = line.split()
                            if len(parts) >= 3 and parts[1] == str(p):
                                fstype = parts[2]
                                break
            except Exception:
                pass
            is_net = is_network_filesystem(fstype, str(p))
            candidates.append(
                StorageCandidate(
                    mount_point=p,
                    available_bytes=free,
                    is_rotational=False,
                    transport="unknown",
                    speed_tier=50,
                    is_network=is_net,
                    fstype=fstype,
                )
            )
        except Exception:
            pass

    return candidates


def get_all_storage_candidates() -> List[StorageCandidate]:
    """Get list of candidate storage volumes sorted by speed tier and available space."""
    candidates = []
    seen = set()

    if os.name != "nt" and shutil.which("lsblk"):
        for c in inspect_linux_storage():
            res = c.mount_point.resolve()
            if res not in seen:
                seen.add(res)
                candidates.append(c)

    for c in inspect_generic_storage():
        res = c.mount_point.resolve()
        if res not in seen:
            seen.add(res)
            candidates.append(c)

    return candidates


def select_fastest_staging_dir(
    required_bytes: int,
    preferred_dir: Path,
    explicit_staging: Optional[Path] = None,
) -> Path:
    """Select the fastest storage directory that has sufficient capacity (required_bytes * 1.1).

    If explicit_staging is provided or FORGE_STAGING_DIR is set, validates and uses it.
    If no volume has enough space, runs emergency cache purge.
    If still insufficient, prompts the user interactively in terminal to connect/mount an external drive.
    """
    safety_margin = int(required_bytes * 1.1)

    # 0. Check explicit staging path (argument or env var)
    staging_env = os.environ.get("FORGE_STAGING_DIR")
    target_explicit = explicit_staging or (Path(staging_env) if staging_env else None)

    if target_explicit:
        if is_user_writable(target_explicit):
            try:
                _, _, free = shutil.disk_usage(target_explicit)
                if free >= safety_margin:
                    staged_path = target_explicit / ".dev-forge-staging"
                    staged_path.mkdir(parents=True, exist_ok=True)
                    log_info(f"Utilizando directorio de staging explícito: {staged_path}")
                    return staged_path
                else:
                    log_warn(
                        f"El directorio explícito ({target_explicit}) solo tiene {free / (1024**3):.2f} GB "
                        f"(requeridos: {safety_margin / (1024**3):.2f} GB)."
                    )
            except Exception as e:
                log_warn(f"Error verificando ruta explícita: {e}")
        else:
            log_warn(f"Sin permisos de escritura en la ruta explícita: {target_explicit}")

    # 1. Check preferred directory first
    if is_user_writable(preferred_dir):
        try:
            _, _, free = shutil.disk_usage(preferred_dir)
            if free >= safety_margin:
                return preferred_dir
        except Exception:
            pass

    log_warn(
        f"El directorio preferido ({preferred_dir}) no dispone de espacio suficiente "
        f"(requerido: {safety_margin / (1024**3):.2f} GB). Evaluando unidades del host..."
    )

    # Loop to allow interactive connection/mounting of an external drive
    first_attempt = True
    while True:
        candidates = get_all_storage_candidates()
        valid_candidates = [c for c in candidates if c.available_bytes >= safety_margin]

        # Prioritize local storage over network filesystems
        local_valid = [c for c in valid_candidates if not c.is_network]
        network_valid = [c for c in valid_candidates if c.is_network]

        if local_valid:
            # Sort descending by speed_tier first, then available_bytes
            local_valid.sort(key=lambda c: (c.speed_tier, c.available_bytes), reverse=True)
            best = local_valid[0]

            log_info(
                f"Unidad óptima seleccionada: {best.mount_point} "
                f"[Tipo: {best.transport or 'disco'}, Tier: {best.speed_tier}, "
                f"Libre: {best.available_bytes / (1024**3):.2f} GB]"
            )

            staging_path = best.mount_point / ".dev-forge-staging"
            try:
                staging_path.mkdir(parents=True, exist_ok=True)
                return staging_path
            except Exception:
                return best.mount_point

        # If no local storage has space, but there are network filesystems with sufficient capacity:
        if network_valid:
            network_valid.sort(key=lambda c: c.available_bytes, reverse=True)
            net_best = network_valid[0]
            req_gb = safety_margin / (1024**3)
            avail_gb = net_best.available_bytes / (1024**3)

            print("\n" + "=" * 64)
            log_warn(
                f"No hay suficiente espacio en unidades locales ({req_gb:.2f} GB requeridos).\n"
                f"Se ha detectado la unidad de red '{net_best.mount_point}' "
                f"({net_best.fstype or 'red'}, {avail_gb:.2f} GB disponibles)."
            )
            print("=" * 64)
            try:
                net_ans = input(">> ¿Desea realizar la operación de staging en esta ubicación de red? (s/N): ").strip()
            except (EOFError, KeyboardInterrupt):
                log_err("Operación cancelada por el usuario.")
                sys.exit(1)

            if net_ans.lower() in ("s", "si", "y", "yes"):
                log_info(f"Utilizando unidad de red confirmada por el usuario: {net_best.mount_point}")
                staging_path = net_best.mount_point / ".dev-forge-staging"
                try:
                    staging_path.mkdir(parents=True, exist_ok=True)
                    return staging_path
                except Exception:
                    return net_best.mount_point

        # If not enough space on first attempt, run emergency cache purge
        if first_attempt:
            first_attempt = False
            log_warn("Espacio insuficiente en todas las unidades. Intentando purga preventiva de cachés locales...")
            freed = purge_local_caches_for_emergency_space()
            if freed > 0:
                continue

        # Interactive prompt for external drive
        req_gb = safety_margin / (1024**3)
        print("\n" + "=" * 64)
        log_warn(f"ESPACIO INSUFICIENTE: Se requieren al menos {req_gb:.2f} GB libres contiguos.")
        print(f"  - Disco preferido: {preferred_dir}")
        print("  - Por favor, conecta o monta un disco externo (HDD USB, SSD externo o partición con espacio).")
        print("  - Una vez montado con permisos de escritura, pulsa [ENTER] para reescanear.")
        print("  - (O escribe 'q' y pulsa ENTER para cancelar la operación de compactación).")
        print("=" * 64)

        try:
            user_input = input(">> Presiona [ENTER] tras conectar/montar el disco (o 'q' para salir): ").strip()
        except (EOFError, KeyboardInterrupt):
            log_err("Operación cancelada por el usuario.")
            sys.exit(1)

        if user_input.lower() == "q":
            log_err("Operación cancelada por el usuario al no haber disco disponible.")
            sys.exit(1)

        log_info("Reescaneando almacenamiento del sistema...")
