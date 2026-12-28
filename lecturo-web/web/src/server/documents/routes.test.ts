// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import type { Pool } from 'pg';
import { handleApi } from '../api/index';
import { routes } from '../api/documents';
import type { ServerContext } from '../api/types';
import { MemoryBlobStore } from '../blob';
import { loadConfig } from '../config';
import type { IdentityService } from '../identity/service';
import { isUuidV7 } from '../../domain/uuidv7';
import { readFixtureFile } from '../../test/fixtures';

const USER = {
  id: '01900000-0000-7000-8000-000000000001',
  email: 'reader@example.com',
  createdAt: '2026-01-01T00:00:00.000Z',
};
const BASE = 'http://localhost';
const PDF = new TextEncoder().encode('%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n');
const EPUB = readFixtureFile('files/minimal.epub');

function fakeIdentity(): IdentityService {
  return {
    async session(token: string) {
      return token === 'session-token'
        ? {
            userId: USER.id,
            csrfToken: 'csrf-token',
            expiresAt: new Date(Date.now() + 3_600_000),
          }
        : null;
    },
    async user(id: string) {
      return id === USER.id ? USER : null;
    },
  } as unknown as IdentityService;
}

function context(pool: unknown, blob: MemoryBlobStore | null): ServerContext {
  return {
    config: loadConfig({ LECTURO_COOKIE_SECURE: 'false' }),
    pool: pool as Pool | null,
    blob,
    secretbox: null,
    identity: fakeIdentity(),
  };
}

interface RequestOptions {
  readonly method?: string;
  readonly body?: unknown;
  readonly cookie?: boolean;
  readonly csrf?: boolean;
}

function request(path: string, options: RequestOptions = {}): Request {
  const method = options.method ?? 'GET';
  const bodyText =
    options.body === undefined
      ? undefined
      : typeof options.body === 'string'
        ? options.body
        : JSON.stringify(options.body);
  const headers: Record<string, string> = {};
  if (bodyText !== undefined) headers['content-type'] = 'application/json';
  if (options.cookie !== false) headers['cookie'] = 'lecturo_session=session-token';
  if (method !== 'GET' && options.csrf !== false) headers['x-csrf-token'] = 'csrf-token';
  return new Request(`${BASE}${path}`, {
    method,
    headers,
    ...(bodyText === undefined ? {} : { body: bodyText }),
  });
}

function fileForm(bytes: Uint8Array, filename: string): FormData {
  const form = new FormData();
  form.set('file', new File([bytes as BlobPart], filename, { type: 'application/octet-stream' }));
  return form;
}

function uploadRequest(
  form: FormData,
  options: { cookie?: boolean; csrf?: boolean } = {},
): Request {
  const headers: Record<string, string> = {};
  if (options.cookie !== false) headers['cookie'] = 'lecturo_session=session-token';
  if (options.csrf !== false) headers['x-csrf-token'] = 'csrf-token';
  return new Request(`${BASE}/api/v1/documents`, { method: 'POST', headers, body: form });
}

async function call(request: Request, ctx: ServerContext): Promise<Response> {
  return handleApi(request, ctx, [...routes]);
}

function callJson(
  path: string,
  ctx: ServerContext,
  options: RequestOptions = {},
): Promise<Response> {
  return call(request(path, options), ctx);
}

interface StoredDocument {
  id: string;
  userId: string;
  title: string;
  format: string;
  locator: string | null;
  byteSize: number;
  blobKey: string;
  source: string | null;
  remoteId: string | null;
  createdAt: Date;
  updatedAt: Date;
}

interface QueryResult {
  readonly rows: Record<string, unknown>[];
  readonly rowCount?: number;
}

class FakeDocumentDb {
  readonly rows: StoredDocument[] = [];
  failOn: string | null = null;
  private sequence = 0;

