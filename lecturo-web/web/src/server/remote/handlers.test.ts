// @vitest-environment node
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Pool } from 'pg';
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest';
import { isUuidV7 } from '../../domain/uuidv7';
import { routes } from '../api/remote';
import { HttpError } from '../api/http';
import type { RequestContext, ServerContext } from '../api/types';
import { MemoryBlobStore } from '../blob';
import { loadConfig } from '../config';
import { Secretbox } from '../secretbox';
import type { Queryable } from './documents';

const rootFeed = `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Calibre Library</title>
  <link rel="search" type="application/atom+xml" href="/opds/search?q={searchTerms}"/>
  <entry>
    <title>Inference Engineering</title>
    <id>book:1</id>
    <author><name>Ada Lovelace</name></author>
    <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/get/pdf/1"/>
  </entry>
  <entry>
    <title>Series: Talks</title>
    <id>cat:1</id>
    <link rel="subsection" type="application/atom+xml" href="/opds/series/1"/>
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

const pdfBytes = new TextEncoder().encode('%PDF-1.7\n%%EOF\n');
const fixedDate = new Date('2026-03-04T05:06:07.890Z');
const box = new Secretbox(new Uint8Array(32).fill(9));

interface SettingsRow {
  calibre_url: string | null;
  calibre_user: string | null;
  calibre_password_enc: Buffer | null;
  zotero_user_id: string | null;
  zotero_api_key_enc: Buffer | null;
}

interface DocumentRow {
  id: string;
  user_id: string;
  title: string;
  format: string;
  locator: string | null;
  byte_size: number | string | null;
  blob_key: string;
  source: string | null;
  remote_id: string | null;
  created_at: Date;
  updated_at: Date;
}

class FakeRemoteDb implements Queryable {
  settings: SettingsRow | null = null;
  documents: DocumentRow[] = [];
  documentInserts: unknown[][] = [];

  async query(text: string, values: unknown[] = []): Promise<{ rows: Record<string, unknown>[] }> {
    if (text.includes('insert into server_settings')) {
      const [calibreUrl, calibreUser, calibrePasswordEnc, zoteroUserId, zoteroApiKeyEnc] =
        values.slice(1);
      this.settings = {
        calibre_url: (calibreUrl as string | null) ?? null,
        calibre_user: (calibreUser as string | null) ?? null,
        calibre_password_enc: (calibrePasswordEnc as Buffer | null) ?? null,
        zotero_user_id: (zoteroUserId as string | null) ?? null,
        zotero_api_key_enc: (zoteroApiKeyEnc as Buffer | null) ?? null,
      };
      return { rows: [] };
    }
    if (text.includes('insert into documents')) {
      this.documentInserts.push(values);
      const [id, userId, title, format, byteSize, blobKey, source, remoteId] = values;
      const row: DocumentRow = {
        id: id as string,
        user_id: userId as string,
        title: title as string,
        format: format as string,
        locator: null,
        byte_size: String(byteSize),
        blob_key: blobKey as string,
        source: (source as string | null) ?? null,
        remote_id: (remoteId as string | null) ?? null,
        created_at: fixedDate,
        updated_at: fixedDate,
      };
      this.documents.push(row);
      return { rows: [row as unknown as Record<string, unknown>] };
    }
    if (text.includes('select id::text, remote_id from documents')) {
      const [userId, source, ids] = values;
      const wanted = new Set((ids as string[]) ?? []);
      const rows = this.documents
        .filter(
          (doc) =>
            doc.user_id === userId &&
            doc.source === source &&
            doc.remote_id !== null &&
            wanted.has(doc.remote_id),
        )
        .map((doc) => ({ id: doc.id, remote_id: doc.remote_id }));
      return { rows };
    }
    if (text.includes('has_calibre_password')) {
      if (!this.settings) return { rows: [] };
      return {
        rows: [
          {
            calibre_url: this.settings.calibre_url,
            calibre_user: this.settings.calibre_user,
            has_calibre_password: this.settings.calibre_password_enc !== null,
            zotero_user_id: this.settings.zotero_user_id,
            has_zotero_key: this.settings.zotero_api_key_enc !== null,
          },
        ],
      };
    }
    if (text.includes('from server_settings where user_id = $1')) {
      if (!this.settings) return { rows: [] };
      return { rows: [this.settings as unknown as Record<string, unknown>] };
    }
    return { rows: [] };
  }
}

let calibre: Server;
let calibreUrl = '';
let zotero: Server;
let zoteroUrl = '';
const calibreQueries: string[] = [];
const zoteroKeys: (string | undefined)[] = [];

function send(response: ServerResponse, status: number, body: string, type = 'text/plain') {
  response.writeHead(status, { 'content-type': type });
  response.end(body);
}

beforeAll(async () => {
  calibre = createServer((request: IncomingMessage, response: ServerResponse) => {
    const url = new URL(request.url ?? '/', 'http://localhost');
    calibreQueries.push(`${url.pathname}${url.search}`);
    switch (url.pathname) {
      case '/opds':
        send(response, 200, rootFeed, 'application/atom+xml');
        return;
      case '/opds/search':
        send(response, 200, searchFeed, 'application/atom+xml');
        return;
      case '/opds/series/1':
        send(response, 200, seriesFeed, 'application/atom+xml');
        return;
      case '/get/pdf/1':
        send(response, 200, new TextDecoder().decode(pdfBytes), 'application/pdf');
        return;
      case '/get/html':
        send(response, 200, '<!doctype html><html><body>not a book</body></html>', 'text/html');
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

  zotero = createServer((request, response) => {
    const url = new URL(request.url ?? '/', 'http://localhost');
    zoteroKeys.push(request.headers['zotero-api-key'] as string | undefined);
    if (url.pathname === '/users/42/items') {
      send(
        response,
        200,
        JSON.stringify([
          {
            key: 'ZKEY1',
            data: {
              itemType: 'attachment',
              title: 'Zotero Paper',
              filename: 'paper.pdf',
              contentType: 'application/pdf',
              creators: [{ firstName: 'Grace', lastName: 'Hopper' }],
            },
          },
        ]),
        'application/json',
      );
      return;
    }
    if (url.pathname === '/users/42/items/ZKEY1/file') {
      send(response, 200, new TextDecoder().decode(pdfBytes), 'application/pdf');
      return;
    }
    send(response, 404, 'not found');
  });
  await new Promise<void>((resolve) => zotero.listen(0, '127.0.0.1', resolve));
  zoteroUrl = `http://127.0.0.1:${(zotero.address() as AddressInfo).port}`;
});

