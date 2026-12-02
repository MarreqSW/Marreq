#!/usr/bin/env python3
"""Stable Marreq VPS entrypoint for verified release operations."""

import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tarfile
import tempfile

sys.dont_write_bytecode = True
from operations_package import install_package, MAX_ARCHIVE


REPO = "MarreqSW/Marreq"
WORKFLOW = ".github/workflows/release-artifacts.yml"
ASSET = "marreq-operations.tar.gz"
TAG = r"v(0|[1-9][0-9]{0,15})\.(0|[1-9][0-9]{0,15})\.(0|[1-9][0-9]{0,15})"
SHA = r"[a-f0-9]{40}"
DIGEST = r"[a-f0-9]{64}"
ROOTS = {"product", "toolbox"}
REQUIRED = {
    "product/deploy_release.py", "product/marreq-production-backup.sh",
    "product/check-deployment-provenance", "product/resolve-postgres.sh",
    "toolbox/compose-deploy.sh", "toolbox/operation-lock.sh", "toolbox/publish-file.sh",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def version(tag):
    match = re.fullmatch(TAG, tag)
    require(match, "invalid Marreq tag")
    return tuple(map(int, match.groups()))


def download(url, limit, destination=None):
    command = [
        "curl", "--fail", "--silent", "--show-error", "--location", "--proto", "=https",
        "--proto-redir", "=https", "--max-time", "25", "--max-filesize", str(limit), "--", url,
    ]
    content = subprocess.check_output(command, timeout=30)
    require(len(content) <= limit, "GitHub response exceeds the size limit")
    if destination:
        destination.write_bytes(content)
    return content


def api(endpoint):
    return json.loads(download(f"https://api.github.com/repos/{REPO}/{endpoint}", MAX_ARCHIVE))


def read_asset(release, name):
    assets = [asset for asset in release["assets"] if asset["name"] == name]
    require(len(assets) == 1 and assets[0]["state"] == "uploaded", f"missing release asset {name}")
    asset = assets[0]
    digest = asset["digest"]
    url = f"https://github.com/{REPO}/releases/download/{release['tag_name']}/{name}"
    require(asset["browser_download_url"] == url and re.fullmatch(f"sha256:{DIGEST}", digest),
            f"invalid provenance for release asset {name}")
    return url, digest.removeprefix("sha256:")


def verified_operations(tag):
    release = api(f"releases/tags/{tag}")
    require(release["tag_name"] == tag and release["draft"] is False
            and release["prerelease"] is False and release["immutable"] is True
            and release["author"]["login"] == "github-actions[bot]",
            "expected an immutable Marreq release from GitHub Actions")
    manifest_url, manifest_digest = read_asset(release, "release-manifest.json")
    data = download(manifest_url, MAX_ARCHIVE)
    require(hashlib.sha256(data).hexdigest() == manifest_digest, "release manifest digest mismatch")
    manifest = json.loads(data)
    product = manifest["product"]
    head, tag_object = product["source_sha"], product["tag_object"]
    require(manifest["schema_version"] == 1 and product["tag"] == tag
            and product["version"] == tag[1:] and re.fullmatch(SHA, head)
            and re.fullmatch(SHA, tag_object), "invalid product release identity")
    descriptor = manifest["operations"]
    url, digest = read_asset(release, ASSET)
    require(descriptor["file"] == ASSET and descriptor["api"] == 1
            and descriptor["sha256"] == digest and re.fullmatch(SHA, descriptor["devops_sha"]),
            "invalid or incompatible operations package")
    reference = api(f"git/ref/tags/{tag}")
    require(reference["object"]["type"] == "tag" and reference["object"]["sha"] == tag_object,
            "product annotation mismatch")
    annotation = api(f"git/tags/{tag_object}")
    require(annotation["tag"] == tag and annotation["object"]["type"] == "commit"
            and annotation["object"]["sha"] == head, "product release source mismatch")
    workflow = manifest["workflow"]
    run_id = workflow["run_id"]
    require(workflow["repository"] == REPO and workflow["path"] == WORKFLOW
            and type(run_id) is int and run_id > 0, "invalid publication workflow identity")
    run = api(f"actions/runs/{run_id}")
    require(run["path"].split("@", 1)[0] == WORKFLOW and run["event"] == "push"
            and run["head_sha"] == head and run["head_branch"] == tag
            and run["head_repository"]["full_name"] == REPO, "untrusted publication workflow run")
    jobs = api(f"actions/runs/{run_id}/jobs?filter=all&per_page=100")
    require(any(job["name"] == "publish" and job["conclusion"] == "success"
                and job["head_sha"] == head for job in jobs["jobs"]),
            "release workflow has no successful publication job")
    return url, digest, descriptor["devops_sha"]


def read_state(path):
    if not path.exists():
        return None
    require(stat.S_ISREG(path.lstat().st_mode), "invalid operations state file")
    return json.loads(path.read_text())


def activate(store, tag, digest, pin):
    current = store / "active.json"
    previous = read_state(current)
    entry = {"tag": tag, "sha256": digest, "devops_sha": pin}
    if previous == entry:
        return
    with tempfile.NamedTemporaryFile(mode="w", dir=store, prefix=".active-", delete=False) as stream:
        temporary = Path(stream.name)
        try:
            json.dump(entry, stream)
            stream.flush()
            os.fsync(stream.fileno())
            os.replace(temporary, current)
        finally:
            temporary.unlink(missing_ok=True)
    print(f"Active Marreq operations: {tag}, DevOps {pin}, package {digest}", flush=True)


def installed_package(store, digest):
    require(re.fullmatch(DIGEST, digest), "invalid installed operations digest")
    directory = store / digest
    archive = directory / "archive.tar.gz"
    require(not directory.is_symlink() and archive.is_file() and not archive.is_symlink(),
            "operations archive missing from installation")
    return install_package(store, digest, archive, ROOTS, REQUIRED)


def run_adapter(directory, action, tag=None, dry_run=False):
    env = {**os.environ, "MARREQ_VERIFIED_TOOLBOX": str(directory / "toolbox")}
    product = directory / "product"
    if action == "backup":
        command = ["bash", str(product / "marreq-production-backup.sh")]
    else:
        command = [sys.executable, str(product / "deploy_release.py"), tag]
        if action == "rollback":
            command.append("--rollback")
        if dry_run:
            command.append("--dry-run")
    subprocess.run(command, env=env, check=True)


@contextlib.contextmanager
def launcher_lock(store, dry_run):
    if dry_run:
        yield
        return
    descriptor = os.open(store / "launcher.lock", os.O_CREAT | os.O_NOFOLLOW | os.O_RDWR, 0o600)
    with os.fdopen(descriptor, "r+") as lock:
        require(stat.S_ISREG(os.fstat(lock.fileno()).st_mode), "invalid launcher lock")
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def dispatch(store, mode, args):
    if mode == "seed":
        require(len(args) == 4, "usage: seed TAG DEVOPS_SHA SHA256 ARCHIVE")
        tag, pin, digest, archive = args
        version(tag)
        require(re.fullmatch(SHA, pin), "invalid DevOps gitlink")
        with launcher_lock(store, False):
            require(not (store / "active.json").exists(), "operations are already initialized")
            install_package(store, digest, Path(archive), ROOTS, REQUIRED)
            activate(store, tag, digest, pin)
        return
    if mode == "backup":
        require(not args, "backup does not accept arguments")
        with launcher_lock(store, False):
            active = read_state(store / "active.json")
            run_adapter(installed_package(store, active["sha256"]), "backup")
        return
    require(mode == "ssh" and not args, "expected restricted SSH invocation")
    match = re.fullmatch(rf"(deploy|rollback)[ \t]+(?:(--dry-run)[ \t]+)?({TAG})",
                         os.environ.get("SSH_ORIGINAL_COMMAND", ""))
    require(match, "allowed commands: {deploy|rollback} [--dry-run] vX.Y.Z")
    action, dry_run, tag = match.group(1, 2, 3)
    with launcher_lock(store, dry_run):
        active = read_state(store / "active.json")
        if action == "rollback":
            run_adapter(installed_package(store, active["sha256"]), action, tag, dry_run)
            return
        state_root = Path(os.environ.get("MARREQ_REPO_ROOT", "/home/marreq/Marreq"))
        installed = read_state(state_root / "releases/current/installed-state.json")
        for state, field in ((active, "tag"), (installed, "product_tag")):
            require(state is None or version(tag) >= version(state[field]), "requested release is stale")
        with tempfile.TemporaryDirectory(prefix="marreq-operations-") as work:
            scratch = Path(work)
            url, digest, pin = verified_operations(tag)
            if (store / digest).exists():
                package = installed_package(store, digest)
            else:
                archive = scratch / ASSET
                download(url, MAX_ARCHIVE, archive)
                package = install_package(scratch if dry_run else store, digest, archive, ROOTS, REQUIRED)
            run_adapter(package, action, tag, dry_run)
            if not dry_run:
                activate(store, tag, digest, pin)


def main():
    os.umask(0o077)
    store = Path(os.environ.get("MARREQ_OPERATIONS_HOME", Path.home() / ".local/share/marreq/operations"))
    try:
        require(store.is_absolute() and not store.is_symlink() and store.is_dir()
                and store.stat().st_uid == os.getuid() and stat.S_IMODE(store.stat().st_mode) == 0o700,
                "initialize the private operations directory before using the launcher")
        require(len(sys.argv) > 1, "expected launcher mode")
        dispatch(store, sys.argv[1], sys.argv[2:])
    except subprocess.CalledProcessError as error:
        print(f"operations command failed (status {error.returncode})", file=sys.stderr)
        return error.returncode if error.returncode > 0 else 1
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, EOFError,
            subprocess.TimeoutExpired) as error:
        print(f"operations: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