  async query(text: string, values: unknown[] = []): Promise<QueryResult> {
    if (this.failOn !== null && text.includes(this.failOn)) {
      throw new Error(`${this.failOn} failed`);
    }
    if (text.includes('insert into documents')) {
      const [id, userId, title, format, byteSize, blobKey, source, remoteId] = values as [
        string,
        string,
        string,
        string,
        number,
        string,
        string | null,
        string | null,
      ];
      const now = this.tick();
      const row: StoredDocument = {
        id,
        userId,
        title,
        format,
        locator: null,
        byteSize: Number(byteSize),
        blobKey,
        source,
        remoteId,
        createdAt: now,
        updatedAt: now,
      };
      this.rows.push(row);
      return { rows: [this.toRow(row)], rowCount: 1 };
    }
    if (text.includes('order by updated_at desc')) {
      const [userId, cursorTime, cursorId, limit] = values as [
        string,
        string | null,
        string | null,
        number,
      ];
      let matches = this.rows.filter((row) => row.userId === userId);
      if (cursorTime !== null && cursorId !== null) {
        const cursor = new Date(cursorTime).getTime();
        matches = matches.filter((row) => {
          const stamp = row.updatedAt.getTime();
          return stamp < cursor || (stamp === cursor && row.id < cursorId);
        });
      }
      matches.sort((left, right) => {
        const difference = right.updatedAt.getTime() - left.updatedAt.getTime();
        if (difference !== 0) return difference;
        return left.id < right.id ? 1 : left.id > right.id ? -1 : 0;
      });
      const page = matches.slice(0, limit);
      return {
        rows: page.map((row) => ({
          ...this.toRow(row),
          updated_at_cursor: row.updatedAt.toISOString(),
        })),
        rowCount: page.length,
      };
    }
    if (text.includes('update documents set locator')) {
      const [userId, id, locator] = values as [string, string, string];
      const row = this.rows.find((candidate) => candidate.userId === userId && candidate.id === id);
      if (!row) return { rows: [], rowCount: 0 };
      row.locator = locator;
      row.updatedAt = this.tick();
      return { rows: [], rowCount: 1 };
    }
    if (text.includes('delete from documents')) {
      const [userId, id] = values as [string, string];
      const index = this.rows.findIndex(
        (candidate) => candidate.userId === userId && candidate.id === id,
      );
      if (index < 0) return { rows: [], rowCount: 0 };
      const [row] = this.rows.splice(index, 1);
      return { rows: [{ blob_key: row?.blobKey }], rowCount: 1 };
    }
    if (text.includes('select blob_key, format from documents')) {
      const [userId, id] = values as [string, string];
      const row = this.rows.find((candidate) => candidate.userId === userId && candidate.id === id);
      return row
        ? { rows: [{ blob_key: row.blobKey, format: row.format }], rowCount: 1 }
        : { rows: [], rowCount: 0 };
    }
    if (text.includes('from documents') && text.includes('where user_id = $1 and id = $2')) {
      const [userId, id] = values as [string, string];
      const row = this.rows.find((candidate) => candidate.userId === userId && candidate.id === id);
      return row ? { rows: [this.toRow(row)], rowCount: 1 } : { rows: [], rowCount: 0 };
    }
    if (text.includes('remote_id = any')) {
      const [userId, source, remoteIds] = values as [string, string, string[]];
      const matches = this.rows
        .filter(
          (row) =>
            row.userId === userId &&
            row.source === source &&
            row.remoteId !== null &&
            remoteIds.includes(row.remoteId),
        )
        .map((row) => ({ id: row.id, remote_id: row.remoteId }));
      return { rows: matches, rowCount: matches.length };
    }
    throw new Error(`unexpected SQL in FakeDocumentDb: ${text}`);
  }

  private toRow(row: StoredDocument): Record<string, unknown> {
    return {
      id: row.id,
      title: row.title,
      format: row.format,
      locator: row.locator,
      byte_size: String(row.byteSize),
      source: row.source,
      remote_id: row.remoteId,
      created_at: row.createdAt,
      updated_at: row.updatedAt,
    };
  }

