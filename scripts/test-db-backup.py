#!/usr/bin/env python3
"""Standalone backup regression fixtures. No product database is contacted."""
import gzip
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BACKUP = ROOT / "marreq-core/scripts/db_backup.sh"
PASSWORD = "s e+c+ret=end"
URI = "postgresql://fixture:s%20e%2Bc+ret%3Dend@/fixture%20db?host=%2Ftmp%2Fpg&sslmode=disable&connect_timeout=5"


class BackupTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.work = Path(directory.name)
        # Avoid a developer's optional .env when running fixture scripts.
        self.scripts = self.work / "checkout/marreq-core/scripts"
        self.scripts.mkdir(parents=True)
        for file in (BACKUP, BACKUP.with_name("db_backup_connection.py")):
            (self.scripts / file.name).symlink_to(file)
        (self.work / "checkout/docker").mkdir()
        self.env = {key: value for key, value in os.environ.items() if not key.startswith("PG")}
        self.env.update({
            "PATH": f"{self.work}:{os.environ['PATH']}",
            "DATABASE_URL": URI,
            "MARREQ_DB_BACKUP_MODE": "bare-metal",
            "FIXTURE_SECRET": PASSWORD,
        })

    def executable(self, name, body):
        file = self.work / name
        file.write_text("#!/usr/bin/env bash\nset -Eeuo pipefail\n" + body)
        file.chmod(0o700)

    def run_backup(self, **env):
        output = self.work / "dump.sql.gz"
        result = subprocess.run(
            ["bash", str(self.scripts / BACKUP.name), str(output)],
            env={**self.env, **env}, capture_output=True, text=True,
        )
        self.assertNotIn(PASSWORD, result.stdout + result.stderr)
        self.assertNotIn("s%20e%2Bc", result.stdout + result.stderr)
        return result, output

    def test_socket_and_percent_encoded_options_reach_native_client(self):
        self.executable("pg_dump", """
[[ "$*" == '--no-password --no-owner --no-privileges' ]]
[[ "$PGUSER" == fixture && "$PGPASSWORD" == "$FIXTURE_SECRET" ]]
[[ "$PGDATABASE" == 'fixture db' && "$PGHOST" == /tmp/pg ]]
[[ "$PGSSLMODE" == disable && "$PGCONNECT_TIMEOUT" == 5 && ! -v DATABASE_URL ]]
printf 'SELECT 1;\\n'
""")
        result, output = self.run_backup()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(gzip.decompress(output.read_bytes()), b"SELECT 1;\n")
        self.assertEqual(output.stat().st_mode & 0o777, 0o600)

    def test_docker_passes_connection_variables_by_name(self):
        self.executable("docker", """
case "$1:$2" in
  compose:version) exit 0 ;;
  compose:-f) [[ "${*: -3}" == "ps -q db" ]]; printf 'abc123\\n' ;;
  exec:--env)
    [[ "$*" == 'exec --env PGDATABASE --env PGUSER --env PGPASSWORD abc123 pg_dump --no-password' ]]
    [[ "$PGUSER" == fixture && "$PGDATABASE" == 'fixture db' && "$PGPASSWORD" == "$FIXTURE_SECRET" ]]
    [[ ! -v DATABASE_URL ]]
    printf 'SELECT 2;\\n' ;;
  *) exit 1 ;;
esac
""")
        sources = (
            URI,
            "postgresql://fixture@localhost/fixture%20db?password=s%20e%2Bc+ret%3Dend",
        )
        for source in sources:
            with self.subTest(credential_location="query" if "password=" in source else "authority"):
                result, output = self.run_backup(MARREQ_DB_BACKUP_MODE="docker", DATABASE_URL=source)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(gzip.decompress(output.read_bytes()), b"SELECT 2;\n")
                output.unlink()

    def test_failure_redacts_output_and_never_publishes(self):
        self.executable("pg_dump", 'printf "%s\\n" "$PGPASSWORD" >&2; exit 21\n')
        result, output = self.run_backup()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("pg_dump failed (exit 21)", result.stderr)
        self.assertFalse(output.exists())
        self.assertFalse(list(self.work.glob(".marreq-backup.*")))

    def test_malformed_connection_fails_before_dump(self):
        self.executable("pg_dump", "exit 3\n")
        result, output = self.run_backup(DATABASE_URL="postgresql://fixture:s%QQ@localhost/db")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("invalid PostgreSQL connection settings", result.stderr)
        self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
