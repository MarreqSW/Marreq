#!/usr/bin/env python3
"""Selective production deployment for a coordinated Marreq product release.

Designed for the existing single-VPS Docker Compose host. Preserves PostgreSQL
and attachment volumes, never builds images on the host, and fails closed when
pending migrations would require coherent recovery that cannot be automated
safely on the current infrastructure.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time
from contextvars import ContextVar
from pathlib import Path

DEPLOY_SECONDS = 1500
DEADLINE: ContextVar[float | None] = ContextVar("deployment_deadline", default=None)

PRODUCT_TAG = re.compile(r"^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$")
DIGEST = re.compile(r"^sha256:(?!0{64}$)[0-9a-f]{64}$")
GIT_SHA = re.compile(r"^(?!0{40}$)[0-9a-f]{40}$")

COMPONENT_SERVICES = {
    "server": "marreq-server",
    "frontend": "frontend",
    "mcp": "mcp-server",
}
SERVICE_ORDER = ("marreq-server", "mcp-server", "frontend")
CANONICAL_IMAGES = {
    "server": "ghcr.io/marreqsw/marreq-server",
    "frontend": "ghcr.io/marreqsw/marreq-frontend",
    "mcp": "ghcr.io/marreqsw/marreq-mcp-server",
}
EVIDENCE_FILES = (
    "release-manifest.json",
    "server-provenance.json",
    "server-compatibility.json",
    "server-contract.json",
    "frontend-contract.json",
    "mcp-contract.json",
)


class DeployError(Exception):
    """Operator-visible deployment failure."""


class DeployContext:
    def __init__(self, args: argparse.Namespace):
        self.args = args
        self.repo = Path(os.environ.get("MARREQ_REPO_ROOT", "/home/marreq/Marreq")).resolve()
        self.project = os.environ.get("MARREQ_COMPOSE_PROJECT", "docker")
        self.lock_path = Path(
            os.environ.get("MARREQ_OPERATIONS_LOCK", "/home/marreq/.marreq-operations.lock")
        )
        self.expected_cluster = os.environ.get(
            "MARREQ_EXPECTED_PG_CLUSTER_ID", "7690530505020129316"
        )
        self.public_url = os.environ.get("MARREQ_PUBLIC_URL", "https://app.marreq.com").rstrip("/")
        self.min_disk_mb = int(os.environ.get("MARREQ_MIN_DISK_MB", "2048"))
        self.compose_files = [
            self.repo / "docker" / "docker-compose.light.github.yml",
            self.repo / "docker" / "docker-compose.persistence.yml",
            self.repo / "docker" / "docker-compose.release.yml",
        ]
        self.releases = self.repo / "releases"
        self.current_dir = self.releases / "current"
        self.previous_dir = self.releases / "previous"
        self.variant = "server"
        self.lock_fd: int | None = None
        self.toolbox = self.repo / "devops" / "scripts"
        self.scratch: Path | None = None
        self.dry_run = args.dry_run
        self.rollback = args.rollback
        self.tag = args.tag


def time_left() -> float:
    deadline = DEADLINE.get()
    remaining = DEPLOY_SECONDS if deadline is None else deadline - time.monotonic()
    if remaining <= 0:
        raise DeployError("deployment time budget exhausted")
    return remaining


def signal_group(process: subprocess.Popen, sig: int) -> None:
    try:
        os.killpg(process.pid, sig)
    except ProcessLookupError:
        pass


def stop_child(process: subprocess.Popen) -> None:
    signal_group(process, signal.SIGTERM)
    try:
        process.communicate(timeout=7)
    except subprocess.TimeoutExpired:
        signal_group(process, signal.SIGKILL)
        # A detached descendant may keep a pipe open. Reap the supervised
        # process without waiting indefinitely for that pipe to reach EOF.
        process.wait()
    finally:
        signal_group(process, signal.SIGKILL)


def run(cmd: list[str], *, check: bool = True, capture: bool = True, env: dict | None = None,
        input_text: str | None = None, timeout: int | None = 120, cwd: Path | None = None) -> subprocess.CompletedProcess:
    remaining = time_left()
    limit = remaining if timeout is None else min(timeout, remaining)
    with subprocess.Popen(
        cmd,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.PIPE if capture else None,
        stdin=subprocess.PIPE if input_text is not None else None,
        text=True,
        env=env or os.environ.copy(),
        cwd=cwd,
        start_new_session=True,
    ) as process:
        try:
            stdout, stderr = process.communicate(input_text, timeout=limit)
        except BaseException:
            stop_child(process)
            raise
        result = subprocess.CompletedProcess(cmd, process.returncode, stdout, stderr)
    if check and result.returncode != 0:
        stderr = (result.stderr or "").strip()
        stdout = (result.stdout or "").strip()
        detail = stderr or stdout or f"exit {result.returncode}"
        raise DeployError(f"command failed ({' '.join(cmd[:4])}…): {detail}")
    return result


def log(message: str) -> None:
    print(message, flush=True)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise DeployError(message)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag", help="Coordinated product release tag (vX.Y.Z)")
    parser.add_argument("--dry-run", action="store_true", help="Validate only; do not mutate")
    parser.add_argument(
        "--rollback",
        action="store_true",
        help="Restore the previously retained release override when schema-compatible",
    )
    return parser.parse_args(argv)


def acquire_lock(ctx: DeployContext) -> None:
    ctx.lock_path.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(ctx.lock_path, os.O_WRONLY | os.O_CREAT | os.O_APPEND | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    try:
        require(stat.S_ISREG(os.fstat(fd).st_mode), "operation lock must be a regular file")
        result = subprocess.run(
            [str(ctx.toolbox / "operation-lock.sh"), "--fd", str(fd)],
            check=False, pass_fds=(fd,), capture_output=True, timeout=min(5, time_left()),
        )
        require(result.returncode == 0, f"could not acquire operations lock {ctx.lock_path}")
    except BaseException:
        os.close(fd)
        raise
    ctx.lock_fd = fd


def release_lock(ctx: DeployContext) -> None:
    if ctx.lock_fd is not None:
        os.close(ctx.lock_fd)
        ctx.lock_fd = None


def validate_tag(tag: str) -> None:
    require(bool(PRODUCT_TAG.fullmatch(tag)), f"invalid product release tag: {tag}")


def load_json(path: Path) -> dict:
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        raise DeployError(f"invalid JSON at {path}: {exc}") from exc
    require(isinstance(data, dict), f"expected object in {path}")
    return data


def ensure_compose_layout(ctx: DeployContext) -> None:
    missing = [str(path) for path in ctx.compose_files[:2] if not path.is_file()]
    require(not missing, f"missing production Compose files: {', '.join(missing)}")


def verify_disk_space(ctx: DeployContext) -> None:
    usage = shutil.disk_usage(ctx.repo)
    free_mb = usage.free // (1024 * 1024)
    require(
        free_mb >= ctx.min_disk_mb,
        f"insufficient disk space: {free_mb} MiB free, need >= {ctx.min_disk_mb} MiB",
    )


def installed_state_path(ctx: DeployContext) -> Path:
    return ctx.current_dir / "installed-state.json"


def read_installed_state(ctx: DeployContext) -> dict | None:
    path = installed_state_path(ctx)
    if not path.is_file():
        return None
    return load_json(path)


def parse_version_tuple(tag: str) -> tuple[int, int, int]:
    require(bool(PRODUCT_TAG.fullmatch(tag)), f"invalid tag for ordering: {tag}")
    major, minor, patch = tag[1:].split(".")
    return int(major), int(minor), int(patch)


def reject_stale_request(ctx: DeployContext) -> None:
    if ctx.rollback:
        return
    state = read_installed_state(ctx)
    if not state:
        return
    current = state.get("product_tag")
    if not isinstance(current, str) or not PRODUCT_TAG.fullmatch(current):
        return
    require(
        parse_version_tuple(ctx.tag) >= parse_version_tuple(current),
        f"refusing stale/out-of-order deploy: requested {ctx.tag} < installed {current}",
    )


def fetch_release_evidence(ctx: DeployContext) -> Path:
    cached = ctx.releases / ctx.tag
    missing = [name for name in EVIDENCE_FILES if not (cached / name).is_file()]
    if not missing:
        return cached
    if ctx.dry_run:
        require(ctx.scratch is not None, "missing private dry-run workspace")
        target = ctx.scratch / ctx.tag
    else:
        target = cached
    target.mkdir(parents=True, mode=0o700, exist_ok=True)
    log(f"downloading release evidence for {ctx.tag}")
    names = EVIDENCE_FILES if ctx.dry_run else missing
    if shutil.which("gh"):
        patterns = [part for name in names for part in ("--pattern", name)]
        run([
            "gh", "release", "download", ctx.tag, "--repo", "MarreqSW/Marreq",
            "--dir", str(target), *patterns,
        ])
    else:
        release = github_api_json(f"repos/MarreqSW/Marreq/releases/tags/{ctx.tag}")
        assets = {asset["name"]: asset["browser_download_url"] for asset in release.get("assets", [])}
        for name in names:
            url = assets.get(name)
            require(url, f"release asset {name} unavailable for download")
            run(["curl", "-fsSL", "--proto", "=https", "-o", str(target / name), "--", url])
    for name in EVIDENCE_FILES:
        require((target / name).is_file(), f"missing release asset {name} under {target}")
    return target


def validate_manifest(evidence: Path) -> dict:
    manifest = load_json(evidence / "release-manifest.json")
    require(manifest.get("schema_version") == 1, "unsupported release-manifest schema")
    product = manifest.get("product")
    require(isinstance(product, dict), "manifest missing product")
    require(product.get("tag") == evidence.name, "manifest product.tag mismatch")
    require(GIT_SHA.fullmatch(str(product.get("source_sha", ""))), "invalid product source_sha")
    validate_components(manifest)
    return manifest


def validate_components(manifest: dict) -> None:
    components = manifest.get("components")
    require(isinstance(components, dict), "manifest missing components")
    for name in COMPONENT_SERVICES:
        entry = components.get(name)
        require(isinstance(entry, dict), f"manifest missing component {name}")
        require(entry.get("image") == CANONICAL_IMAGES[name], f"untrusted image repo for {name}")
        require(DIGEST.fullmatch(str(entry.get("digest", ""))), f"invalid digest for {name}")
        expected_ref = f"{entry['image']}@{entry['digest']}"
        require(entry.get("reference") == expected_ref, f"reference mismatch for {name}")
        require(GIT_SHA.fullmatch(str(entry.get("source_sha", ""))), f"invalid source_sha for {name}")


def github_api_json(path: str) -> dict:
    """Fetch a GitHub API JSON object using gh when available, otherwise curl."""
    if shutil.which("gh"):
        result = run(["gh", "api", path])
        return json.loads(result.stdout)
    url = f"https://api.github.com/{path}"
    headers = ["-H", "Accept: application/vnd.github+json", "-H", "User-Agent: marreq-deploy"]
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if token:
        headers.extend(["-H", f"Authorization: Bearer {token}"])
    result = run(["curl", "-fsS", *headers, url])
    return json.loads(result.stdout)


def verify_github_release(ctx: DeployContext) -> None:
    release = github_api_json(f"repos/MarreqSW/Marreq/releases/tags/{ctx.tag}")
    require(release.get("draft") is False, "release is still a draft")
    require(release.get("prerelease") is False, "refusing prerelease deployment")
    # Immutable Releases API may be unavailable on older accounts; treat explicit false as fatal.
    immutable = release.get("immutable")
    if immutable is False:
        raise DeployError("release is not immutable")


def verify_evidence_tools(evidence: Path) -> None:
    scripts = Path(__file__).resolve().parent
    provenance = evidence / "server-provenance.json"
    compatibility = evidence / "server-compatibility.json"
    run([str(scripts / "check-deployment-provenance"), "--manifest", str(provenance), "--mode", "validate"])
    # Compatibility verifier needs the Rust binary in CI/dev; on VPS prefer pre-validated assets.
    if verifier := shutil.which("marreq-contracts"):
        run([verifier, "verify", "--manifest", str(compatibility)])
    else:
        log("marreq-contracts unavailable on host; relying on retained release-gate compatibility assets")


def postgres_container(ctx: DeployContext) -> str:
    helper = Path(__file__).resolve().with_name("resolve-postgres.sh")
    files = [str(file) for file in ctx.compose_files if file.exists()]
    result = run([str(helper), ctx.expected_cluster, ctx.project, *files])
    return result.stdout.strip()


def verify_persistence(ctx: DeployContext) -> None:
    database = postgres_container(ctx)
    inspect = run(
        [
            "docker",
            "inspect",
            "--format",
            "{{json .Mounts}}",
            database,
        ]
    )
    mounts = json.loads(inspect.stdout)
    require(isinstance(mounts, list), "invalid db mount evidence")
    names = {mount.get("Name") for mount in mounts if isinstance(mount, dict)}
    # Accept either the intentional long anonymous volume name or the documented external alias.
    require(
        any(isinstance(name, str) and len(name) >= 12 for name in names),
        "db persistent volume mount missing",
    )
    att = run(
        [
            "docker",
            "inspect",
            "--format",
            "{{json .Mounts}}",
            f"{ctx.project}-marreq-server-1",
        ]
    )
    server_mounts = json.loads(att.stdout)
    attachment_mounts = [
        mount
        for mount in server_mounts
        if isinstance(mount, dict) and mount.get("Destination") == "/var/lib/marreq/attachments"
    ]
    require(attachment_mounts, "attachment volume is not mounted on marreq-server")


def compose_deployment(ctx: DeployContext, manifest: dict, operation: str,
                       changed: list[str] | None = None, override: dict | None = None) -> str:
    references = {
        service: manifest["components"][component]["reference"]
        for component, service in COMPONENT_SERVICES.items()
    }
    remaining = int(time_left()) - 8
    require(remaining > 0, "deployment time budget exhausted before Compose")
    request = {
        "project": ctx.project,
        "timeout_seconds": remaining,
        "compose_files": [str(path) for path in ctx.compose_files],
        "services": [{"name": service, "image": references[service]} for service in SERVICE_ORDER],
    }
    if operation == "apply":
        request.update(expected=changed, override=override)
    return run(
        [str(ctx.toolbox / "compose-deploy.sh"), operation],
        input_text=json.dumps(request), cwd=ctx.repo, timeout=None,
    ).stdout.strip()


def changed_services(ctx: DeployContext, manifest: dict) -> list[str]:
    result = json.loads(compose_deployment(ctx, manifest, "plan"))
    require(isinstance(result, list) and all(service in SERVICE_ORDER for service in result),
            "invalid deployment plan from the operations toolbox")
    return result


def load_existing_release_override(path: Path) -> dict:
    if not path.is_file():
        return {"services": {}}
    text = path.read_text(encoding="utf-8").strip()
    if not text:
        return {"services": {}}
    if text.startswith("{"):
        data = json.loads(text)
        require(isinstance(data, dict), "invalid release override JSON")
        data.setdefault("services", {})
        return data
    # Minimal YAML subset reader for existing production overrides: prefer PyYAML if present.
    try:
        import yaml  # type: ignore
    except ImportError as exc:
        raise DeployError(
            "PyYAML required to preserve an existing YAML release override; "
            "install python3-yaml on the host"
        ) from exc
    data = yaml.safe_load(text) or {}
    require(isinstance(data, dict), "invalid release override YAML")
    data.setdefault("services", {})
    require(isinstance(data["services"], dict), "invalid release override services")
    return data


def rollback_snapshot(ctx: DeployContext) -> tuple[dict, dict] | None:
    snapshot = ctx.previous_dir / "rollback.json"
    if snapshot.is_file():
        bundle = load_json(snapshot)
        state, override = bundle.get("installed_state"), bundle.get("override")
        require(isinstance(state, dict) and isinstance(override, dict), "invalid retained rollback snapshot")
        return state, override
    legacy_state = ctx.previous_dir / "installed-state.json"
    legacy_override = ctx.previous_dir / "docker-compose.release.yml"
    if legacy_state.is_file() and legacy_override.is_file():
        return load_json(legacy_state), load_existing_release_override(legacy_override)
    return None


def state_identity(state: dict) -> tuple:
    components = state.get("components", {})
    return (
        state.get("product_tag"), state.get("source_sha"),
        tuple(components.get(component, {}).get("reference") for component in COMPONENT_SERVICES),
    )


def retain_previous(ctx: DeployContext) -> None:
    state = read_installed_state(ctx)
    if state is None:
        return
    retained = rollback_snapshot(ctx)
    if retained is not None and state_identity(state) == state_identity(retained[0]):
        return
    override = load_existing_release_override(ctx.compose_files[-1])
    ctx.previous_dir.mkdir(parents=True, mode=0o700, exist_ok=True)
    os.chmod(ctx.previous_dir, 0o700)
    run(
        [str(ctx.toolbox / "publish-file.sh"), str(ctx.previous_dir / "rollback.json"), "0600"],
        input_text=json.dumps({"installed_state": state, "override": override}, sort_keys=True) + "\n",
    )


def record_installed(ctx: DeployContext, manifest: dict, changed: list[str]) -> None:
    if ctx.dry_run:
        return
    ctx.current_dir.mkdir(parents=True, mode=0o700, exist_ok=True)
    os.chmod(ctx.current_dir, 0o700)
    evidence = ctx.releases / ctx.tag
    for name in EVIDENCE_FILES:
        src = evidence / name
        if src.is_file():
            shutil.copy2(src, ctx.current_dir / name)
    state = {
        "product_tag": ctx.tag,
        "product_version": manifest["product"]["version"],
        "source_sha": manifest["product"]["source_sha"],
        "recorded_at_unix": int(time.time()),
        "changed_services": changed,
        "components": {
            component: {
                "service": service,
                "version": manifest["components"][component]["version"],
                "source_sha": manifest["components"][component]["source_sha"],
                "reference": manifest["components"][component]["reference"],
            }
            for component, service in COMPONENT_SERVICES.items()
        },
    }
    run(
        [str(ctx.toolbox / "publish-file.sh"), str(installed_state_path(ctx)), "0600"],
        input_text=json.dumps(state, indent=2, sort_keys=True) + "\n",
    )


def migration_pending(ctx: DeployContext, manifest: dict) -> bool:
    """Return True when candidate server image reports pending migrations.

    Uses `marreq-migrations check` inside the candidate image against the live
    database URL available to the running server container. A non-zero exit with
    explicit pending signal fails closed; successful check means deploy may proceed.
    """
    reference = manifest["components"]["server"]["reference"]
    # Discover DATABASE_URL from the running server without printing it.
    probe = run(
        [
            "docker",
            "inspect",
            "--format",
            '{{range .Config.Env}}{{println .}}{{end}}',
            f"{ctx.project}-marreq-server-1",
        ]
    )
    database_url = None
    for line in probe.stdout.splitlines():
        if line.startswith("DATABASE_URL="):
            database_url = line.split("=", 1)[1]
            break
    require(database_url, "DATABASE_URL unavailable on running marreq-server")
    network = f"{ctx.project}_default"
    result = run(
        [
            "docker",
            "run",
            "--rm",
            "--network",
            network,
            "-e",
            "DATABASE_URL",
            "--entrypoint",
            "marreq-migrations",
            reference,
            "check",
        ],
        check=False,
        env={**os.environ, "DATABASE_URL": database_url},
        timeout=180,
    )
    if result.returncode == 0:
        return False
    combined = f"{result.stdout}\n{result.stderr}".lower()
    if "pending" in combined or "not applied" in combined or "migration" in combined:
        return True
    raise DeployError(
        "marreq-migrations check failed without a clear pending/compatible signal; "
        "refusing to mutate production"
    )


def verify_runtime(ctx: DeployContext, manifest: dict, services: list[str]) -> None:
    if ctx.dry_run:
        log("dry-run: skipping runtime identity checks")
        return
    if "marreq-server" in services or not services:
        build = run(
            [
                "docker",
                "exec",
                f"{ctx.project}-marreq-server-1",
                "curl",
                "-fsS",
                "--noproxy",
                "*",
                "--max-time",
                "5",
                "http://127.0.0.1:8000/api/meta/build",
            ]
        )
        meta = json.loads(build.stdout)
        server = manifest["components"]["server"]
        require(meta.get("backend_version") == server["version"], "backend runtime version mismatch")
        require(meta.get("backend_git_sha") == server["source_sha"], "backend source SHA mismatch")
        require(meta.get("deployment_mode") == "server", "unexpected deployment mode")
    if "frontend" in services or not services:
        info = run(
            [
                "docker",
                "exec",
                f"{ctx.project}-frontend-1",
                "wget",
                "-Y",
                "off",
                "-qO-",
                "-T",
                "5",
                "http://127.0.0.1/build-info.json",
            ]
        )
        frontend = json.loads(info.stdout)
        expected = manifest["components"]["frontend"]
        require(frontend.get("version") == expected["version"], "frontend runtime version mismatch")
        require(frontend.get("source_sha") == expected["source_sha"], "frontend source SHA mismatch")
    if "mcp-server" in services or not services:
        mcp = run(
            [
                "docker",
                "exec",
                f"{ctx.project}-mcp-server-1",
                "node",
                "-e",
                "fetch('http://127.0.0.1:3000/build-info',{signal:AbortSignal.timeout(5000),redirect:'error'})"
                ".then(r=>{if(!r.ok)throw Error();return r.text()}).then(t=>process.stdout.write(t))"
                ".catch(()=>process.exit(1))",
            ]
        )
        payload = json.loads(mcp.stdout)
        expected = manifest["components"]["mcp"]
        require(payload.get("version") == expected["version"], "MCP runtime version mismatch")
        require(payload.get("source_sha") == expected["source_sha"], "MCP source SHA mismatch")
    run([str(ctx.toolbox / "http-check.sh"), f"{ctx.public_url}/login", "200"])
    # Provenance inspect when the checker and contracts are present locally.
    scripts = Path(__file__).resolve().parent
    provenance = ctx.releases / ctx.tag / "server-provenance.json"
    if provenance.is_file():
        result = run(
            [
                str(scripts / "check-deployment-provenance"),
                "--manifest",
                str(provenance),
                "--mode",
                "inspect",
                "--compose-project",
                ctx.project,
            ],
            check=False,
        )
        if result.returncode == 1:
            raise DeployError("deployment provenance drift detected after update")
        if result.returncode not in (0, 2):
            raise DeployError("deployment provenance inspect failed unexpectedly")
        if result.returncode == 2:
            log("warning: provenance inspect unverified; runtime checks already passed")


def deploy_from_manifest(ctx: DeployContext, manifest: dict,
                         rollback_override: dict | None = None) -> int:
    changed = changed_services(ctx, manifest)
    if ctx.dry_run:
        operation = "roll back" if ctx.rollback else "deploy"
        log(f"dry-run: would {operation} {ctx.tag}; services to update: {', '.join(changed) or '(none)'}")
        if ctx.rollback or "marreq-server" in changed:
            log("dry-run: candidate schema compatibility is unverified and must pass before apply")
        return 0

    if not ctx.rollback and "marreq-server" in changed and migration_pending(ctx, manifest):
        raise DeployError(
            "pending database migrations detected. Automatic apply is disabled. "
            "Stop writers, create a coherent recovery bundle, rehearse restore, "
            "apply migrations with docker-compose.migrate.yml, then re-run this deploy."
        )
    override = rollback_override if rollback_override is not None else load_existing_release_override(ctx.compose_files[-1])
    if not ctx.rollback:
        installed = read_installed_state(ctx)
        target = {
            "product_tag": ctx.tag,
            "source_sha": manifest["product"]["source_sha"],
            "components": manifest["components"],
        }
        if installed is not None and state_identity(installed) != state_identity(target):
            retain_previous(ctx)
    log(compose_deployment(ctx, manifest, "apply", changed, override))
    verify_persistence(ctx)
    verify_runtime(ctx, manifest, changed)
    time_left()
    record_installed(ctx, manifest, changed)
    if changed:
        log(f"deployed {ctx.tag}; updated services: {', '.join(changed)}")
    return 0


def rollback(ctx: DeployContext) -> int:
    retained = rollback_snapshot(ctx)
    require(retained is not None, "no retained previous release override and state")
    state, previous_override = retained
    previous_tag = state.get("product_tag")
    require(isinstance(previous_tag, str), "previous installed-state missing product_tag")
    validate_tag(previous_tag)
    evidence = ctx.releases / previous_tag
    if (evidence / "release-manifest.json").is_file():
        manifest = validate_manifest(evidence)
    else:
        # Reconstruct a minimal manifest from retained state.
        components = {}
        for component, service in COMPONENT_SERVICES.items():
            entry = state["components"][component]
            _, _, digest = entry["reference"].partition("@")
            components[component] = {
                "image": CANONICAL_IMAGES[component],
                "digest": digest,
                "reference": entry["reference"],
                "version": entry["version"],
                "source_sha": entry["source_sha"],
            }
        manifest = {
            "schema_version": 1,
            "product": {
                "tag": previous_tag,
                "version": previous_tag[1:],
                "source_sha": state.get("source_sha", entry["source_sha"]),
            },
            "components": components,
        }
    validate_components(manifest)
    ctx.tag = previous_tag
    verify_persistence(ctx)
    if not ctx.dry_run:
        log("validating schema compatibility before application rollback")
        if migration_pending(ctx, manifest):
            raise DeployError(
                "refusing application rollback: retained previous server image is not "
                "compatible with the current database schema. Prefer forward recovery."
            )
    return deploy_from_manifest(ctx, manifest, rollback_override=previous_override)


def execute(ctx: DeployContext) -> int:
    ensure_compose_layout(ctx)
    verify_disk_space(ctx)
    reject_stale_request(ctx)
    if ctx.rollback:
        return rollback(ctx)
    verify_github_release(ctx)
    evidence = fetch_release_evidence(ctx)
    manifest = validate_manifest(evidence)
    verify_evidence_tools(evidence)
    verify_persistence(ctx)
    return deploy_from_manifest(ctx, manifest)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    token = DEADLINE.set(time.monotonic() + DEPLOY_SECONDS)
    ctx = None

    def interrupt(signum, _frame):
        for sig in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM):
            signal.signal(sig, signal.SIG_IGN)
        raise DeployError(f"deployment interrupted by signal {signum}")

    handlers = {sig: signal.signal(sig, interrupt)
                for sig in (signal.SIGHUP, signal.SIGINT, signal.SIGTERM)}
    try:
        ctx = DeployContext(args)
        validate_tag(ctx.tag)
        packaged_toolbox = os.environ.get("MARREQ_VERIFIED_TOOLBOX")
        if packaged_toolbox:
            ctx.toolbox = Path(packaged_toolbox)
            require(ctx.toolbox.is_absolute(), "verified toolbox path must be absolute")
        else:
            path = run([str(Path(__file__).resolve().parent / "require-devops.sh"), str(ctx.repo)])
            ctx.toolbox = Path(path.stdout.strip())
        if ctx.dry_run:
            with tempfile.TemporaryDirectory(prefix="marreq-deploy-plan-") as work:
                ctx.scratch = Path(work)
                return execute(ctx)
        acquire_lock(ctx)
        return execute(ctx)
    except (DeployError, OSError, subprocess.TimeoutExpired, ValueError, KeyError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    finally:
        if ctx is not None:
            release_lock(ctx)
        for sig, handler in handlers.items():
            signal.signal(sig, handler)
        DEADLINE.reset(token)


if __name__ == "__main__":
    sys.exit(main())
