/** Escapes a string for inclusion in a CSV cell. */
export function escapeCsv(s: string, forceQuotes = false): string {
  if (forceQuotes || /[",\r\n]/.test(s)) return `"${s.replace(/"/g, '""')}"`;
  return s;
}

/** Escapes a CSV cell and marks formula-like values as spreadsheet text. */
export function escapeSpreadsheetCsv(s: string): string {
  // Spreadsheet importers can ignore leading whitespace and control characters.
  const formulaLike = /^[\s\p{Cc}\p{Cf}]*[=+@＝＋－＠\t\r\n-]/u.test(s);
  return formulaLike ? escapeCsv(`'${s}`, true) : escapeCsv(s);
}

/** Builds a compact page list: 1 2 3 4 5 … 50 style. */
export function paginationItems(current: number, total: number): (number | 'dots')[] {
  if (total <= 7) return Array.from({ length: total }, (_, i) => i + 1);
  if (current <= 4) return [1, 2, 3, 4, 5, 'dots', total];
  if (current >= total - 3) {
    return [1, 'dots', total - 4, total - 3, total - 2, total - 1, total];
  }
  return [1, 'dots', current - 1, current, current + 1, 'dots', total];
}

/** Saves a blob to disk under the given filename. */
export function triggerDownload(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

/** Builds a CSV from plain headers and rows, escaping every cell, and triggers a browser download. */
export function downloadCsv(filename: string, headers: string[], rows: string[][]): void {
  const lines = [headers, ...rows].map((row) => row.map(escapeSpreadsheetCsv).join(','));
  const blob = new Blob([lines.join('\n')], { type: 'text/csv;charset=utf-8' });
  triggerDownload(blob, filename);
}
