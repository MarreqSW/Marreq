import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { downloadCsv, escapeCsv, escapeSpreadsheetCsv, paginationItems } from '../tableUtils';

describe('escapeCsv', () => {
  it('returns plain strings unchanged', () => {
    expect(escapeCsv('hello')).toBe('hello');
    expect(escapeCsv('simple text')).toBe('simple text');
  });

  it('quotes strings containing commas', () => {
    expect(escapeCsv('a,b')).toBe('"a,b"');
  });

  it.each(['\n', '\r\n', '\r'])('quotes strings containing %j line breaks', (lineBreak) => {
    const text = `line1${lineBreak}line2`;
    expect(escapeCsv(text)).toBe(`"${text}"`);
  });

  it('quotes and doubles embedded quotes', () => {
    expect(escapeCsv('say "hi"')).toBe('"say ""hi"""');
  });

  it('leaves spreadsheet text markers to callers that opt in', () => {
    expect(escapeCsv('=1+1')).toBe('=1+1');
  });
});

describe('escapeSpreadsheetCsv', () => {
  it.each([
    '=1+1', '+1', '-1', '@value', '\ttext', '\rtext', '\ntext',
    '  =1', ' \ttext', '\u00a0+1', '\u200b-1', '\u0001@value', '\ufeff＝1',
    '＋1', '－1', '＠value',
  ])('quotes and adds an apostrophe before %j', (text) => {
    expect(escapeSpreadsheetCsv(text)).toBe(`"'${text}"`);
  });

  it.each(['', '  plain text', 'naïve 🔧', '# Markdown', "It's text", 'ratio=1'])(
    'preserves ordinary cell content %j', (text) => {
      expect(escapeSpreadsheetCsv(text)).toBe(text);
    },
  );
});

describe('paginationItems', () => {
  it('lists all pages when total is small', () => {
    expect(paginationItems(1, 5)).toEqual([1, 2, 3, 4, 5]);
    expect(paginationItems(3, 7)).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });

  it('shows leading window with trailing dots', () => {
    expect(paginationItems(1, 20)).toEqual([1, 2, 3, 4, 5, 'dots', 20]);
    expect(paginationItems(4, 20)).toEqual([1, 2, 3, 4, 5, 'dots', 20]);
  });

  it('shows trailing window with leading dots', () => {
    expect(paginationItems(18, 20)).toEqual([1, 'dots', 16, 17, 18, 19, 20]);
    expect(paginationItems(20, 20)).toEqual([1, 'dots', 16, 17, 18, 19, 20]);
  });

  it('shows middle window with dots on both sides', () => {
    expect(paginationItems(10, 20)).toEqual([1, 'dots', 9, 10, 11, 'dots', 20]);
  });
});

describe('downloadCsv', () => {
  const originalCreateObjectURL = URL.createObjectURL;
  const originalRevokeObjectURL = URL.revokeObjectURL;

  beforeEach(() => {
    URL.createObjectURL = vi.fn(() => 'blob:mock-url');
    URL.revokeObjectURL = vi.fn();
  });

  afterEach(() => {
    URL.createObjectURL = originalCreateObjectURL;
    URL.revokeObjectURL = originalRevokeObjectURL;
    vi.restoreAllMocks();
  });

  it('builds a CSV blob with every cell escaped and triggers a download click', async () => {
    const click = vi.fn();
    const createElement = vi.spyOn(document, 'createElement').mockImplementation((tag) => {
      if (tag === 'a') {
        return {
          href: '',
          download: '',
          click,
        } as unknown as HTMLAnchorElement;
      }
      return document.createElement(tag);
    });

    downloadCsv('export.csv', ['A', 'B'], [
      ['1', '2,5'],
      ['=1+1', '4'],
    ]);

    expect(URL.createObjectURL).toHaveBeenCalled();
    const blob = vi.mocked(URL.createObjectURL).mock.calls[0]![0] as Blob;
    expect(await blob.text()).toBe('A,B\n1,"2,5"\n"\'=1+1",4');
    expect(click).toHaveBeenCalled();
    expect(URL.revokeObjectURL).toHaveBeenCalledWith('blob:mock-url');
    createElement.mockRestore();
  });
});
