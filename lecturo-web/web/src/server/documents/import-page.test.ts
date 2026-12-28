// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { nextDownloadUrl, resolveRef } from './import-page';

const PAGE = 'https://downloads.example.test/page';

describe('nextDownloadUrl', () => {
  it('prefers a meta refresh over a direct link', () => {
    const html = `<!doctype html><html><head>
      <meta http-equiv="refresh" content="0; url=/files/real.pdf">
      </head><body><a href="/other.epub">other</a></body></html>`;
    expect(nextDownloadUrl(html, PAGE)).toBe('https://downloads.example.test/files/real.pdf');
  });

  it('accepts an unquoted http-equiv and single quotes', () => {
    const html = `<meta http-equiv=refresh content='1; URL=next.epub'>`;
    expect(nextDownloadUrl(html, 'https://downloads.example.test/books/page')).toBe(
      'https://downloads.example.test/books/next.epub',
    );
  });

  it('finds a direct PDF or EPUB link', () => {
    expect(nextDownloadUrl('<a class="x" href="files/book.pdf">download</a>', PAGE)).toBe(
      'https://downloads.example.test/files/book.pdf',
    );
    expect(nextDownloadUrl("<a href='book.epub?token=1'>download</a>", PAGE)).toBe(
      'https://downloads.example.test/book.epub?token=1',
    );
  });

  it('ignores non-book links and returns empty when there is no target', () => {
    expect(nextDownloadUrl('<a href="/about.html">about</a>', PAGE)).toBe('');
    expect(nextDownloadUrl('<p>Nothing to see</p>', PAGE)).toBe('');
    expect(nextDownloadUrl(new Uint8Array(), PAGE)).toBe('');
  });
});

describe('resolveRef', () => {
  it('resolves relative and protocol-relative references', () => {
    expect(resolveRef('https://example.test/a/b', '../c.pdf')).toBe('https://example.test/c.pdf');
    expect(resolveRef('https://example.test/a', '//cdn.example.test/x.epub')).toBe(
      'https://cdn.example.test/x.epub',
    );
    expect(resolveRef('https://example.test/a', 'https://other.test/x.pdf')).toBe(
      'https://other.test/x.pdf',
    );
  });

  it('returns empty for an unparseable reference', () => {
    expect(resolveRef('https://example.test/', 'http://[::1')).toBe('');
  });
});