  /** Strictly increasing timestamps so list/position ordering is deterministic. */
  private tick(): Date {
    this.sequence += 1;
    return new Date(Date.UTC(2026, 0, 1, 0, 0, 0) + this.sequence * 1_000);
  }
}

interface DocumentBody {
  id: string;
  title: string;
  format: string;
  locator: string | null;
  byteSize: number | null;
  source: string | null;
  remoteId: string | null;
  createdAt: string;
  updatedAt: string;
}

describe('document routes: auth and configuration', () => {
  it('requires a signed-in user and CSRF on writes', async () => {
    const ctx = context(new FakeDocumentDb(), new MemoryBlobStore());
    const listAnonymous = await callJson('/api/v1/documents', ctx, { cookie: false });
    expect(listAnonymous.status).toBe(401);

    const uploadNoCsrf = await call(uploadRequest(fileForm(PDF, 'book.pdf'), { csrf: false }), ctx);
    expect(uploadNoCsrf.status).toBe(403);

    const importNoCsrf = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 'https://example.test/book.pdf' },
      csrf: false,
    });
    expect(importNoCsrf.status).toBe(403);

    const deleteNoCsrf = await callJson(
      '/api/v1/documents/01900000-0000-7000-8000-000000000099',
      ctx,
      { method: 'DELETE', csrf: false },
    );
    expect(deleteNoCsrf.status).toBe(403);

    const positionNoCsrf = await callJson(
      '/api/v1/documents/01900000-0000-7000-8000-000000000099/position',
      ctx,
      { method: 'PUT', body: { locator: '1' }, csrf: false },
    );
    expect(positionNoCsrf.status).toBe(403);
  });

  it('returns 503 without a database or without blob storage', async () => {
    const noDb = await callJson('/api/v1/documents', context(null, new MemoryBlobStore()));
    expect(noDb.status).toBe(503);
    expect(await noDb.json()).toEqual({
      error: { code: 'internal_error', message: 'The database is not configured.' },
    });

    const noBlob = await callJson('/api/v1/documents', context(new FakeDocumentDb(), null));
    expect(noBlob.status).toBe(503);
    expect(await noBlob.json()).toEqual({
      error: { code: 'internal_error', message: 'Blob storage is not configured.' },
    });
  });
});

