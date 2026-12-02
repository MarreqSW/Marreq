#!/usr/bin/env python3
"""Offline tests for selective production deployment."""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
SCRIPTS = REPO / "scripts"
sys.path.insert(0, str(SCRIPTS))
import deploy_release as deploy  # noqa: E402

GIT = "a" * 40
DIGEST_SERVER = "sha256:" + "1" * 64
DIGEST_FRONTEND = "sha256:" + "2" * 64
DIGEST_MCP = "sha256:" + "3" * 64
DIGEST_OTHER = "sha256:" + "4" * 64


def write_json(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n")


def contract_bytes(component: str, version: str, sha: str) -> bytes:
    payload = {
        "format": "marreq.contract.v2",
        "component": "backend" if component == "server" else component,
        "version": version,
        "source_sha": sha,
        "contract": {},
    }
    if component == "server":
        payload["variant"] = "server"
    return json.dumps(payload).encode()


def evidence_tree(root: Path, tag: str = "v0.2.1") -> Path:
    evidence = root / "releases" / tag
    evidence.mkdir(parents=True)
    components = {
        "server": ("0.2.2", DIGEST_SERVER, "ghcr.io/marreqsw/marreq-server"),
        "frontend": ("0.2.3", DIGEST_FRONTEND, "ghcr.io/marreqsw/marreq-frontend"),
        "mcp": ("0.2.1", DIGEST_MCP, "ghcr.io/marreqsw/marreq-mcp-server"),
        "cloud": ("0.1.1", DIGEST_OTHER, "ghcr.io/marreqsw/marreq-cloud"),
    }
    contracts = {}
    for name, (version, digest, image) in components.items():
        if name == "cloud":
            continue
        data = contract_bytes(name, version, GIT)
        file_name = f"{name}-contract.json"
        (evidence / file_name).write_bytes(data)
        contracts[name] = {"file": file_name, "sha256": hashlib.sha256(data).hexdigest()}
    provenance_components = {}
    for name, service in deploy.COMPONENT_SERVICES.items():
        version, digest, image = components[name][0], components[name][1], components[name][2]
        provenance_components[name] = {
            "service": service,
            "version": version,
            "source_sha": GIT,
            "image": image,
            "digest": digest,
            "source_tag": f"marreq-{name}-v{version}",
            "contract": contracts[name],
        }
    write_json(
        evidence / "server-provenance.json",
        {
            "format": "marreq.deployment-provenance.v1",
            "variant": "server",
            "product_release": tag[1:],
            "components": provenance_components,
        },
    )
    write_json(
        evidence / "server-compatibility.json",
        {
            "format": "marreq.deployment-contract.v2",
            "variant": "server",
            "components": {
                "server": {"version": "0.2.2", "source_sha": GIT},
                "frontend": {"version": "0.2.3", "source_sha": GIT},
                "mcp": {"version": "0.2.1", "source_sha": GIT},
            },
        },
    )
    write_json(
        evidence / "release-manifest.json",
        {
            "schema_version": 1,
            "product": {"tag": tag, "version": tag[1:], "source_sha": GIT, "tag_object": "b" * 40},
            "recorded_at_unix": 1,
            "workflow": {"path": ".github/workflows/release-artifacts.yml", "repository": "MarreqSW/Marreq", "run_id": 1},
            "validation": {"bootstrap": False, "previous_source_sha": "c" * 40},
            "components": {
                name: {
                    "action": "build",
                    "version": version,
                    "source_sha": GIT,
                    "source_tag": f"marreq-{name}-v{version}",
                    "image": image,
                    "digest": digest,
                    "reference": f"{image}@{digest}",
                    "contract": contracts[name],
                }
                for name, (version, digest, image) in components.items()
                if name != "cloud"
            }
            | {
                "cloud": {
                    "action": "build",
                    "version": "0.1.1",
                    "source_sha": GIT,
                    "source_tag": "marreq-cloud-v0.1.1",
                    "image": "ghcr.io/marreqsw/marreq-cloud",
                    "digest": DIGEST_OTHER,
                    "reference": f"ghcr.io/marreqsw/marreq-cloud@{DIGEST_OTHER}",
                    "contract": {"file": "cloud-contract.json", "sha256": "d" * 64},
                }
            },
        },
    )
    return evidence


def make_repo(root: Path) -> Path:
    repo = root / "Marreq"
    (repo / "docker").mkdir(parents=True)
    (repo / "docker" / "docker-compose.light.github.yml").write_text("services: {}\n")
    (repo / "docker" / "docker-compose.persistence.yml").write_text("services: {}\n")
    (repo / "docker" / "docker-compose.release.yml").write_text("services: {}\n")
    evidence_tree(repo)
    return repo


class DeployReleaseTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.repo = make_repo(self.root)
        self.lock = self.root / "ops.lock"
        self.env = {
            "MARREQ_REPO_ROOT": str(self.repo),
            "MARREQ_OPERATIONS_LOCK": str(self.lock),
            "MARREQ_EXPECTED_PG_CLUSTER_ID": "7690530505020129316",
            "MARREQ_MIN_DISK_MB": "1",
            "MARREQ_PUBLIC_URL": "https://app.marreq.com",
            "MARREQ_COMPOSE_PROJECT": "docker",
        }

    def ctx(self, tag="v0.2.1", dry_run=False, rollback=False):
        args = deploy.parse_args(
            (["--dry-run"] if dry_run else [])
            + (["--rollback"] if rollback else [])
            + [tag]
        )
        with mock.patch.dict(os.environ, self.env, clear=False):
            return deploy.DeployContext(args)

    def test_invalid_tag(self):
        with self.assertRaises(deploy.DeployError):
            deploy.validate_tag("v01.2.3")
        with self.assertRaises(deploy.DeployError):
            deploy.validate_tag("marreq-server-v0.2.2")

    def test_valid_manifest(self):
        evidence = self.repo / "releases" / "v0.2.1"
        manifest = deploy.validate_manifest(evidence)
        self.assertEqual(manifest["product"]["tag"], "v0.2.1")

    def test_incomplete_manifest(self):
        evidence = self.repo / "releases" / "v0.2.1"
        manifest = json.loads((evidence / "release-manifest.json").read_text())
        del manifest["components"]["frontend"]
        write_json(evidence / "release-manifest.json", manifest)
        with self.assertRaises(deploy.DeployError):
            deploy.validate_manifest(evidence)

    def test_untrusted_image_repository(self):
        evidence = self.repo / "releases" / "v0.2.1"
        manifest = json.loads((evidence / "release-manifest.json").read_text())
        manifest["components"]["server"]["image"] = "ghcr.io/evil/marreq-server"
        manifest["components"]["server"]["reference"] = (
            "ghcr.io/evil/marreq-server@" + DIGEST_SERVER
        )
        write_json(evidence / "release-manifest.json", manifest)
        with self.assertRaisesRegex(deploy.DeployError, "untrusted image"):
            deploy.validate_manifest(evidence)

    def test_stale_deployment_rejected(self):
        ctx = self.ctx("v0.2.0")
        (ctx.current_dir).mkdir(parents=True)
        write_json(ctx.current_dir / "installed-state.json", {"product_tag": "v0.2.1"})
        with self.assertRaisesRegex(deploy.DeployError, "stale"):
            deploy.reject_stale_request(ctx)

    def test_product_service_order_and_digest_requests(self):
        ctx = self.ctx()
        manifest = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        with mock.patch.object(deploy, "run", return_value=subprocess.CompletedProcess(
            args=[], returncode=0, stdout='["frontend"]', stderr=""
        )) as launch:
            self.assertEqual(deploy.changed_services(ctx, manifest), ["frontend"])
        request = json.loads(launch.call_args.kwargs["input_text"])
        self.assertEqual(request["project"], "docker")
        self.assertEqual(request["compose_files"], list(map(str, ctx.compose_files)))
        self.assertEqual(
            request["services"],
            [
                {"name": "marreq-server", "image": f"ghcr.io/marreqsw/marreq-server@{DIGEST_SERVER}"},
                {"name": "mcp-server", "image": f"ghcr.io/marreqsw/marreq-mcp-server@{DIGEST_MCP}"},
                {"name": "frontend", "image": f"ghcr.io/marreqsw/marreq-frontend@{DIGEST_FRONTEND}"},
            ],
        )

    def test_noop_verifies_before_recording(self):
        ctx = self.ctx()
        manifest = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        with mock.patch.object(deploy, "changed_services", return_value=[]), mock.patch.object(
            deploy, "verify_runtime", side_effect=deploy.DeployError("runtime drift"),
        ), mock.patch.object(deploy, "compose_deployment", return_value="reconciled") as applied, mock.patch.object(
            deploy, "verify_persistence"
        ), mock.patch.object(deploy, "record_installed") as recorded, self.assertRaisesRegex(
            deploy.DeployError, "runtime drift",
        ):
            deploy.deploy_from_manifest(ctx, manifest)
        applied.assert_called_once_with(ctx, manifest, "apply", [], {"services": {}})
        recorded.assert_not_called()

    def test_only_backend_update_requires_schema_gate(self):
        manifest = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        for services in (["frontend"], ["mcp-server"], list(deploy.SERVICE_ORDER)):
            with self.subTest(services=services):
                ctx = self.ctx()
                with mock.patch.object(deploy, "changed_services", return_value=services), mock.patch.object(
                    deploy, "migration_pending", return_value=False,
                ) as migration, mock.patch.object(deploy, "retain_previous"), mock.patch.object(
                    deploy, "compose_deployment", return_value="updated",
                ) as applied, mock.patch.object(deploy, "verify_runtime"), mock.patch.object(
                    deploy, "verify_persistence",
                ), mock.patch.object(deploy, "record_installed"):
                    self.assertEqual(deploy.deploy_from_manifest(ctx, manifest), 0)
                self.assertEqual(migration.called, "marreq-server" in services)
                applied.assert_called_once_with(ctx, manifest, "apply", services, {"services": {}})

    @unittest.skipUnless(os.environ.get("MARREQ_TEST_DEVOPS"), "requires the explicit DevOps fixture")
    def test_real_toolbox_dry_run_and_shared_lock(self):
        ctx = self.ctx(dry_run=True)
        ctx.toolbox = Path(os.environ["MARREQ_TEST_DEVOPS"]) / "scripts"
        docker = self.root / "docker"
        docker.write_text('#!/usr/bin/env bash\n[[ "$1 $2" == "ps -a" ]]\n')
        docker.chmod(0o755)
        manifest = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        before = {path: path.read_bytes() for path in ctx.repo.rglob("*") if path.is_file()}
        with mock.patch.dict(os.environ, {"PATH": f"{self.root}:{os.environ['PATH']}"}), mock.patch.object(
            deploy, "migration_pending",
        ) as migration:
            self.assertEqual(deploy.deploy_from_manifest(ctx, manifest), 0)
        migration.assert_not_called()
        self.assertFalse(ctx.lock_path.exists())
        self.assertEqual(before, {path: path.read_bytes() for path in ctx.repo.rglob("*") if path.is_file()})

        deploy.acquire_lock(ctx)
        try:
            other = self.ctx()
            other.toolbox = ctx.toolbox
            with self.assertRaisesRegex(deploy.DeployError, "lock"):
                deploy.acquire_lock(other)
        finally:
            deploy.release_lock(ctx)
        deploy.acquire_lock(other)
        deploy.release_lock(other)

    def test_dry_run_downloads_uncached_evidence_into_private_scratch(self):
        ctx = self.ctx(tag="v0.2.2", dry_run=True)
        ctx.scratch = self.root / "scratch"
        with mock.patch.object(deploy.shutil, "which", return_value="gh"), mock.patch.object(
            deploy, "run",
        ) as call:
            with self.assertRaisesRegex(deploy.DeployError, "missing release asset"):
                deploy.fetch_release_evidence(ctx)
        self.assertFalse((ctx.releases / ctx.tag).exists())
        self.assertIn(str(ctx.scratch / ctx.tag), call.call_args.args[0])

    def test_missing_persistent_compose(self):
        (self.repo / "docker" / "docker-compose.persistence.yml").unlink()
        ctx = self.ctx()
        with self.assertRaisesRegex(deploy.DeployError, "missing production Compose"):
            deploy.ensure_compose_layout(ctx)

    def test_incorrect_postgres_cluster(self):
        ctx = self.ctx()
        with mock.patch.object(deploy, "postgres_container", side_effect=deploy.DeployError("cluster identity mismatch")), self.assertRaisesRegex(
            deploy.DeployError, "cluster identity mismatch"
        ):
            deploy.verify_persistence(ctx)

    def test_insufficient_disk_space(self):
        ctx = self.ctx()
        ctx.min_disk_mb = 10**12
        with self.assertRaisesRegex(deploy.DeployError, "insufficient disk"):
            deploy.verify_disk_space(ctx)

    def test_pending_migration_gate_blocks_mutation(self):
        ctx = self.ctx()
        manifest = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        with mock.patch.object(deploy, "changed_services", return_value=["marreq-server"]), mock.patch.object(
            deploy, "migration_pending", return_value=True,
        ), mock.patch.object(deploy, "compose_deployment") as applied, self.assertRaisesRegex(
            deploy.DeployError, "pending database migrations",
        ):
            deploy.deploy_from_manifest(ctx, manifest)
        applied.assert_not_called()

    def test_apply_failure_does_not_record_as_installed(self):
        ctx = self.ctx()
        manifest = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        override = {"services": {"frontend": {"environment": {"MARREQ_AUTO_SEED": "false"}}}}
        write_json(ctx.compose_files[-1], override)
        with mock.patch.object(deploy, "changed_services", return_value=["frontend"]), mock.patch.object(
            deploy, "compose_deployment", side_effect=deploy.DeployError("partial deployment failure"),
        ) as apply, mock.patch.object(deploy, "record_installed") as recorded, self.assertRaisesRegex(
            deploy.DeployError, "partial deployment failure",
        ):
            deploy.deploy_from_manifest(ctx, manifest)
        apply.assert_called_once_with(ctx, manifest, "apply", ["frontend"], override)
        recorded.assert_not_called()

    def test_retry_preserves_verified_previous_override(self):
        ctx = self.ctx()
        ctx.previous_dir.mkdir(parents=True)
        write_json(ctx.previous_dir / "installed-state.json", {"product_tag": "v0.2.0"})
        write_json(ctx.current_dir / "installed-state.json", {"product_tag": "v0.2.0"})
        retained = ctx.previous_dir / "docker-compose.release.yml"
        write_json(retained, {"services": {"frontend": {"image": "verified"}}})
        write_json(ctx.compose_files[-1], {"services": {"frontend": {"image": "candidate"}}})
        deploy.retain_previous(ctx)
        self.assertEqual(json.loads(retained.read_text())["services"]["frontend"]["image"], "verified")
        self.assertFalse((ctx.previous_dir / "rollback.json").exists())

    @unittest.skipUnless(os.environ.get("MARREQ_TEST_DEVOPS"), "requires the explicit DevOps fixture")
    def test_rollback_after_override_publication(self):
        ctx = self.ctx(tag="v0.2.2")
        ctx.toolbox = Path(os.environ["MARREQ_TEST_DEVOPS"]) / "scripts"
        old = deploy.validate_manifest(self.repo / "releases" / "v0.2.1")
        verified_override = {"services": {"frontend": {"init": True}}}
        write_json(ctx.compose_files[-1], verified_override)
        ctx.tag = "v0.2.1"
        deploy.record_installed(ctx, old, [])
        ctx.tag = "v0.2.2"
        deploy.retain_previous(ctx)
        snapshot = ctx.previous_dir / "rollback.json"
        previous = snapshot.read_bytes()
        write_json(ctx.compose_files[-1], {"services": {"frontend": {"image": "candidate"}}})
        deploy.retain_previous(ctx)
        self.assertEqual(snapshot.read_bytes(), previous)
        ctx.rollback = True
        with mock.patch.object(deploy, "verify_persistence"), mock.patch.object(
            deploy, "migration_pending", return_value=False
        ) as gate, mock.patch.object(deploy, "changed_services", return_value=[]), mock.patch.object(
            deploy, "compose_deployment", return_value="reconciled"
        ) as applied, mock.patch.object(deploy, "verify_runtime"):
            self.assertEqual(deploy.rollback(ctx), 0)
        gate.assert_called_once()
        applied.assert_called_once_with(ctx, old, "apply", [], verified_override)


    def test_safe_rollback_requires_previous(self):
        ctx = self.ctx(rollback=True)
        with self.assertRaisesRegex(deploy.DeployError, "no retained previous"):
            deploy.rollback(ctx)

    def test_safe_rollback_dry_run(self):
        ctx = self.ctx(tag="v0.2.1", dry_run=True, rollback=True)
        ctx.previous_dir.mkdir(parents=True)
        shutil.copy2(
            self.repo / "docker" / "docker-compose.release.yml",
            ctx.previous_dir / "docker-compose.release.yml",
        )
        write_json(
            ctx.previous_dir / "installed-state.json",
            {
                "product_tag": "v0.2.0",
                "source_sha": GIT,
                "components": {
                    "server": {
                        "service": "marreq-server",
                        "version": "0.2.1",
                        "source_sha": GIT,
                        "reference": f"ghcr.io/marreqsw/marreq-server@{DIGEST_SERVER}",
                    },
                    "frontend": {
                        "service": "frontend",
                        "version": "0.2.2",
                        "source_sha": GIT,
                        "reference": f"ghcr.io/marreqsw/marreq-frontend@{DIGEST_FRONTEND}",
                    },
                    "mcp": {
                        "service": "mcp-server",
                        "version": "0.2.0",
                        "source_sha": GIT,
                        "reference": f"ghcr.io/marreqsw/marreq-mcp-server@{DIGEST_MCP}",
                    },
                },
            },
        )
        with mock.patch.object(deploy, "migration_pending") as migration, mock.patch.object(
            deploy, "verify_persistence"
        ), mock.patch.object(deploy, "changed_services", return_value=["frontend"]):
            self.assertEqual(deploy.rollback(ctx), 0)
        migration.assert_not_called()

    def test_unsafe_rollback_apply_rejects_schema(self):
        ctx = self.ctx(tag="v0.2.1", dry_run=False, rollback=True)
        ctx.previous_dir.mkdir(parents=True)
        shutil.copy2(
            self.repo / "docker" / "docker-compose.release.yml",
            ctx.previous_dir / "docker-compose.release.yml",
        )
        write_json(
            ctx.previous_dir / "installed-state.json",
            {
                "product_tag": "v0.2.0",
                "source_sha": GIT,
                "components": {
                    "server": {
                        "service": "marreq-server",
                        "version": "0.2.1",
                        "source_sha": GIT,
                        "reference": f"ghcr.io/marreqsw/marreq-server@{DIGEST_SERVER}",
                    },
                    "frontend": {
                        "service": "frontend",
                        "version": "0.2.2",
                        "source_sha": GIT,
                        "reference": f"ghcr.io/marreqsw/marreq-frontend@{DIGEST_FRONTEND}",
                    },
                    "mcp": {
                        "service": "mcp-server",
                        "version": "0.2.0",
                        "source_sha": GIT,
                        "reference": f"ghcr.io/marreqsw/marreq-mcp-server@{DIGEST_MCP}",
                    },
                },
            },
        )
        with mock.patch.object(deploy, "verify_persistence"), mock.patch.object(
            deploy, "migration_pending", return_value=True
        ), self.assertRaisesRegex(
            deploy.DeployError, "refusing application rollback"
        ):
            deploy.rollback(ctx)

    def test_shell_wrapper_help(self):
        result = subprocess.run(
            [str(SCRIPTS / "deploy-release.sh"), "--help"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, 0)
        self.assertIn("dry-run", result.stdout)

    def test_forced_command_rejects_shell(self):
        env = {**os.environ, "SSH_ORIGINAL_COMMAND": "bash", "MARREQ_DEPLOY_SCRIPT": str(SCRIPTS / "deploy-release.sh")}
        result = subprocess.run(
            ["bash", str(SCRIPTS / "production-deploy-entry.sh")],
            capture_output=True,
            text=True,
            env=env,
            check=False,
        )
        self.assertEqual(result.returncode, 2)

    def test_forced_command_preserves_rollback_dry_run(self):
        target = self.root / "target"
        target.write_text('printf "%s\\n" "$@"\n')
        env = {**os.environ, "SSH_ORIGINAL_COMMAND": "rollback --dry-run v0.2.1",
               "MARREQ_DEPLOY_SCRIPT": str(target)}
        result = subprocess.run([str(SCRIPTS / "production-deploy-entry.sh")], env=env,
                                capture_output=True, text=True, check=True)
        self.assertEqual(result.stdout.splitlines(), ["--rollback", "--dry-run", "v0.2.1"])


if __name__ == "__main__":
    unittest.main()