afterAll(async () => {
  await new Promise<void>((resolve) => calibre.close(() => resolve()));
  await new Promise<void>((resolve) => zotero.close(() => resolve()));
});

beforeEach(() => {
  calibreQueries.length = 0;
  zoteroKeys.length = 0;
});

function calibreSettings(db: FakeRemoteDb): void {
  db.settings = {
    calibre_url: calibreUrl,
    calibre_user: null,
    calibre_password_enc: null,
    zotero_user_id: null,
    zotero_api_key_enc: null,
  };
}

function context(
  db: FakeRemoteDb,
  options: {
    method?: string;
    path?: string;
    body?: string;
    params?: Record<string, string>;
    blob?: MemoryBlobStore | null;
    env?: Record<string, string>;
  } = {},
): RequestContext {
  const method = options.method ?? 'GET';
  const request = new Request(
    `http://localhost${options.path ?? '/api/v1/remote/calibre/browse'}`,
    {
      method,
      ...(options.body === undefined
        ? {}
        : { body: options.body, headers: { 'content-type': 'application/json' } }),
    },
  );
  const ctx: ServerContext = {
    config: loadConfig(options.env ?? {}),
    pool: db as unknown as Pool,
    blob: options.blob === undefined ? new MemoryBlobStore() : options.blob,
    secretbox: box,
    identity: null,
  };
  return {
    request,
    url: new URL(request.url),
    params: options.params ?? { source: 'calibre' },
    ctx,
    user: { id: 'u1', email: 'reader@example.com', createdAt: '2026-01-01T00:00:00.000Z' },
    session: {
      userId: 'u1',
      csrfToken: 'csrf',
      expiresAt: new Date('2026-01-02T00:00:00.000Z'),
    },
    sessionToken: 'token',
  };
}

function route(
  method: string,
  pattern: string,
): { handler: (rc: RequestContext) => Promise<Response> } {
  const found = routes.find(
    (candidate) => candidate.method === method && candidate.pattern === pattern,
  );
  if (!found) throw new Error(`missing ${method} ${pattern} route`);
  return { handler: async (rc) => await found.handler(rc) };
}