describe('document routes: library flow', () => {
  it('uploads PDF and EPUB, lists with cursor pagination, streams, positions and deletes', async () => {
    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const ctx = context(db, blob);

    const pdfResponse = await call(uploadRequest(fileForm(PDF, 'Inference Engineering.pdf')), ctx);
    expect(pdfResponse.status).toBe(201);
    const pdf = (await pdfResponse.json()) as DocumentBody;
    expect(pdf).toMatchObject({
      title: 'Inference Engineering',
      format: 'pdf',
      locator: null,
      byteSize: PDF.byteLength,
      source: null,
      remoteId: null,
    });
    expect(isUuidV7(pdf.id)).toBe(true);
    expect(new Date(pdf.createdAt).toISOString()).toBe(pdf.createdAt);

    const pdfKey = `documents/${USER.id}/${pdf.id}.pdf`;
    expect(blob.keys()).toContain(pdfKey);
    const storedPdf = await blob.get(pdfKey);
    expect(storedPdf.contentType).toBe('application/pdf');
    expect([...(storedPdf.body as Uint8Array)]).toEqual([...PDF]);

    const epubResponse = await call(uploadRequest(fileForm(EPUB, 'meditations.epub')), ctx);
    expect(epubResponse.status).toBe(201);
    const epub = (await epubResponse.json()) as DocumentBody;
    expect(epub.format).toBe('epub');
    expect(epub.title).toBe('meditations');
    expect(blob.keys()).toContain(`documents/${USER.id}/${epub.id}.epub`);

    // list: newest first
    const listResponse = await callJson('/api/v1/documents', ctx);
    expect(listResponse.status).toBe(200);
    const list = (await listResponse.json()) as {
      items: DocumentBody[];
      nextCursor: string | null;
    };
    expect(list.items.map((item) => item.id)).toEqual([epub.id, pdf.id]);
    expect(list.nextCursor).toBeNull();
    expect(list.items[1]?.byteSize).toBe(PDF.byteLength);
    expect(list.items[0]).not.toHaveProperty('blobKey');

    // pagination: two pages of one
    const firstPageResponse = await callJson('/api/v1/documents?limit=1', ctx);
    const firstPage = (await firstPageResponse.json()) as {
      items: DocumentBody[];
      nextCursor: string | null;
    };
    expect(firstPage.items.map((item) => item.id)).toEqual([epub.id]);
    expect(typeof firstPage.nextCursor).toBe('string');
    const secondPageResponse = await callJson(
      `/api/v1/documents?limit=1&cursor=${encodeURIComponent(firstPage.nextCursor ?? '')}`,
      ctx,
    );
    const secondPage = (await secondPageResponse.json()) as {
      items: DocumentBody[];
      nextCursor: string | null;
    };
    expect(secondPage.items.map((item) => item.id)).toEqual([pdf.id]);
    expect(secondPage.nextCursor).toBeNull();

    // an unparsable limit falls back to 50
    const fallback = await callJson('/api/v1/documents?limit=abc', ctx);
    expect(((await fallback.json()) as { items: DocumentBody[] }).items).toHaveLength(2);

    // get and file
    const getResponse = await callJson(`/api/v1/documents/${pdf.id}`, ctx);
    expect(getResponse.status).toBe(200);
    expect((await getResponse.json()) as DocumentBody).toMatchObject({
      id: pdf.id,
      title: 'Inference Engineering',
    });

    const fileResponse = await callJson(`/api/v1/documents/${pdf.id}/file`, ctx);
    expect(fileResponse.status).toBe(200);
    expect(fileResponse.headers.get('content-type')).toBe('application/pdf');
    expect(fileResponse.headers.get('cache-control')).toBe('private, max-age=0, must-revalidate');
    expect(new Uint8Array(await fileResponse.arrayBuffer())).toEqual(PDF);

    // position
    const before = (await (
      await callJson(`/api/v1/documents/${pdf.id}`, ctx)
    ).json()) as DocumentBody;
    const position = await callJson(`/api/v1/documents/${pdf.id}/position`, ctx, {
      method: 'PUT',
      body: { locator: '15' },
    });
    expect(position.status).toBe(204);
    const after = (await (
      await callJson(`/api/v1/documents/${pdf.id}`, ctx)
    ).json()) as DocumentBody;
    expect(after.locator).toBe('15');
    expect(new Date(after.updatedAt).getTime()).toBeGreaterThan(
      new Date(before.updatedAt).getTime(),
    );

    // delete removes row and blob
    const deleted = await callJson(`/api/v1/documents/${pdf.id}`, ctx, { method: 'DELETE' });
    expect(deleted.status).toBe(204);
    expect(blob.has(pdfKey)).toBe(false);
    const afterDelete = await callJson(`/api/v1/documents/${pdf.id}`, ctx);
    expect(afterDelete.status).toBe(404);
    expect(await afterDelete.json()).toEqual({
      error: { code: 'not_found', message: 'That document does not exist.' },
    });
    const deleteAgain = await callJson(`/api/v1/documents/${pdf.id}`, ctx, { method: 'DELETE' });
    expect(deleteAgain.status).toBe(404);
  });

  it('refuses a non-book upload by name and stores nothing', async () => {
    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const ctx = context(db, blob);

    const response = await call(
      uploadRequest(
        fileForm(new TextEncoder().encode('<!doctype html><html></html>'), 'download.html'),
      ),
      ctx,
    );
    expect(response.status).toBe(415);
    expect(await response.json()).toEqual({
      error: {
        code: 'not_a_book',
        message: 'download is not a book — only PDF and EPUB are supported.',
      },
    });
    expect(blob.keys()).toEqual([]);
    expect(db.rows).toEqual([]);
  });

  it('requires the file field and validates JSON bodies', async () => {
    const ctx = context(new FakeDocumentDb(), new MemoryBlobStore());

    const form = new FormData();
    form.set('other', 'value');
    const missing = await call(uploadRequest(form), ctx);
    expect(missing.status).toBe(400);
    expect(await missing.json()).toEqual({
      error: { code: 'invalid_payload', message: 'Attach a file under the `file` field.' },
    });

    const badJson = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: '{bad',
    });
    expect(badJson.status).toBe(400);
    expect(await badJson.json()).toEqual({
      error: { code: 'invalid_payload', message: 'The request body is not valid JSON.' },
    });

    const badPosition = await callJson(
      '/api/v1/documents/01900000-0000-7000-8000-000000000099/position',
      ctx,
      {
        method: 'PUT',
        body: { locator: 5 },
      },
    );
    expect(badPosition.status).toBe(400);

    const missingPosition = await callJson(
      '/api/v1/documents/01900000-0000-7000-8000-000000000099/position',
      ctx,
      { method: 'PUT', body: { locator: '1' } },
    );
    expect(missingPosition.status).toBe(404);
  });
});

