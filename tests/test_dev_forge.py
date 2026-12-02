"""Unit tests for Python dev_forge orchestrator using unittest."""

import tempfile
import unittest
from pathlib import Path
from dev_forge.detector import ProjectTypeKind, PythonManager, detect_project_type
from dev_forge.hardware import detect_hardware


class TestDevForge(unittest.TestCase):
    def test_hardware_detection(self):
        hw = detect_hardware()
        self.assertGreaterEqual(hw.logical_cores, 1)
        self.assertGreaterEqual(hw.physical_cores, 1)
        self.assertGreater(hw.total_ram_mb, 1024)
        self.assertNotEqual(hw.keyboard_layout, "")

    def test_detect_rust_project(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "Cargo.toml").write_text('[package]\nname = "test-pkg"\nversion = "0.1.0"', encoding="utf-8")
            pt = detect_project_type(p)
            self.assertEqual(pt.kind, ProjectTypeKind.RUST)

    def test_detect_python_uv(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "uv.lock").write_text("# uv lockfile", encoding="utf-8")
            pt = detect_project_type(p)
            self.assertEqual(pt.kind, ProjectTypeKind.PYTHON)
            self.assertIsNotNone(pt.python_details)
            self.assertEqual(pt.python_details.manager, PythonManager.UV)

    def test_detect_python_multipython(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "requirements.txt").write_text("pytest\n", encoding="utf-8")
            (p / "tox.ini").write_text("[tox]\nenvlist = py310,py311\n", encoding="utf-8")
            pt = detect_project_type(p)
            self.assertEqual(pt.kind, ProjectTypeKind.PYTHON)
            self.assertIsNotNone(pt.python_details)
            self.assertTrue(pt.python_details.is_multipython)
            self.assertEqual(pt.python_details.matrix_tool, "tox")

    def test_detect_c_cpp(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "CMakeLists.txt").write_text("cmake_minimum_required(VERSION 3.10)\nproject(demo C)", encoding="utf-8")
            pt = detect_project_type(p)
            self.assertEqual(pt.kind, ProjectTypeKind.CCPP)

    def test_detect_go(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "go.mod").write_text("module demo\n\ngo 1.23\n", encoding="utf-8")
            pt = detect_project_type(p)
            self.assertEqual(pt.kind, ProjectTypeKind.GO)

    def test_detect_node(self):
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "package.json").write_text('{"name": "demo", "version": "1.0.0"}', encoding="utf-8")
            pt = detect_project_type(p)
            self.assertEqual(pt.kind, ProjectTypeKind.NODE)

    def test_cache_size_calculation(self):
        from dev_forge.cache import get_dir_size
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "a.bin").write_bytes(b"12345")
            (p / "sub").mkdir()
            (p / "sub" / "b.bin").write_bytes(b"67890")
            self.assertEqual(get_dir_size(p), 10)

    def test_version_extraction(self):
        from dev_forge.detector import extract_project_version
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "Cargo.toml").write_text('[package]\nname = "demo"\nversion = "2.1.3-beta"', encoding="utf-8")
            ver = extract_project_version(p)
            self.assertEqual(ver.raw, "2.1.3-beta")
            self.assertEqual(ver.wix, "2.1.3")

    def test_parse_ssh_config(self):
        from dev_forge.ide import parse_ssh_config
        sample = "Host forge-linux\n  HostName 127.0.0.1\n  User vagrant\n  Port 2200\n  IdentityFile \"/path/to/key\"\n"
        h, p, u, k = parse_ssh_config(sample)
        self.assertEqual(h, "127.0.0.1")
        self.assertEqual(p, "2200")
        self.assertEqual(u, "vagrant")
        self.assertEqual(k, "/path/to/key")

    def test_inject_vscode_profile(self):
        from dev_forge.ide import inject_vscode_profile
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            inject_vscode_profile(p, "rust")
            ext_file = p / ".vscode" / "extensions.json"
            self.assertTrue(ext_file.is_file())
            content = ext_file.read_text(encoding="utf-8")
            self.assertIn("rust-lang.rust-analyzer", content)


    def test_extract_project_name(self):
        from dev_forge.detector import extract_project_name
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "Cargo.toml").write_text('[package]\nname = "lexishield"\nversion = "2.0.1"', encoding="utf-8")
            self.assertEqual(extract_project_name(p), "lexishield")

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "pyproject.toml").write_text('[project]\nname = "hashforge-py"\n', encoding="utf-8")
            self.assertEqual(extract_project_name(p), "hashforge-py")

        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "package.json").write_text('{"name": "@org/web-app"}', encoding="utf-8")
            self.assertEqual(extract_project_name(p), "web-app")

    def test_menu_prompt_defaults(self):
        from unittest.mock import patch
        from dev_forge.menu import prompt_menu

        class DummyArgs:
            def __init__(self):
                self.project = Path("/dummy/proj")
                self.component = None
                self.target = None
                self.package = None
                self.profile = None
                self.test = False

        args = DummyArgs()
        with patch("builtins.input", return_value=""):
            prompt_menu(args)

        self.assertEqual(args.component, "all")
        self.assertEqual(args.target, "all")
        self.assertEqual(args.package, "all")
        self.assertEqual(args.profile, "release")

    def test_menu_prompt_test_selection(self):
        from unittest.mock import patch
        from dev_forge.menu import prompt_menu

        class DummyArgs:
            def __init__(self):
                self.project = Path("/dummy/proj")
                self.component = None
                self.target = None
                self.package = None
                self.profile = None
                self.test = False

        args = DummyArgs()
        # Option 4 for component (test), 2 for Linux, 4 for single, 2 for test profile
        with patch("builtins.input", side_effect=["4", "2", "4", "2"]):
            prompt_menu(args)

        self.assertEqual(args.component, "test")
        self.assertTrue(args.test)
        self.assertEqual(args.target, "linux")
        self.assertEqual(args.package, "single")
        self.assertEqual(args.profile, "test")

    def test_expand_path_and_recents(self):
        from unittest.mock import patch
        from dev_forge.config import expand_path, load_recent_projects, save_recent_project
        self.assertEqual(expand_path("test/rel"), Path("test/rel"))
        home_expanded = expand_path("~")
        self.assertEqual(home_expanded, Path.home())

        with tempfile.TemporaryDirectory() as tmp:
            tmp_cfg = Path(tmp)
            with patch("dev_forge.config.get_user_config_dir", return_value=tmp_cfg):
                p = tmp_cfg / "my_project"
                p.mkdir()
                save_recent_project(p)
                recents = load_recent_projects()
                self.assertTrue(any(r == p.resolve() for r in recents))

    def test_cli_optional_project(self):
        from dev_forge.cli import create_parser
        parser = create_parser()
        args = parser.parse_args(["build"])
        self.assertIsNone(args.project)
        args_with_p = parser.parse_args(["build", "-p", "/some/path"])
        self.assertEqual(args_with_p.project, Path("/some/path"))


    def test_versioned_binary_naming_convention(self):
        from dev_forge.detector import extract_project_version, extract_project_name
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp)
            (p / "Cargo.toml").write_text('[package]\nname = "lexishield"\nversion = "2.0.1"', encoding="utf-8")
            ver = extract_project_version(p)
            app = extract_project_name(p)
            raw = ver.raw
            
            # Canonical and versioned format assertions
            canonical_cli = f"{app}-linux-amd64-cli"
            versioned_cli = f"{app}-{raw}-linux-amd64-cli"
            canonical_win_cli = f"{app}-windows-amd64.exe"
            versioned_win_cli = f"{app}-{raw}-windows-amd64.exe"
            canonical_gui = f"{app}-gui-portable-linux.x86_64"
            versioned_gui = f"{app}-gui-portable-{raw}-linux.x86_64"
            canonical_win_gui = f"{app}-gui-portable-windows.x86_64.exe"
            versioned_win_gui = f"{app}-gui-portable-{raw}-windows.x86_64.exe"

            self.assertEqual(canonical_cli, "lexishield-linux-amd64-cli")
            self.assertEqual(versioned_cli, "lexishield-2.0.1-linux-amd64-cli")
            self.assertEqual(canonical_win_cli, "lexishield-windows-amd64.exe")
            self.assertEqual(versioned_win_cli, "lexishield-2.0.1-windows-amd64.exe")
            self.assertEqual(canonical_gui, "lexishield-gui-portable-linux.x86_64")
            self.assertEqual(versioned_gui, "lexishield-gui-portable-2.0.1-linux.x86_64")
            self.assertEqual(canonical_win_gui, "lexishield-gui-portable-windows.x86_64.exe")
            self.assertEqual(versioned_win_gui, "lexishield-gui-portable-2.0.1-windows.x86_64.exe")


    def test_forge_dir_isolation_from_client_vagrantfile(self):
        from dev_forge.vagrant import is_dev_forge_root
        with tempfile.TemporaryDirectory() as tmp:
            client_dir = Path(tmp)
            # A client project that happens to have a Vagrantfile
            (client_dir / "Vagrantfile").write_text("# client vagrantfile", encoding="utf-8")
            self.assertFalse(is_dev_forge_root(client_dir))

            # dev-forge has its ansible/linux.yml
            (client_dir / "provision" / "ansible").mkdir(parents=True)
            (client_dir / "provision" / "ansible" / "linux.yml").write_text("# ansible", encoding="utf-8")
            self.assertTrue(is_dev_forge_root(client_dir))

    def test_cli_runner_parser(self):
        from dev_forge.cli import create_parser
        parser = create_parser()

        # runner up
        args = parser.parse_args(["runner", "up", "--provision"])
        self.assertEqual(args.subcommand, "runner")
        self.assertEqual(args.runner_action, "up")
        self.assertTrue(args.provision)

        # runner register
        args = parser.parse_args(["runner", "register", "token-xyz", "https://gitlab.example.com"])
        self.assertEqual(args.runner_action, "register")
        self.assertEqual(args.token, "token-xyz")
        self.assertEqual(args.url, "https://gitlab.example.com")

    def test_join_bash_commands_safety(self):
        from dev_forge.vagrant import join_bash_commands, validate_bash_syntax_failfast

        # Simulates the exact failure case: valid loop with trailing semicolons and whitespaces
        part1 = "mkdir -p /workspace/dist; for f in a b; do echo $f; done; "
        part2 = "echo '[dev-forge : macOS : AVISO] Test aviso.'; "
        combined = join_bash_commands([part1, part2])

        self.assertNotIn("; ;", combined)
        self.assertNotIn(";;", combined)
        # Verify valid bash syntax via failfast helper (should not raise SystemExit)
        validate_bash_syntax_failfast(combined, "test_bash")

    def test_join_powershell_commands_safety(self):
        from dev_forge.vagrant import join_powershell_commands

        part1 = "Set-Location C:\\workspace; cargo build --release; "
        part2 = "if (Test-Path dist) { Write-Host 'Done' }; "
        combined = join_powershell_commands([part1, part2])

        self.assertNotIn("; ;", combined)
        self.assertIn("\n", combined)
        self.assertTrue(combined.startswith("Set-Location"))

    def test_cli_compact_parser_and_normalization(self):
        from dev_forge.cli import create_parser
        from dev_forge.compact import normalize_machine_name

        parser = create_parser()
        # Default target
        args = parser.parse_args(["compact"])
        self.assertEqual(args.subcommand, "compact")
        self.assertEqual(args.machine, "all")

        # Specific target aliases
        args_win = parser.parse_args(["compact", "windows"])
        self.assertEqual(args_win.machine, "windows")
        self.assertIsNone(args_win.staging_dir)
        self.assertEqual(normalize_machine_name("windows"), "forge-windows")
        self.assertEqual(normalize_machine_name("linux"), "forge-linux")
        self.assertEqual(normalize_machine_name("runner"), "forge-runner")
        self.assertIsNone(normalize_machine_name("unknown-vm"))

        # Explicit staging-dir
        args_staging = parser.parse_args(["compact", "linux", "--staging-dir", "/tmp/staging"])
        self.assertEqual(args_staging.staging_dir, Path("/tmp/staging"))

    def test_storage_writability_and_purge(self):
        from dev_forge.storage import is_user_writable, purge_local_caches_for_emergency_space

        with tempfile.TemporaryDirectory() as tmpdir:
            tmp_path = Path(tmpdir)
            self.assertTrue(is_user_writable(tmp_path))
            self.assertFalse(is_user_writable(Path("/root/forbidden-test-dir-12345")))

        # Purge shouldn't crash
        freed = purge_local_caches_for_emergency_space()
        self.assertGreaterEqual(freed, 0)

    def test_storage_speed_tiering(self):
        from dev_forge.storage import get_drive_speed_tier, is_system_mount, is_network_filesystem

        self.assertTrue(is_network_filesystem("cifs", "/mnt/familia"))
        self.assertTrue(is_network_filesystem("smbfs", "/Volumes/share"))
        self.assertTrue(is_network_filesystem("nfs", "/mnt/nfs_share"))
        self.assertTrue(is_network_filesystem("fuse.sshfs", "/home/user/remote"))
        self.assertFalse(is_network_filesystem("ext4", "/mnt/data"))
        self.assertFalse(is_network_filesystem("btrfs", "/"))
        self.assertFalse(is_network_filesystem("ntfs", "/run/media/user/WD"))

        nvme = get_drive_speed_tier("nvme", False, "/dev/nvme0n1p1")
        ssd = get_drive_speed_tier("sata", False, "/dev/sda1")
        usb_ssd = get_drive_speed_tier("usb", False, "/dev/sdd1")
        mmc = get_drive_speed_tier("mmc", False, "/dev/mmcblk0p1")
        hdd = get_drive_speed_tier("sata", True, "/dev/sdb1")
        usb_hdd = get_drive_speed_tier("usb", True, "/dev/sdc1")

        self.assertGreater(nvme, ssd)
        self.assertGreater(ssd, usb_ssd)
        self.assertGreater(usb_ssd, mmc)
        self.assertGreater(mmc, hdd)
        self.assertGreater(hdd, usb_hdd)

        # External media whitelist
        self.assertFalse(is_system_mount("/run/media/olorinj/WD Elements AE"))
        self.assertFalse(is_system_mount("/run/media"))
        self.assertFalse(is_system_mount("/media/user/external-disk"))
        self.assertFalse(is_system_mount("/media"))
        self.assertFalse(is_system_mount("/Volumes/Backup"))
        self.assertFalse(is_system_mount("/mnt/data"))
        self.assertFalse(is_system_mount("/mnt"))

        # Critical system mounts
        self.assertTrue(is_system_mount("/bin"))
        self.assertTrue(is_system_mount("/boot"))
        self.assertTrue(is_system_mount("/run/systemd"))
        self.assertTrue(is_system_mount("/run/user/1000"))


if __name__ == "__main__":
    unittest.main()
