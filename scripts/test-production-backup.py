#!/usr/bin/env python3
"""Exercise the hosted backup adapter with a disposable project and fake Docker."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

SCRIPTS = Path(__file__).resolve().parent


class ProductionBackupTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.checkout = self.root / "product"
        self.scripts = self.checkout / "scripts"
        self.scripts.mkdir(parents=True)
        for name in ("marreq-production-backup.sh", "resolve-postgres.sh"):
            shutil.copy2(SCRIPTS / name, self.scripts / name)
        (self.checkout / "docker").mkdir()
        for suffix in ("light.github", "persistence", "release"):
            (self.checkout / "docker" / f"docker-compose.{suffix}.yml").touch()
        real_tools = Path(os.environ["MARREQ_TEST_DEVOPS"]) / "scripts"
        self.toolbox = self.root / "toolbox"
        self.toolbox.mkdir()
        for name in ("operation-lock.sh", "publish-backup.sh", "publish-file.sh", "backup-retention.sh"):
            (self.toolbox / name).symlink_to(real_tools / name)
        self.executable(self.scripts / "require-devops.sh", 'printf "%s\\n" "$TOOLBOX"')
        self.executable(self.root / "df", "printf 'header\\nfixture 100 1 99 1%% /\\n'")
        self.executable(self.root / "docker", r'''
printf '%s\n' "$*" >> "$CALLS"
case "$1" in
  compose) if [[ "${*: -1}" == db ]]; then echo 123456789abc; else echo 123456789def; fi ;;
  inspect) echo '[{"Id":"123456789abc","State":{"Running":true},"Config":{"Labels":{"com.docker.compose.project":"fixture","com.docker.compose.service":"db","com.docker.compose.oneoff":"False"}}}]' ;;
  exec)
    case "$3" in
      psql)
        if [[ "$*" == *system_identifier* ]]; then echo "${CLUSTER:-42}"
        else [[ ${UMAMI:-f} != error ]] || exit 4; echo "${UMAMI:-f}"; fi ;;
      pg_dump)
        if [[ "$*" == *' -d umami '* && ${FAIL_DUMP:-no} == yes ]]; then exit 4; fi
        echo 'dump fixture' ;;
      pg_dumpall) echo 'globals fixture' ;;
      sh) if [[ "$*" == *wc* ]]; then echo 0; fi ;;
      *) exit 9 ;;
    esac ;;
  *) exit 9 ;;
esac
''')
        self.env = {
            **os.environ,
            "PATH": f"{self.root}:{os.environ['PATH']}",
            "TOOLBOX": str(self.toolbox),
            "CALLS": str(self.root / "calls"),
            "MARREQ_REPO_ROOT": str(self.checkout),
            "MARREQ_BACKUP_ROOT": str(self.root / "backups"),
            "MARREQ_BACKUP_LOG_DIR": str(self.root / "logs"),
            "MARREQ_OPERATIONS_LOCK": str(self.root / "lock"),
            "MARREQ_COMPOSE_PROJECT": "fixture",
            "MARREQ_EXPECTED_PG_CLUSTER_ID": "42",
            "MARREQ_MIN_DISK_MB": "0",
            "MARREQ_BACKUP_KEEP_DAILY": "1",
            "MARREQ_BACKUP_KEEP_WEEKLY": "0",
            "MARREQ_BACKUP_OFFSITE_CMD": "",
        }

    def executable(self, path, body):
        path.write_text("#!/usr/bin/env bash\nset -euo pipefail\n" + body)
        path.chmod(0o700)

    def backup(self, **env):
        return subprocess.run(
            [self.scripts / "marreq-production-backup.sh"],
            env={**self.env, **env}, text=True, capture_output=True, timeout=30,
        )

    def snapshots(self):
        return list((self.root / "backups").glob("daily-*"))

    def test_packaged_backup_does_not_need_checkout_tool_resolution(self):
        (self.scripts / "require-devops.sh").unlink()
        result = self.backup(MARREQ_VERIFIED_TOOLBOX=str(self.toolbox))
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assertEqual(len(self.snapshots()), 1)

    def test_wrong_cluster_stops_before_dump(self):
        result = self.backup(CLUSTER="43")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cluster identity mismatch", result.stderr + result.stdout)
        self.assertNotIn("pg_dump", (self.root / "calls").read_text())
        self.assertEqual(self.snapshots(), [])

    def test_confirmed_absence_publishes_without_umami(self):
        result = self.backup()
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        snapshot, = self.snapshots()
        self.assertFalse((snapshot / "postgres/umami.dump").exists())
        self.assertEqual(json.loads((snapshot / "backup-meta.json").read_text())["databases"], ["marreq", "globals"])
        self.assertTrue((snapshot.parent / ".last-successful-prune").is_file())

    def test_umami_query_failure_and_dump_failure_never_publish(self):
        for env in ({"UMAMI": "error"}, {"UMAMI": "t", "FAIL_DUMP": "yes"}):
            with self.subTest(env=env):
                self.assertNotEqual(self.backup(**env).returncode, 0)
                self.assertEqual(self.snapshots(), [])

    def test_offsite_failure_preserves_local_copy_and_defers_cleanup(self):
        result = self.backup(MARREQ_BACKUP_OFFSITE_CMD="exit 9")
        self.assertNotEqual(result.returncode, 0)
        snapshot, = self.snapshots()
        self.assertFalse((snapshot.parent / ".last-successful-prune").exists())

    def test_cleanup_failure_does_not_advance_the_marker(self):
        prune = self.toolbox / "backup-retention.sh"
        prune.unlink()
        self.executable(prune, "exit 12")
        backup_root = self.root / "backups"
        backup_root.mkdir()
        marker = backup_root / ".last-successful-prune"
        marker.write_text("1\n")
        result = self.backup()
        self.assertEqual(result.returncode, 12, result.stderr + result.stdout)
        self.assertEqual(marker.read_text(), "1\n")
        self.assertEqual(len(self.snapshots()), 1)

    def test_recent_cleanup_marker_is_preserved(self):
        backup_root = self.root / "backups"
        backup_root.mkdir()
        marker = backup_root / ".last-successful-prune"
        marker.write_text(subprocess.check_output(["date", "+%s"], text=True))
        before = marker.stat().st_mtime_ns
        result = self.backup()
        self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
        self.assertEqual(marker.stat().st_mtime_ns, before)


if __name__ == "__main__":
    unittest.main()
