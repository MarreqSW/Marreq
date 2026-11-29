# Working in Marreq

Marreq owns its product workflows, test definitions, Cargo features, quality
gates, release policy, deployment authorization and configuration. Put
reusable operation mechanisms in DevOps when they have a stable interface.
Use native tools directly for straightforward build, lint and test commands.

Keep the DevOps submodule optional for compilation, ordinary product tests,
Docker, self-hosting and runtime. Marreq's advanced CI fixture and protected
deployment workflow explicitly obtain the committed gitlink. Do not introduce
separate workflow or binary pins to DevOps. See the
[pin guide](.github/workflows/README.md#maintaining-the-devops-pin) and
[deployment runbook](docs/developer/continuous-deployment.md).

Run product tests with disposable data. Verify integration with both empty and
initialized submodule states. Leave production authorization, maintenance and
migration or recovery decisions with operators.

Use root `npm test` for the aggregate. Keep legacy, SPA, and MCP suites in
their native configurations. Keep administrative provisioning separate from
the restricted deployment and backup entry points. Use a disposable fixture
to rehearse toolbox installation, upgrade, and recovery.
