"""Smart storage detection and staging tiering by drive speed and available space."""

import json
import os
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import List, Optional

from dev_forge.banner import log_info, log_warn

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


@dataclass
class StorageCandidate:
    """Represents a mounted filesystem candidate for scratch/staging operations."""

    mount_point: Path
    available_bytes: int
    is_rotational: bool
    transport: str  # e.g., 'nvme', 'sata', 'mmc', 'usb', 'unknown'
    speed_tier: int  # 100=NVMe, 80=SSD SATA, 60=MMC, 30=HDD/USB, 10=Fallback


def get_drive_speed_tier(transport: str, is_rotational: bool, path_str: str) -> int:
    """Calculate speed tier for a drive based on bus transport and rotational flag."""
    tran_lower = (transport or "").lower()
    path_lower = path_str.lower()

    if tran_lower == "nvme" or "nvme" in path_lower:
        return 100
    if not is_rotational:
        if tran_lower == "mmc" or "mmcblk" in path_lower:
            return 60
        return 80  # Solid State Drive (SATA/SCSI/eSATA)
    # Rotational HDD
    if tran_lower == "usb" or "usb" in path_lower:
        return 20  # External USB HDD
    return 30  # Internal SATA/SAS HDD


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

        if mount and avail is not None and avail > 0:
            m_path = Path(mount)
            # Filter out virtual filesystems and critical system roots
            is_sys = any(
                str(m_path) == sys_m or str(m_path).startswith(f"{sys_m}/")
                for sys_m in SYSTEM_MOUNTS
            )
            if not is_sys and m_path.is_dir():
                try:
                    # Double-check real available space via os.statvfs
                    st = os.statvfs(mount)
                    real_avail = st.f_bavail * st.f_frsize
                    tier = get_drive_speed_tier(tran, rota, path_name)
                    candidates.append(
                        StorageCandidate(
                            mount_point=m_path,
                            available_bytes=real_avail,
                            is_rotational=rota,
                            transport=tran,
                            speed_tier=tier,
                        )
                    )
                except Exception:
                    pass

        for child in node.get("children", []):
            process_node(child, inherited_tran=tran, inherited_rota=rota)

    for dev in data.get("blockdevices", []):
        process_node(dev)

    return candidates


def inspect_generic_storage() -> List[StorageCandidate]:
    """Inspect mounted volumes on Windows/macOS or when lsblk is unavailable."""
    candidates: List[StorageCandidate] = []

    # Check common fallback locations
    check_paths: List[Path] = [Path.home()]
    if os.name == "nt":
        import string
        for letter in string.ascii_uppercase:
            drive_root = Path(f"{letter}:\\")
            if drive_root.is_dir():
                check_paths.append(drive_root)
    else:
        for p in [Path("/mnt/data"), Path("/Volumes"), Path("/tmp")]:
            if p.is_dir():
                check_paths.append(p)

    seen_mounts = set()
    for p in check_paths:
        try:
            total, used, free = shutil.disk_usage(p)
            resolved = p.resolve()
            if resolved in seen_mounts:
                continue
            seen_mounts.add(resolved)
            candidates.append(
                StorageCandidate(
                    mount_point=p,
                    available_bytes=free,
                    is_rotational=False,
                    transport="unknown",
                    speed_tier=50,
                )
            )
        except Exception:
            pass

    return candidates


def get_all_storage_candidates() -> List[StorageCandidate]:
    """Get list of candidate storage volumes sorted by speed tier and available space."""
    if os.name != "nt" and shutil.which("lsblk"):
        candidates = inspect_linux_storage()
        if candidates:
            return candidates
    return inspect_generic_storage()


def select_fastest_staging_dir(required_bytes: int, preferred_dir: Path) -> Path:
    """Select the fastest storage directory that has sufficient capacity (required_bytes * 1.1).

    Priority:
    1. preferred_dir if it already has sufficient space.
    2. Candidate with highest speed_tier (NVMe > SSD > MMC > HDD).
    3. Largest available space as tiebreaker.
    """
    safety_margin = int(required_bytes * 1.1)

    # 1. Check preferred directory first
    try:
        _, _, free = shutil.disk_usage(preferred_dir)
        if free >= safety_margin:
            return preferred_dir
    except Exception:
        pass

    log_warn(
        f"El directorio preferido ({preferred_dir}) no dispone de espacio suficiente "
        f"(requerido: {safety_margin / (1024**3):.2f} GB). Buscando unidad más rápida con capacidad..."
    )

    candidates = get_all_storage_candidates()
    valid_candidates = [c for c in candidates if c.available_bytes >= safety_margin]

    if not valid_candidates:
        # Fallback to candidate with maximum available space even if below safety margin
        if candidates:
            best_by_space = max(candidates, key=lambda c: c.available_bytes)
            staging_path = best_by_space.mount_point / ".dev-forge-staging"
            staging_path.mkdir(parents=True, exist_ok=True)
            return staging_path
        return preferred_dir

    # Sort descending by speed_tier first, then available_bytes
    valid_candidates.sort(key=lambda c: (c.speed_tier, c.available_bytes), reverse=True)
    best = valid_candidates[0]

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
        # If cannot create hidden staging folder, use mount point directly
        return best.mount_point