describe('document routes: import-url', () => {
  function stubFetch(handler: (url: string) => Response | Promise<Response>): void {
    vi.stubGlobal('fetch', async (input: RequestInfo | URL) => {
      const url =
        typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      return handler(url);
    });
  }

  function pdfResponse(filename?: string): Response {
    return new Response(PDF, {
      status: 200,
      headers: filename ? { 'content-disposition': `attachment; filename="${filename}"` } : {},
    });
  }

  it('downloads a PDF and names it from Content-Disposition', async () => {
    stubFetch(() => pdfResponse('Inference Engineering.pdf'));
    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const ctx = context(db, blob);

    const response = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 'https://books.example.test/download?id=1' },
    });
    expect(response.status).toBe(201);
    const doc = (await response.json()) as DocumentBody;
    expect(doc.title).toBe('Inference Engineering');
    expect(doc.format).toBe('pdf');
    expect(blob.has(`documents/${USER.id}/${doc.id}.pdf`)).toBe(true);
  });

  it('follows a meta-refresh download page and titles from the final URL', async () => {
    stubFetch((url) => {
      if (url === 'https://books.example.test/page') {
        return new Response(
          '<!doctype html><meta http-equiv="refresh" content="0; url=/files/real.pdf">',
          { status: 200, headers: { 'content-type': 'text/html' } },
        );
      }
      if (url === 'https://books.example.test/files/real.pdf') return pdfResponse();
      return new Response('not found', { status: 404 });
    });
    const ctx = context(new FakeDocumentDb(), new MemoryBlobStore());
    const response = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 'https://books.example.test/page' },
    });
    expect(response.status).toBe(201);
    expect(((await response.json()) as DocumentBody).title).toBe('real');
  });

  it('refuses a page with no book link by name', async () => {
    stubFetch(
      () =>
        new Response('<!doctype html><p>Nothing to see</p>', {
          status: 200,
          headers: { 'content-type': 'text/html' },
        }),
    );
    const ctx = context(new FakeDocumentDb(), new MemoryBlobStore());
    const response = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 'https://books.example.test/page' },
    });
    expect(response.status).toBe(415);
    expect(await response.json()).toEqual({
      error: {
        code: 'not_a_book',
        message: 'page is not a book — only PDF and EPUB are supported.',
      },
    });
  });

  it('validates the URL and maps upstream failures to 502', async () => {
    const ctx = context(new FakeDocumentDb(), new MemoryBlobStore());

    for (const url of ['not a url', 'ftp://example.test/book.pdf', '']) {
      const invalid = await callJson('/api/v1/documents/import-url', ctx, {
        method: 'POST',
        body: { url },
      });
      expect(invalid.status, JSON.stringify(url)).toBe(422);
      expect(await invalid.json()).toEqual({
        error: { code: 'invalid_payload', message: 'Enter a valid http(s) URL.' },
      });
    }

    const wrongType = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 5 },
    });
    expect(wrongType.status).toBe(400);

    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    stubFetch(() => new Response('missing', { status: 404 }));
    const upstream = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 'https://books.example.test/book.pdf' },
    });
    expect(upstream.status).toBe(502);
    expect(await upstream.json()).toEqual({
      error: { code: 'upstream_failed', message: 'Could not download that URL.' },
    });

    stubFetch(() => {
      throw new TypeError('network down');
    });
    const failed = await callJson('/api/v1/documents/import-url', ctx, {
      method: 'POST',
      body: { url: 'https://books.example.test/book.pdf' },
    });
    expect(failed.status).toBe(502);
    errorSpy.mockRestore();
  });
});

