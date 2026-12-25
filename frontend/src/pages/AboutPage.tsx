import { useRef, useState } from 'react';
import BrandLogo from '@/components/BrandLogo';
import AppTopBar from '@/components/start/AppTopBar';
import { useBuildInfo } from '@/hooks/useBuildInfo';
import {
  UNAVAILABLE,
  buildDiagnostics,
  deploymentLabel,
  formatBuildDate,
  knownSha,
} from '@/utils/diagnostics';
import { getFrontendBuildConstants, isBuildCompatible, shortSha } from '@/utils/semverRange';

const EXTERNAL_LINK = {
  target: '_blank',
  rel: 'noopener noreferrer',
  className: 'inline-flex items-center gap-2 text-sm font-semibold text-stitch-accent hover:underline',
} as const;

const CARD = 'rounded-xl border border-stitch-border bg-stitch-surface p-5 shadow-stitch';
const CARD_TITLE = 'text-sm font-bold text-stitch-accent uppercase tracking-wide mb-3';

function LinkIcon({ name }: { name: string }) {
  return (
    <span className="material-symbols-outlined text-lg" aria-hidden>
      {name}
    </span>
  );
}

type Field = { label: string; value: string | null | undefined; title?: string; mono?: boolean };

function Fields({ title, fields, loading = false }: { title: string; fields: Field[]; loading?: boolean }) {
  return (
    <section className={CARD} aria-label={title}>
      <h2 className={CARD_TITLE}>{title}</h2>
      <dl className="space-y-1.5 text-sm">
        {fields.map((field) => (
          <div key={field.label} className="flex gap-2">
            <dt className="w-28 shrink-0 font-semibold text-stitch-fg">{field.label}</dt>
            <dd
              className={`min-w-0 break-words text-stitch-muted ${field.mono && field.value ? 'font-mono' : ''}`}
              title={field.title}
            >
              {loading ? '…' : field.value || UNAVAILABLE}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** Application-level version and support information, independent of any project (issue #461). */
export default function AboutPage() {
  const ui = getFrontendBuildConstants();
  const { build, error } = useBuildInfo();
  const loading = build == null && !error;
  const diagnosticsRef = useRef<HTMLPreElement | null>(null);
  const [copyMessage, setCopyMessage] = useState('');
  const diagnostics = buildDiagnostics(ui, build);

  const copyDiagnostics = async () => {
    try {
      await navigator.clipboard.writeText(diagnostics);
      setCopyMessage('Copied.');
    } catch {
      // Browsers only offer the clipboard on HTTPS or localhost, and self-hosted sites may use HTTP.
      if (diagnosticsRef.current) {
        window.getSelection()?.selectAllChildren(diagnosticsRef.current);
        diagnosticsRef.current.focus();
      }
      setCopyMessage('Your browser blocked copying. The text is selected: copy it with Ctrl+C or ⌘C.');
    }
  };

  return (
    <div className="min-h-screen flex flex-col bg-stitch-canvas text-stitch-fg text-stitch font-sans antialiased">
      <AppTopBar />
      <main className="flex-1 px-4 sm:px-6 py-10">
        <div className="mx-auto max-w-3xl space-y-4">
          <div className="mb-6 flex items-center gap-4">
            <BrandLogo className="h-12 w-18" />
            <div>
              <h1 className="text-2xl font-bold font-headline">About Marreq</h1>
              <p className="text-sm text-stitch-muted">Version and support information for this installation.</p>
            </div>
          </div>

          {error ? (
            <p
              role="status"
              className="rounded-lg border border-amber-500/40 bg-amber-500/15 px-4 py-3 text-sm text-amber-950 dark:text-amber-100"
            >
              The API could not be reached, so its version information is unavailable.
            </p>
          ) : null}

          <div className="grid gap-4 sm:grid-cols-2">
            <Fields
              title="Web UI"
              fields={[
                { label: 'Version', value: ui.version },
                { label: 'Commit', value: shortSha(ui.gitSha), title: knownSha(ui.gitSha) ?? undefined, mono: true },
                { label: 'Build date', value: formatBuildDate(ui.buildDate) },
              ]}
            />
            <Fields
              title="API"
              loading={loading}
              fields={[
                { label: 'Version', value: build?.backend_version },
                {
                  label: 'Commit',
                  value: shortSha(build?.backend_git_sha),
                  title: knownSha(build?.backend_git_sha) ?? undefined,
                  mono: true,
                },
                { label: 'Build date', value: formatBuildDate(build?.build_date) },
              ]}
            />
          </div>

          <Fields
            title="Installation"
            loading={loading}
            fields={[
              { label: 'Deployment', value: deploymentLabel(build?.deployment_mode) },
              { label: 'Compatible', value: build ? (isBuildCompatible(ui, build) ? 'Yes' : 'No') : null },
            ]}
          />

          <section className={CARD} aria-labelledby="about-resources">
            <h2 id="about-resources" className={CARD_TITLE}>
              Resources
            </h2>
            {/* Literal URLs: the API contract checker resolves every href statically. */}
            <ul className="grid gap-2 sm:grid-cols-2">
              <li>
                <a href="https://github.com/MarreqSW/Marreq/blob/main/docs/README.md" {...EXTERNAL_LINK}>
                  <LinkIcon name="menu_book" />
                  Documentation
                </a>
              </li>
              <li>
                <a href="https://github.com/MarreqSW/Marreq" {...EXTERNAL_LINK}>
                  <LinkIcon name="code" />
                  Source code
                </a>
              </li>
              <li>
                <a href="https://github.com/MarreqSW/Marreq/releases" {...EXTERNAL_LINK}>
                  <LinkIcon name="new_releases" />
                  Release notes
                </a>
              </li>
              <li>
                <a href="https://github.com/MarreqSW/Marreq/issues/new/choose" {...EXTERNAL_LINK}>
                  <LinkIcon name="bug_report" />
                  Report an issue
                </a>
              </li>
            </ul>
          </section>

          <section className={CARD} aria-labelledby="about-diagnostics">
            <h2 id="about-diagnostics" className={CARD_TITLE}>
              Diagnostic information
            </h2>
            <p className="mb-3 text-sm text-stitch-muted">
              Include this text when you report a problem. It contains only what is shown here: no user or project data.
            </p>
            <pre
              ref={diagnosticsRef}
              tabIndex={0}
              aria-label="Diagnostic information"
              data-testid="about-diagnostics-text"
              className="mb-3 overflow-x-auto rounded-lg border border-stitch-border bg-stitch-elevated p-3 font-mono text-xs text-stitch-fg"
            >
              {loading ? 'Loading…' : diagnostics}
            </pre>
            <div className="flex flex-wrap items-center gap-3">
              <button
                type="button"
                disabled={loading}
                onClick={() => void copyDiagnostics()}
                className="inline-flex items-center gap-2 rounded-md border border-stitch-border bg-stitch-elevated px-3 py-2 text-sm font-semibold text-stitch-fg hover:bg-stitch-higher disabled:opacity-50"
              >
                <span className="material-symbols-outlined text-lg" aria-hidden>
                  content_copy
                </span>
                Copy diagnostic information
              </button>
              <span role="status" aria-label="Copy result" className="text-sm text-stitch-muted">
                {copyMessage}
              </span>
            </div>
          </section>
        </div>
      </main>
    </div>
  );
}
