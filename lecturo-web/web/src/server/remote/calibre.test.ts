// @vitest-environment node
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import type { ServerCredentials } from '../servers/types';
import { CalibreSource, formatFromMime, pageFromOpdsFeed, parseOpdsFeed } from './calibre';
import { RemoteNotConfiguredError, RemoteUpstreamError } from './types';

const rootFeed = `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Calibre Library</title>
  <link rel="search" type="application/atom+xml" href="/opds/search?q={searchTerms}"/>
  <entry>
    <title>Inference Engineering</title>
    <id>book:1</id>
    <author><name>Ada Lovelace</name></author>
    <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/epub/1"/>
    <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/get/pdf/1"/>
    <link rel="subsection" type="application/atom+xml" href="/opds/series/1"/>
  </entry>
  <entry>
    <title>Series: Talks</title>
    <id>cat:1</id>
    <link rel="subsection" type="application/atom+xml" href="/opds/series/1"/>
  </entry>
  <entry>
    <title>Unsupported format</title>
    <id>book:3</id>
    <link rel="http://opds-spec.org/acquisition" type="application/x-mobipocket-ebook" href="/get/mobi/3"/>
  </entry>
</feed>`;

const searchFeed = `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Search results</title>
  <entry>
    <title>Meditations</title>
    <id>book:2</id>
    <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/epub/2"/>
  </entry>
</feed>`;

const seriesFeed = `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Series: Talks</title>
  <entry>
    <title>Talk One</title>
    <id>book:9</id>
    <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/get/pdf/9"/>
  </entry>
</feed>`;

let calibre: Server;
let calibreUrl = '';
const seen: { path: string; authorization: string | undefined; accept: string | undefined }[] = [];

function send(response: ServerResponse, status: number, body: string, type = 'text/plain') {
  response.writeHead(status, { 'content-type': type });
  response.end(body);
}

beforeAll(async () => {
  calibre = createServer((request: IncomingMessage, response: ServerResponse) => {
    const url = new URL(request.url ?? '/', 'http://localhost');
    seen.push({
      path: `${url.pathname}${url.search}`,
      authorization: request.headers.authorization,
      accept: request.headers.accept,
    });
    switch (url.pathname) {
      case '/opds':
        send(response, 200, rootFeed, 'application/atom+xml');
        return;
      case '/opds/series/1':
        send(response, 200, seriesFeed, 'application/atom+xml');
        return;
      case '/opds/search':
        send(response, 200, searchFeed, 'application/atom+xml');
        return;
      case '/private/opds':
        if (
          request.headers.authorization !==
          `Basic ${Buffer.from('reader:secret').toString('base64')}`
        ) {
          send(response, 401, 'unauthorized');
          return;
        }
        send(response, 200, rootFeed, 'application/atom+xml');
        return;
      case '/get/pdf/1':
        send(response, 200, '%PDF-1.7\n%%EOF\n', 'application/pdf');
        return;
      case '/get/pdf/9':
        send(response, 200, '%PDF-1.7\n%%EOF\n', 'application/pdf');
        return;
      case '/broken':
        send(response, 200, '<feed><title>broken', 'application/atom+xml');
        return;
      case '/bad':
        send(response, 500, 'nope');
        return;
      default:
        send(response, 404, 'not found');
    }
  });
  await new Promise<void>((resolve) => calibre.listen(0, '127.0.0.1', resolve));
  calibreUrl = `http://127.0.0.1:${(calibre.address() as AddressInfo).port}`;
});

afterAll(async () => {
  await new Promise<void>((resolve) => calibre.close(() => resolve()));
});

function credentials(overrides: Partial<ServerCredentials> = {}): ServerCredentials {
  return {
    calibreUrl: calibreUrl,
    calibreUser: '',
    calibrePassword: '',
    zoteroUserId: '',
    zoteroApiKey: '',
    ...overrides,
  };
}

