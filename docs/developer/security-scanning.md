# Security scanning

GitHub CodeQL Default Setup scans Marreq on protected and default branch
pushes, eligible pull requests against those branches, and a weekly schedule.
The repository uses the default query suite and remote threat model. The hosted
analyses cover Rust, JavaScript/TypeScript, GitHub Actions, and Python. Rust and
JavaScript/TypeScript use extraction without a build. GitHub manages the action,
suite updates, schedule, and result publication for this setup.
[GitHub setup types](https://docs.github.com/en/code-security/concepts/code-scanning/setup-types)

Marreq CI also runs RustSec advisories through `cargo deny`, production npm
dependency audits, and the product's lint and test jobs. The PR workflow uses
`pull_request`, read-only permissions by default, pinned actions, and locked npm
installs for linting. Its in-repository coverage comment job has its own write
permission and skips fork and Dependabot pull requests.

## Query and path policy

Keep the built-in Rust hard-coded cryptographic value and JavaScript DOM XSS
queries enabled. Keep shared source and dedicated test targets in extraction,
along with existing languages and security queries. Test code may contain
security defects of its own.

GitHub supports repository properties that can merge a CodeQL configuration
file into Default Setup. The file's query filters select whole queries by
metadata. Path filters apply at extraction level. Neither can distinguish
findings in a Rust `#[cfg(test)]` module from production paths in the same file.
Adding a replacement query without excluding the built-in would leave the
original alerts in place. Maintain the built-in query and use individually
reviewed dispositions for the verified test fixtures.
[Repository properties](https://docs.github.com/en/code-security/concepts/code-scanning/repository-properties)
[Workflow configuration options](https://docs.github.com/en/code-security/reference/code-scanning/workflow-configuration-options)

A future custom query would require parity tests against the built-in query,
including flows through shared helpers, mixed production/test call sites,
conditional compilation, nested unit tests, and standalone integration
targets. It would also require a compatible pinned Rust query pack and checks
on bundle upgrades. Marreq has no replacement or test-suppression pack today.

## Triage and disposition

1. Confirm the rule, branch, commit, and original and current locations. Inspect
   all available source-to-sink paths and the source of each value. Determine
   whether production builds, routes, callers, or deployment steps can reach
   the code, including through shared helpers.
2. Check input ownership, authorization, validation, redirects, encoding, and
   project boundaries. For DOM findings, trace the persisted or API value to
   the exact browser sink. Text in a DOM node is still untrusted when passed
   back to an HTML parser.
3. For crypto findings, inspect both the literal's compilation boundary and
   the sink. A deterministic fixture can be classified as test-only if it is
   synthetic, uses mocks or disposable infrastructure, and cannot authenticate
   to a shared system or become a production default. A literal in a shared
   helper is production-relevant whenever a production caller can reach it.
4. Fix and test genuine issues. Let a new analysis close fixed alerts. For a
   verified test-only finding, use GitHub's `used in tests` reason with a comment
   naming the test, sink, and isolation boundary. Use `false positive` when you
   can show why the reported flow cannot violate the security property. A
   dismissal affects all branches, so confirm that each affected instance has
   the same rationale. Reopen if the code or deployment boundary changes.
   [GitHub alert resolution](https://docs.github.com/en/code-security/how-tos/manage-security-alerts/manage-code-scanning-alerts/resolve-alerts)

The SQL seed is an explicit disposable-database fixture. Released migrations,
the backend startup guard, and the operator procedure for rotating historical
credentials are covered in the [database migration runbook](database-migrations.md).

## Local verification and GitHub settings

Run `npm test` from the repository root to cover legacy JavaScript, the SPA,
and MCP. Run the authentication, OAuth/OIDC, and password suites against the
repository's mocks or a disposable local PostgreSQL instance. The migration
integration job also tests the startup gate and the demo seed opt-in.

When comparing CodeQL results, use clean source trees, the same bundle, the
default suites, and the same build modes. Store intermediate databases and
SARIF outside the repository. For example, run the following for each of
`javascript-typescript` and `rust` with a fresh local database path.

```sh
codeql database create "$codeql_database" --source-root "$checkout" \
  --language "$codeql_language" --build-mode none
codeql database analyze "$codeql_database" --format sarifv2.1.0 \
  --output "$codeql_results"
```

Repository administrators can verify Default Setup and the query suite under
**Settings → Advanced Security**. Check **Security and quality → Code scanning**
for successful default-branch and eligible pull-request results, languages,
extractor diagnostics, and any unexpected configurations. Default Setup
excludes pull requests from forks. If fork analysis becomes a requirement,
review migration to a single Advanced Setup configuration before changing the
repository setting. Confirm coverage and the desired merge protection in
GitHub after rollout.
[GitHub Default Setup configuration](https://docs.github.com/en/code-security/how-tos/find-and-fix-code-vulnerabilities/configure-code-scanning/configure-code-scanning)