describe('document routes: failure mapping', () => {
  it('maps list, get, file, position, delete, upload and import failures to API errors', async () => {
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);

    const db = new FakeDocumentDb();
    const blob = new MemoryBlobStore();
    const ctx = context(db, blob);
    const upload = await call(uploadRequest(fileForm(PDF, 'Book.pdf')), ctx);
    const doc = (await upload.json()) as DocumentBody;
    const fileKey = `documents/${USER.id}/${doc.id}.pdf`;

    db.failOn = 'insert into documents';
    const uploadFail = await call(uploadRequest(fileForm(PDF, 'Other.pdf')), ctx);
    expect(uploadFail.status).toBe(500);
    expect(await uploadFail.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not store the document.' },
    });
    expect(blob.has(fileKey)).toBe(true);
    expect(blob.keys()).toHaveLength(1);
    db.failOn = null;

    db.failOn = 'order by updated_at desc';
    const listFail = await callJson('/api/v1/documents', ctx);
    expect(listFail.status).toBe(500);
    expect(await listFail.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not list documents.' },
    });
    db.failOn = null;

    db.failOn = 'where user_id = $1 and id = $2';
    const getFail = await callJson(`/api/v1/documents/${doc.id}`, ctx);
    expect(getFail.status).toBe(500);
    expect(await getFail.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not load the document.' },
    });
    db.failOn = null;

    // a row whose blob is gone is a 502
    const orphanDb = new FakeDocumentDb();
    orphanDb.rows.push({
      id: '01900000-0000-7000-8000-000000000077',
      userId: USER.id,
      title: 'Orphan',
      format: 'pdf',
      locator: null,
      byteSize: 4,
      blobKey: 'documents/missing/orphan.pdf',
      source: null,
      remoteId: null,
      createdAt: new Date(),
      updatedAt: new Date(),
    });
    const orphanFile = await callJson(
      '/api/v1/documents/01900000-0000-7000-8000-000000000077/file',
      context(orphanDb, new MemoryBlobStore()),
    );
    expect(orphanFile.status).toBe(502);
    expect(await orphanFile.json()).toEqual({
      error: { code: 'upstream_failed', message: "Could not read the document's file." },
    });

    db.failOn = 'update documents set locator';
    const positionFail = await callJson(`/api/v1/documents/${doc.id}/position`, ctx, {
      method: 'PUT',
      body: { locator: '2' },
    });
    expect(positionFail.status).toBe(500);
    expect(await positionFail.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not save the position.' },
    });
    db.failOn = null;

    db.failOn = 'delete from documents';
    const deleteFail = await callJson(`/api/v1/documents/${doc.id}`, ctx, { method: 'DELETE' });
    expect(deleteFail.status).toBe(500);
    expect(await deleteFail.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not delete the document.' },
    });
    db.failOn = null;
    errorSpy.mockRestore();
  });
});