describe('CalibreSource', () => {
  it('browses the root OPDS feed: book formats and catalog folders', async () => {
    const source = new CalibreSource();
    const page = await source.browse(credentials({ calibreUrl: `${calibreUrl}/` }), '');
    expect(page.title).toBe('Calibre Library');
    expect(page.path).toBe('');
    expect(page.searchable).toBe(true);
    expect(page.items).toHaveLength(3);
    expect(page.items.filter((item) => item.isCatalog)).toEqual([
      {
        remoteId: 'cat:1',
        title: 'Series: Talks',
        format: '',
        author: '',
        url: `${calibreUrl}/opds/series/1`,
        isCatalog: true,
      },
    ]);
    const epub = page.items.find((item) => item.format === 'epub');
    expect(epub).toEqual({
      remoteId: 'book:1#epub',
      title: 'Inference Engineering',
      format: 'epub',
      author: 'Ada Lovelace',
      url: `${calibreUrl}/get/epub/1`,
      isCatalog: false,
    });
    const pdf = page.items.find((item) => item.format === 'pdf');
    expect(pdf).toMatchObject({
      remoteId: 'book:1#pdf',
      url: `${calibreUrl}/get/pdf/1`,
    });
    // A book with acquisitions does not also become a catalog row.
    expect(page.items.some((item) => item.remoteId === 'book:1')).toBe(false);
    expect(page.items.some((item) => item.title === 'Unsupported format')).toBe(false);
    expect(seen.at(-1)?.path).toBe('/opds');
    expect(seen.at(-1)?.accept).toBe('application/atom+xml, application/xml');
  });

  it('builds relative subsection targets and follows absolute ones', async () => {
    const source = new CalibreSource();
    const relative = await source.browse(credentials(), '/opds/series/1');
    expect(relative.title).toBe('Series: Talks');
    expect(relative.path).toBe('/opds/series/1');
    expect(relative.items).toHaveLength(1);
    expect(seen.at(-1)?.path).toBe('/opds/series/1');

    const absolute = await source.browse(credentials(), `${calibreUrl}/opds/series/1`);
    expect(absolute.title).toBe('Series: Talks');
    expect(absolute.path).toBe(`${calibreUrl}/opds/series/1`);
  });

  it('searches through the OpenSearch template and encodes the query', async () => {
    const source = new CalibreSource();
    const page = await source.search(credentials(), 'a b&c');
    expect(page.title).toBe('Search results');
    expect(page.path).toBe('');
    expect(page.searchable).toBe(true);
    expect(page.items).toHaveLength(1);
    expect(page.items[0]?.title).toBe('Meditations');
    const lastPath = seen.at(-1)?.path ?? '';
    expect(lastPath.startsWith('/opds/search?q=')).toBe(true);
    expect(lastPath).toBe('/opds/search?q=a+b%26c');
  });

  it('falls back to /opds/search/{escaped} when no template is declared', async () => {
    const requested: string[] = [];
    const feedWithoutSearch = `<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
      <title>Calibre</title>
      <entry><title>Meditations</title><id>book:2</id>
        <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/epub/2"/>
      </entry>
    </feed>`;
    const source = new CalibreSource({
      fetchImpl: async (input) => {
        const url =
          typeof input === 'string' ? input : input instanceof URL ? input.href : input.url;
        requested.push(url);
        return new Response(feedWithoutSearch, {
          status: 200,
          headers: { 'content-type': 'application/atom+xml' },
        });
      },
    });
    const page = await source.search(credentials(), 'a b');
    expect(page.searchable).toBe(false);
    expect(requested).toEqual([`${calibreUrl}/opds`, `${calibreUrl}/opds/search/a%20b`]);
  });

  it('sends Basic auth only when a calibre user is configured', async () => {
    const source = new CalibreSource();
    await source.browse(credentials(), '');
    expect(seen.at(-1)?.authorization).toBeUndefined();

    const page = await source.browse(
      credentials({ calibreUser: 'reader', calibrePassword: 'secret' }),
      `${calibreUrl}/private/opds`,
    );
    expect(page.title).toBe('Calibre Library');
    const expected = `Basic ${Buffer.from('reader:secret').toString('base64')}`;
    expect(seen.at(-1)?.authorization).toBe(expected);
  });

  it('fetches a book payload with Basic auth and its content type', async () => {
    const source = new CalibreSource();
    const result = await source.fetch(
      credentials({ calibreUser: 'reader', calibrePassword: 'secret' }),
      `${calibreUrl}/get/pdf/1`,
    );
    expect(new TextDecoder().decode(result.data)).toBe('%PDF-1.7\n%%EOF\n');
    expect(result.contentType).toBe('application/pdf');
    expect(seen.at(-1)?.authorization).toBe(
      `Basic ${Buffer.from('reader:secret').toString('base64')}`,
    );
  });

  it('reports unconfigured, upstream, malformed-feed and not-found failures', async () => {
    const source = new CalibreSource();
    await expect(source.browse(credentials({ calibreUrl: '' }), '')).rejects.toBeInstanceOf(
      RemoteNotConfiguredError,
    );
    await expect(source.search(credentials({ calibreUrl: '' }), 'x')).rejects.toBeInstanceOf(
      RemoteNotConfiguredError,
    );
    await expect(source.browse(credentials(), '/bad')).rejects.toBeInstanceOf(RemoteUpstreamError);
    await expect(source.browse(credentials(), '/broken')).rejects.toBeInstanceOf(
      RemoteUpstreamError,
    );
    await expect(source.fetch(credentials(), `${calibreUrl}/missing`)).rejects.toBeInstanceOf(
      RemoteUpstreamError,
    );
  });
});

describe('OPDS feed parsing', () => {
  it('parses Atom namespace-prefixed feeds', () => {
    const feed = parseOpdsFeed(
      `<?xml version="1.0"?>
      <atom:feed xmlns:atom="http://www.w3.org/2005/Atom">
        <atom:title>Prefixed</atom:title>
        <atom:entry>
          <atom:title>Book</atom:title>
          <atom:id>book:7</atom:id>
          <atom:author><atom:name>Grace Hopper</atom:name></atom:author>
          <atom:link rel="http://opds-spec.org/acquisition" type="application/pdf" href="files/book.pdf"/>
        </atom:entry>
      </atom:feed>`,
    );
    const page = pageFromOpdsFeed(feed, 'p', 'http://calibre.test/opds');
    expect(page.title).toBe('Prefixed');
    expect(page.items[0]).toEqual({
      remoteId: 'book:7#pdf',
      title: 'Book',
      format: 'pdf',
      author: 'Grace Hopper',
      url: 'http://calibre.test/files/book.pdf',
      isCatalog: false,
    });
  });

  it('recognises acquisition MIME types by prefix', () => {
    expect(formatFromMime('application/epub+zip')).toBe('epub');
    expect(formatFromMime('application/pdf; charset=binary')).toBe('pdf');
    expect(formatFromMime('application/x-mobipocket-ebook')).toBe('');
  });
});