describe('remote API', () => {
  it('declares the auth requirements', () => {
    expect(routes.map((r) => [r.method, r.pattern, r.auth])).toEqual([
      ['GET', '/api/v1/remote/:source/browse', 'user'],
      ['GET', '/api/v1/remote/:source/search', 'user'],
      ['POST', '/api/v1/remote/:source/download', 'csrf'],
    ]);
  });

  it('browses Calibre and marks already downloaded items', async () => {
    const db = new FakeRemoteDb();
    calibreSettings(db);
    db.documents.push({
      id: 'doc-existing',
      user_id: 'u1',
      title: 'Inference Engineering',
      format: 'pdf',
      locator: null,
      byte_size: 10,
      blob_key: 'documents/u1/doc-existing.pdf',
      source: 'calibre',
      remote_id: 'book:1#pdf',
      created_at: fixedDate,
      updated_at: fixedDate,
    });
    const response = await route('GET', '/api/v1/remote/:source/browse').handler(
      context(db, { blob: null }),
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      title: 'Calibre Library',
      path: null,
      searchable: true,
      items: [
        {
          remoteId: 'book:1#pdf',
          title: 'Inference Engineering',
          format: 'pdf',
          author: 'Ada Lovelace',
          url: `${calibreUrl}/get/pdf/1`,
          isCatalog: false,
          downloaded: true,
          documentId: 'doc-existing',
        },
        {
          remoteId: 'cat:1',
          title: 'Series: Talks',
          format: '',
          author: null,
          url: `${calibreUrl}/opds/series/1`,
          isCatalog: true,
          downloaded: false,
          documentId: null,
        },
      ],
    });
  });

  it('forwards the browse path and search query, trimming the query', async () => {
    const db = new FakeRemoteDb();
    calibreSettings(db);
    const relative = await route('GET', '/api/v1/remote/:source/browse').handler(
      context(db, { path: '/api/v1/remote/calibre/browse?path=%2Fopds%2Fseries%2F1' }),
    );
    expect(await relative.json()).toMatchObject({
      title: 'Series: Talks',
      path: '/opds/series/1',
    });

    const absolute = await route('GET', '/api/v1/remote/:source/browse').handler(
      context(db, {
        path: `/api/v1/remote/calibre/browse?path=${encodeURIComponent(`${calibreUrl}/opds/series/1`)}`,
      }),
    );
    expect(await absolute.json()).toMatchObject({ title: 'Series: Talks' });

    const search = await route('GET', '/api/v1/remote/:source/search').handler(
      context(db, { path: '/api/v1/remote/calibre/search?q=%20meditations%20' }),
    );
    expect(await search.json()).toEqual({
      title: 'Search results',
      path: null,
      searchable: true,
      items: [
        {
          remoteId: 'book:2#epub',
          title: 'Meditations',
          format: 'epub',
          author: null,
          url: `${calibreUrl}/get/epub/2`,
          isCatalog: false,
          downloaded: false,
          documentId: null,
        },
      ],
    });
    expect(calibreQueries.at(-1)).toBe('/opds/search?q=meditations');
  });

  it('browses Zotero using the configured base URL and decrypted API key', async () => {
    const db = new FakeRemoteDb();
    db.settings = {
      calibre_url: null,
      calibre_user: null,
      calibre_password_enc: null,
      zotero_user_id: '42',
      zotero_api_key_enc: box.seal(Buffer.from('zkey', 'utf8')),
    };
    const response = await route('GET', '/api/v1/remote/:source/browse').handler(
      context(db, {
        path: '/api/v1/remote/zotero/browse',
        params: { source: 'zotero' },
        env: { LECTURO_ZOTERO_BASE_URL: zoteroUrl },
      }),
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      title: 'Zotero',
      path: null,
      searchable: true,
      items: [
        {
          remoteId: 'ZKEY1',
          title: 'Zotero Paper',
          format: 'pdf',
          author: 'Grace Hopper',
          url: `${zoteroUrl}/users/42/items/ZKEY1/file`,
          isCatalog: false,
          downloaded: false,
          documentId: null,
        },
      ],
    });
    expect(zoteroKeys).toEqual(['zkey']);
  });

  it('maps unknown sources, unconfigured sources and upstream failures', async () => {
    const db = new FakeRemoteDb();
    const unknown = await route('GET', '/api/v1/remote/:source/browse')
      .handler(context(db, { params: { source: 'dropbox' } }))
      .catch((caught: unknown) => caught);
    expect(unknown).toMatchObject({ status: 404, code: 'not_found' });

    const notConfigured = await route('GET', '/api/v1/remote/:source/browse')
      .handler(context(db))
      .catch((caught: unknown) => caught);
    expect(notConfigured).toMatchObject({
      status: 422,
      code: 'provider_unconfigured',
      message: 'That source is not configured yet.',
    });

    calibreSettings(db);
    const upstream = await route('GET', '/api/v1/remote/:source/browse')
      .handler(
        context(db, {
          path: `/api/v1/remote/calibre/browse?path=${encodeURIComponent(`${calibreUrl}/bad`)}`,
        }),
      )
      .catch((caught: unknown) => caught);
    expect(upstream).toMatchObject({
      status: 502,
      code: 'upstream_failed',
      message: 'The source could not be reached.',
    });
  });

  it('refuses an empty search query before touching a source', async () => {
    const db = new FakeRemoteDb();
    for (const query of ['', '?q=', '?q=%20%20']) {
      const error = await route('GET', '/api/v1/remote/:source/search')
        .handler(
          context(db, {
            params: { source: 'dropbox' },
            path: `/api/v1/remote/dropbox/search${query}`,
          }),
        )
        .catch((caught: unknown) => caught);
      expect(error).toMatchObject({
        status: 422,
        code: 'invalid_payload',
        message: 'Enter something to search for.',
      });
    }
  });

  it('downloads a Calibre PDF into blob storage with provenance and returns the document', async () => {
    const db = new FakeRemoteDb();
    calibreSettings(db);
    const blob = new MemoryBlobStore();
    const response = await route('POST', '/api/v1/remote/:source/download').handler(
      context(db, {
        method: 'POST',
        path: '/api/v1/remote/calibre/download',
        body: JSON.stringify({
          remoteId: 'book:1#pdf',
          url: `${calibreUrl}/get/pdf/1`,
          title: 'Inference Engineering',
        }),
        blob,
      }),
    );
    expect(response.status).toBe(201);
    const doc = (await response.json()) as Record<string, unknown>;
    expect(isUuidV7(String(doc['id']))).toBe(true);
    expect(doc).toEqual({
      id: doc['id'],
      title: 'Inference Engineering',
      format: 'pdf',
      locator: null,
      byteSize: pdfBytes.byteLength,
      source: 'calibre',
      remoteId: 'book:1#pdf',
      createdAt: fixedDate.toISOString(),
      updatedAt: fixedDate.toISOString(),
    });

    const key = `documents/u1/${String(doc['id'])}.pdf`;
    expect(blob.keys()).toEqual([key]);
    const stored = await blob.get(key);
    expect(Array.from(stored.body as Uint8Array)).toEqual(Array.from(pdfBytes));
    expect(stored.contentType).toBe('application/pdf');
    expect(db.documentInserts[0]).toEqual([
      doc['id'],
      'u1',
      'Inference Engineering',
      'pdf',
      pdfBytes.byteLength,
      key,
      'calibre',
      'book:1#pdf',
    ]);
  });

  it('rejects a non-book download with 415 and leaves no stored data', async () => {
    const db = new FakeRemoteDb();
    calibreSettings(db);
    const blob = new MemoryBlobStore();
    const error = await route('POST', '/api/v1/remote/:source/download')
      .handler(
        context(db, {
          method: 'POST',
          path: '/api/v1/remote/calibre/download',
          body: JSON.stringify({
            remoteId: 'page:1',
            url: `${calibreUrl}/get/html`,
            title: 'A Web Page',
          }),
          blob,
        }),
      )
      .catch((caught: unknown) => caught);
    expect(error).toBeInstanceOf(HttpError);
    expect(error).toMatchObject({
      status: 415,
      code: 'not_a_book',
      message: 'A Web Page is not a book — only PDF and EPUB are supported.',
    });
    expect(blob.keys()).toEqual([]);
    expect(db.documentInserts).toEqual([]);
  });

  it('validates the download body and maps failures', async () => {
    const db = new FakeRemoteDb();
    calibreSettings(db);
    const missingUrl = await route('POST', '/api/v1/remote/:source/download')
      .handler(
        context(db, {
          method: 'POST',
          body: JSON.stringify({ remoteId: 'x' }),
        }),
      )
      .catch((caught: unknown) => caught);
    expect(missingUrl).toMatchObject({
      status: 422,
      code: 'invalid_payload',
      message: 'A download needs a URL.',
    });

    for (const body of ['{"url":5}', '[]', '"x"']) {
      const bad = await route('POST', '/api/v1/remote/:source/download')
        .handler(context(db, { method: 'POST', body }))
        .catch((caught: unknown) => caught);
      expect(bad).toMatchObject({ status: 400, code: 'invalid_payload' });
    }

    const unknown = await route('POST', '/api/v1/remote/:source/download')
      .handler(
        context(db, {
          method: 'POST',
          params: { source: 'dropbox' },
          body: JSON.stringify({ remoteId: 'x', url: `${calibreUrl}/get/pdf/1` }),
        }),
      )
      .catch((caught: unknown) => caught);
    expect(unknown).toMatchObject({ status: 404, code: 'not_found' });

    const upstream = await route('POST', '/api/v1/remote/:source/download')
      .handler(
        context(db, {
          method: 'POST',
          body: JSON.stringify({ remoteId: 'x', url: `${calibreUrl}/bad`, title: 'Book' }),
        }),
      )
      .catch((caught: unknown) => caught);
    expect(upstream).toMatchObject({
      status: 502,
      code: 'upstream_failed',
      message: 'The download failed.',
    });

    const noBlob = await route('POST', '/api/v1/remote/:source/download')
      .handler(
        context(db, {
          method: 'POST',
          body: JSON.stringify({ remoteId: 'x', url: `${calibreUrl}/get/pdf/1` }),
          blob: null,
        }),
      )
      .catch((caught: unknown) => caught);
    expect(noBlob).toMatchObject({ status: 503, code: 'internal_error' });
  });
});
