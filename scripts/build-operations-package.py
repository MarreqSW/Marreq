#!/usr/bin/env python3
"""Archive the reviewed Marreq operations scripts and its exact DevOps gitlink."""

import gzip
import io
from pathlib import Path
import subprocess
import sys
import tarfile

PRODUCT_FILES = (
    "check-deployment-provenance", "deploy_release.py", "install-production-backup.sh",
    "marreq-production-backup.sh", "resolve-postgres.sh",
)
TOOLBOX_FILES = (
    "backup-retention.sh", "compose-deploy.sh", "http-check.sh",
    "operation-lock.sh", "publish-backup.sh", "publish-file.sh",
)


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), "--no-replace-objects", *args])


def build(output):
    root = Path(__file__).resolve().parent.parent
    head = git(root, "rev-parse", "HEAD").decode().strip()
    pin = git(root, "rev-parse", f"{head}:devops").decode().strip()
    toolbox = root / "devops"
    if git(toolbox, "rev-parse", "HEAD").decode().strip() != pin:
        raise ValueError("checked-out DevOps does not match the reviewed gitlink")
    with output.open("wb") as stream, gzip.GzipFile(
        filename="", fileobj=stream, mode="wb", mtime=0
    ) as compressed, tarfile.open(fileobj=compressed, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for directory, repo, revision, names in (
            ("product", root, head, PRODUCT_FILES),
            ("toolbox", toolbox, pin, TOOLBOX_FILES),
        ):
            for name in sorted(names):
                path = f"scripts/{name}"
                record = git(repo, "ls-tree", revision, "--", path)
                if not record.startswith((b"100644 blob ", b"100755 blob ")):
                    raise ValueError(f"{path} is not a regular Git blob")
                content = git(repo, "show", f"{revision}:{path}")
                entry = tarfile.TarInfo(f"{directory}/{name}")
                entry.size = len(content)
                entry.mode = int(record[:6], 8) & 0o777
                archive.addfile(entry, io.BytesIO(content))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: build-operations-package.py OUTPUT.tar.gz")
    build(Path(sys.argv[1]))
