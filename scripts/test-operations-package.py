#!/usr/bin/env python3
"""Exercise the clone-free launcher using disposable state and adapters."""

import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


load("operations_package", ROOT / "devops/scripts/operations-package.py")
launcher = load("launcher", ROOT / "scripts/operations-launcher.py")
PIN = "a" * 40


class OperationsPackageTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.store = self.root / "store"
        self.store.mkdir()
        self.env = mock.patch.dict(os.environ, {"MARREQ_REPO_ROOT": str(self.root)})
        self.env.start()
        self.addCleanup(self.env.stop)
        self.seed, self.seed_sha = self.archive("seed")
        launcher.dispatch(self.store, "seed", ["v0.2.4", PIN, self.seed_sha, str(self.seed)])

    def archive(self, name, extra=None):
        path = self.root / f"{name}.tar.gz"
        with tarfile.open(path, "w:gz") as archive:
            for filename in sorted(launcher.REQUIRED | {"toolbox/publish-backup.sh"}):
                data = name.encode()
                record = tarfile.TarInfo(filename)
                record.size = len(data)
                record.mode = 0o755
                archive.addfile(record, io.BytesIO(data))
            if extra:
                archive.addfile(extra)
        return path, hashlib.sha256(path.read_bytes()).hexdigest()

    def request(self, tag, dry_run=False):
        os.environ["SSH_ORIGINAL_COMMAND"] = f"deploy {'--dry-run ' if dry_run else ''}{tag}"
        launcher.dispatch(self.store, "ssh", [])

    def active(self):
        return json.loads((self.store / "active.json").read_text())

    def release(self, path, digest):
        return (
            mock.patch.object(launcher, "verified_operations", return_value=("https://example.invalid", digest, PIN)),
            mock.patch.object(launcher, "download", side_effect=lambda url, limit, destination: destination.write_bytes(path.read_bytes())),
        )

    def test_bootstrap_without_a_checkout(self):
        for name in ("install-operations-host.sh", "operations-launcher.py"):
            (self.root / name).write_bytes((ROOT / "scripts" / name).read_bytes())
        archive = self.root / "host-seed.tar.gz"
        subprocess.run([sys.executable, ROOT / "scripts/build-operations-package.py", archive], check=True)
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        home, bin_dir = self.root / "home", self.root / "bin"
        home.mkdir()
        bin_dir.mkdir()
        systemctl = bin_dir / "systemctl"
        systemctl.write_text("#!/bin/sh\ntest \"$1\" = --user\n")
        systemctl.chmod(0o700)
        env = {**os.environ, "HOME": str(home), "PATH": f"{bin_dir}:{os.environ['PATH']}",
               "XDG_CONFIG_HOME": str(home / ".config"),
               "MARREQ_OPERATIONS_HOME": str(home / "ops")}
        command = ["bash", self.root / "install-operations-host.sh", "v0.2.4", PIN, digest,
                   archive, ROOT / "devops/scripts/operations-package.py"]
        for _ in range(2):
            subprocess.run(command, cwd=self.root, env=env, check=True, capture_output=True)
        service = home / ".config/systemd/user/marreq-backup.service"
        self.assertIn(f"ExecStart={home}/bin/marreq-backup-entry", service.read_text())
        self.assertTrue((home / "bin/marreq-deploy-entry").is_file())
        if os.environ.get("MARREQ_TEST_OPERATIONS_LIVE") == "true":
            subprocess.run(["bash", ROOT / "devops/tests/compose-live.sh",
                            home / "ops" / digest / "toolbox"], cwd=self.root, check=True)

    def test_selective_activation_and_backup(self):
        package, digest = self.archive("upgrade")
        verify, download = self.release(package, digest)
        with verify, download as fetch, mock.patch.object(launcher, "run_adapter") as run:
            self.request("v0.2.5", dry_run=True)
            self.assertEqual(self.active()["sha256"], self.seed_sha)
            self.assertFalse((self.store / digest).exists())
            self.request("v0.2.5")
            self.request("v0.2.5")
            self.assertEqual(fetch.call_count, 2)
            launcher.dispatch(self.store, "backup", [])
            run.assert_called_with(self.store / digest, "backup")
        self.assertEqual(self.active()["sha256"], digest)
        self.assertTrue((self.store / self.seed_sha).is_dir())
        with self.assertRaisesRegex(ValueError, "stale"):
            self.request("v0.2.4")

    def test_failed_apply_keeps_active_package(self):
        package, digest = self.archive("bad-health")
        verify, download = self.release(package, digest)
        with verify, download, mock.patch.object(launcher, "run_adapter",
                                                  side_effect=subprocess.CalledProcessError(1, ["adapter"])):
            with self.assertRaises(subprocess.CalledProcessError):
                self.request("v0.2.5")
        self.assertEqual(self.active()["sha256"], self.seed_sha)

    def test_traversal_links_and_corruption_are_rejected(self):
        link = tarfile.TarInfo("toolbox/link")
        link.type = tarfile.SYMTYPE
        link.linkname = "/etc/passwd"
        for extra in (tarfile.TarInfo("toolbox/../escape"), link):
            with self.subTest(extra=extra.name):
                package, digest = self.archive("unsafe", extra)
                with self.assertRaisesRegex(ValueError, "invalid operations package member"):
                    launcher.install_package(self.store, digest, package, launcher.ROOTS, launcher.REQUIRED)
                self.assertFalse((self.store / digest).exists())
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            launcher.install_package(self.store, "f" * 64, self.seed, launcher.ROOTS, launcher.REQUIRED)
        stored = self.store / self.seed_sha / "toolbox/compose-deploy.sh"
        stored.write_text("changed")
        with self.assertRaisesRegex(ValueError, "file changed"):
            launcher.installed_package(self.store, self.seed_sha)


if __name__ == "__main__":
    unittest.main()
