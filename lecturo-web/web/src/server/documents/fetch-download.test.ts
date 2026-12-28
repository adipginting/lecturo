// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { DownloadTooLargeError, NotABookError } from './errors';
import { fetchDocument } from './fetch-download';

const PDF = new TextEncoder().encode('%PDF-1.7\n%%EOF\n');
const EPUB_HEADER = new TextEncoder().encode('EPUB-CONTENT');

type Handler = (url: string) => Response;

function fakeFetch(handler: Handler): { calls: string[]; fetch: typeof fetch } {
  const calls: string[] = [];
  const fetchImpl = (async (input: RequestInfo | URL) => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
    calls.push(url);
    return handler(url);
  }) as typeof fetch;
  return { calls, fetch: fetchImpl };
}

function html(body: string): Response {
  return new Response(body, { status: 200, headers: { 'content-type': 'text/html' } });
}

const detectPdfOrEpub = async (bytes: Uint8Array): Promise<string | null> => {
  const head = new TextDecoder().decode(bytes.subarray(0, 5));
  if (head === '%PDF-') return 'pdf';
  if (head === 'EPUB-') return 'epub';
  return null;
};

describe('fetchDocument', () => {
  it('fetches a PDF directly', async () => {
    const plan = fakeFetch(() => new Response(PDF, { status: 200 }));
    const result = await fetchDocument(new URL('https://example.test/books/inference.pdf'), {
      fetch: plan.fetch,
    });
    expect(result.title).toBe('inference');
    expect(new TextDecoder().decode(result.data)).toBe('%PDF-1.7\n%%EOF\n');
    expect(plan.calls).toEqual(['https://example.test/books/inference.pdf']);
  });

  it('follows an HTML meta refresh download page', async () => {
    const plan = fakeFetch((url) => {
      if (url.endsWith('/page')) {
        return html(
          '<!doctype html><meta http-equiv="refresh" content="0; url=/real.pdf"><p>wait</p>',
        );
      }
      return new Response(PDF, { status: 200 });
    });
    const result = await fetchDocument(new URL('https://example.test/page'), {
      fetch: plan.fetch,
    });
    expect(result.title).toBe('real');
    expect(plan.calls).toEqual(['https://example.test/page', 'https://example.test/real.pdf']);
  });

  it('follows a direct EPUB link when the payload sniffs as EPUB', async () => {
    const plan = fakeFetch((url) => {
      if (url.endsWith('/page')) {
        return html('<a href="library/book.epub">download</a>');
      }
      return new Response(EPUB_HEADER, { status: 200 });
    });
    const result = await fetchDocument(new URL('https://example.test/page'), {
      fetch: plan.fetch,
      detect: detectPdfOrEpub,
    });
    expect(result.title).toBe('book');
    expect(plan.calls[1]).toBe('https://example.test/library/book.epub');
  });

  it('uses the Content-Disposition filename for the title', async () => {
    const plan = fakeFetch(
      () =>
        new Response(PDF, {
          status: 200,
          headers: {
            'content-disposition': 'attachment; filename="Inference Engineering.pdf"',
          },
        }),
    );
    const result = await fetchDocument(new URL('https://example.test/download?id=1'), {
      fetch: plan.fetch,
    });
    expect(result.title).toBe('Inference Engineering');
  });

  it('stops after three fetches and refuses the page', async () => {
    const plan = fakeFetch((url) => {
      const next = url.endsWith('/one') ? '/two' : url.endsWith('/two') ? '/three' : '/four';
      return html(
        `<a href="${next}.pdf">x</a><meta http-equiv="refresh" content="0; url=${next}">`,
      );
    });
    await expect(
      fetchDocument(new URL('https://example.test/one'), { fetch: plan.fetch }),
    ).rejects.toMatchObject({ name: 'NotABookError', title: 'three' });
    expect(plan.calls).toEqual([
      'https://example.test/one',
      'https://example.test/two',
      'https://example.test/three',
    ]);
  });

  it('refuses an HTML page with no download target by its title', async () => {
    const plan = fakeFetch(() => html('<!doctype html><p>Nothing to see</p>'));
    await expect(
      fetchDocument(new URL('https://example.test/page'), { fetch: plan.fetch }),
    ).rejects.toMatchObject({ name: 'NotABookError', title: 'page' });
  });

  it('refuses a non-http(s) download target', async () => {
    const plan = fakeFetch(() =>
      html('<meta http-equiv="refresh" content="0; url=ftp://example.test/book.pdf">'),
    );
    await expect(
      fetchDocument(new URL('https://example.test/page'), { fetch: plan.fetch }),
    ).rejects.toBeInstanceOf(NotABookError);
  });

  it('reports a payload over the cap as too large', async () => {
    const plan = fakeFetch(() => new Response(PDF, { status: 200 }));
    await expect(
      fetchDocument(new URL('https://example.test/book.pdf'), { fetch: plan.fetch, maxBytes: 5 }),
    ).rejects.toBeInstanceOf(DownloadTooLargeError);
  });

  it('reports a non-200 upstream as an error', async () => {
    const plan = fakeFetch(() => new Response('missing', { status: 404 }));
    await expect(
      fetchDocument(new URL('https://example.test/book.pdf'), { fetch: plan.fetch }),
    ).rejects.toThrow('upstream answered 404');
  });

  it('propagates a transport failure', async () => {
    const failing = (async () => {
      throw new TypeError('network down');
    }) as unknown as typeof fetch;
    await expect(
      fetchDocument(new URL('https://example.test/book.pdf'), { fetch: failing }),
    ).rejects.toThrow('network down');
  });
});
