// @vitest-environment node
/**
 * Opt-in integration tests against a throwaway Postgres (18+, for uuidv7()):
 *
 *   TEST_DATABASE_URL="postgres://postgres:postgres@localhost:55441/lecturo?sslmode=disable" \
 *     pnpm exec vitest run src/server/documents/integration.test.ts
 *
 * Blob storage is the in-memory adapter, so no S3 endpoint is needed.
 */
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Pool } from 'pg';
import { hexToBytes, readFixtureFile } from '../../test/fixtures';
import { handleApi } from '../api/index';
import { routes as documentRoutes } from '../api/documents';
import { routes as imageRoutes } from '../api/images';
import { routes as promptRoutes } from '../api/prompts';
import type { ApiRoute, ServerContext } from '../api/types';
import { MemoryBlobStore } from '../blob';
import { loadConfig } from '../config';
import { createPool } from '../db';
import type { IdentityService } from '../identity/service';
import { migrate } from '../migrate';
import { isUuidV7 } from '../../domain/uuidv7';

const databaseUrl = process.env['TEST_DATABASE_URL'];
const describeDb = databaseUrl ? describe : describe.skip;
const BASE = 'http://localhost';
const PDF = new TextEncoder().encode('%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n');
const EPUB = readFixtureFile('files/minimal.epub');
const PNG = new Uint8Array([
  0x89,
  0x50,
  0x4e,
  0x47,
  0x0d,
  0x0a,
  0x1a,
  0x0a,
  ...new Array<number>(32).fill(0),
]);

let pool: Pool;
let userId = '';
let userEmail = '';
let userCreatedAt = '';
let blob: MemoryBlobStore;

function context(): ServerContext {
  const identity = {
    async session(token: string) {
      return token === 'session-token'
        ? {
            userId,
            csrfToken: 'csrf-token',
            expiresAt: new Date(Date.now() + 3_600_000),
          }
        : null;
    },
    async user(id: string) {
      return id === userId ? { id: userId, email: userEmail, createdAt: userCreatedAt } : null;
    },
  } as unknown as IdentityService;
  return {
    config: loadConfig({ LECTURO_COOKIE_SECURE: 'false' }),
    pool,
    blob,
    secretbox: null,
    identity,
  };
}

function headers(method: string, json = false): Record<string, string> {
  const out: Record<string, string> = { cookie: 'lecturo_session=session-token' };
  if (method !== 'GET' && method !== 'HEAD') out['x-csrf-token'] = 'csrf-token';
  if (json) out['content-type'] = 'application/json';
  return out;
}

function jsonRequest(method: string, path: string, body?: unknown): Request {
  return new Request(`${BASE}${path}`, {
    method,
    headers: headers(method, body !== undefined),
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

function imageRequest(bytes: Uint8Array, filename: string): Request {
  const form = new FormData();
  form.set('file', new File([bytes as BlobPart], filename, { type: 'image/png' }));
  return new Request(`${BASE}/api/v1/images`, {
    method: 'POST',
    headers: headers('POST'),
    body: form,
  });
}

const allRoutes: ApiRoute[] = [...documentRoutes, ...imageRoutes, ...promptRoutes];

async function call(request: Request, ctx = context()): Promise<Response> {
  return handleApi(request, ctx, allRoutes);
}

function pdfForm(): FormData {
  const form = new FormData();
  form.set('file', new File([PDF as BlobPart], 'Inference Engineering.pdf'));
  return form;
}

function uploadPdfRequest(form: FormData = pdfForm()): Request {
  return new Request(`${BASE}/api/v1/documents`, {
    method: 'POST',
    headers: headers('POST'),
    body: form,
  });
}

describeDb('content endpoints against Postgres', () => {
  beforeAll(async () => {
    if (!databaseUrl) return;
    pool = createPool(databaseUrl);
    await migrate(pool);
    await pool.query('truncate users cascade');
    const result = await pool.query(
      `insert into users (email, password_hash) values ($1, $2)
       returning id::text, email, created_at`,
      ['content-test@example.com', 'not-a-real-hash'],
    );
    const row = result.rows[0] as Record<string, unknown>;
    userId = String(row['id']);
    userEmail = String(row['email']);
    userCreatedAt = new Date(row['created_at'] as string | Date).toISOString();
  });

  afterAll(async () => {
    if (!databaseUrl) return;
    await pool.query('truncate users cascade').catch(() => undefined);
    await pool.end();
  });

  beforeEach(async () => {
    blob = new MemoryBlobStore();
    await pool.query('delete from documents');
    await pool.query('delete from saved_prompts');
    await pool.query('delete from images');
  });

  it('uploads, paginates with a microsecond cursor, streams, positions and deletes documents', async () => {
    const pdfResponse = await call(uploadPdfRequest());
    expect(pdfResponse.status).toBe(201);
    const pdf = (await pdfResponse.json()) as { id: string; title: string; format: string };
    expect(pdf).toMatchObject({ title: 'Inference Engineering', format: 'pdf' });
    expect(isUuidV7(pdf.id)).toBe(true);

    const epubForm = new FormData();
    epubForm.set('file', new File([EPUB as BlobPart], 'meditations.epub'));
    const epubResponse = await call(
      new Request(`${BASE}/api/v1/documents`, {
        method: 'POST',
        headers: headers('POST'),
        body: epubForm,
      }),
    );
    expect(epubResponse.status).toBe(201);
    const epub = (await epubResponse.json()) as { id: string; format: string };
    expect(epub.format).toBe('epub');

    // Pin timestamps so the cursor carries microseconds and ordering is exact.
    await pool.query('update documents set updated_at = $2 where id = $1', [
      pdf.id,
      '2026-01-01T00:00:00.123456Z',
    ]);
    await pool.query('update documents set updated_at = $2 where id = $1', [
      epub.id,
      '2026-01-02T03:04:05.654321Z',
    ]);

    const pdfRow = await pool.query(
      'select blob_key, format from documents where id = $1 and user_id = $2',
      [pdf.id, userId],
    );
    expect(pdfRow.rows[0]).toEqual({
      blob_key: `documents/${userId}/${pdf.id}.pdf`,
      format: 'pdf',
    });
    expect(blob.has(`documents/${userId}/${pdf.id}.pdf`)).toBe(true);
    expect(blob.has(`documents/${userId}/${epub.id}.epub`)).toBe(true);

    const firstPage = (await (
      await call(jsonRequest('GET', '/api/v1/documents?limit=1'))
    ).json()) as {
      items: Array<{ id: string }>;
      nextCursor: string | null;
    };
    expect(firstPage.items.map((item) => item.id)).toEqual([epub.id]);
    expect(firstPage.nextCursor).not.toBeNull();
    const decoded = Buffer.from(firstPage.nextCursor ?? '', 'base64url').toString('utf8');
    expect(decoded).toBe(`2026-01-02T03:04:05.654321Z|${epub.id}`);

    const secondPage = (await (
      await call(
        jsonRequest(
          'GET',
          `/api/v1/documents?limit=1&cursor=${encodeURIComponent(firstPage.nextCursor ?? '')}`,
        ),
      )
    ).json()) as { items: Array<{ id: string }>; nextCursor: string | null };
    expect(secondPage.items.map((item) => item.id)).toEqual([pdf.id]);
    expect(secondPage.nextCursor).toBeNull();

    const file = await call(jsonRequest('GET', `/api/v1/documents/${pdf.id}/file`));
    expect(file.status).toBe(200);
    expect(file.headers.get('content-type')).toBe('application/pdf');
    expect(new Uint8Array(await file.arrayBuffer())).toEqual(PDF);

    const position = await call(
      jsonRequest('PUT', `/api/v1/documents/${pdf.id}/position`, { locator: '15' }),
    );
    expect(position.status).toBe(204);
    const loaded = (await (
      await call(jsonRequest('GET', `/api/v1/documents/${pdf.id}`))
    ).json()) as { locator: string | null; byteSize: number | null };
    expect(loaded.locator).toBe('15');
    expect(loaded.byteSize).toBe(PDF.byteLength);

    const deleted = await call(jsonRequest('DELETE', `/api/v1/documents/${pdf.id}`));
    expect(deleted.status).toBe(204);
    expect(blob.has(`documents/${userId}/${pdf.id}.pdf`)).toBe(false);
    expect((await call(jsonRequest('GET', `/api/v1/documents/${pdf.id}`))).status).toBe(404);
  });

  it('imports a document by URL and reports upstream failures', async () => {
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const fetchStub = vi.fn(async (input: RequestInfo | URL) => {
      const url =
        typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      if (url === 'https://books.example.test/page') {
        return new Response(
          '<!doctype html><meta http-equiv="refresh" content="0; url=/real.pdf">',
          { status: 200 },
        );
      }
      if (url === 'https://books.example.test/real.pdf') {
        return new Response(PDF, { status: 200 });
      }
      return new Response('missing', { status: 404 });
    });
    vi.stubGlobal('fetch', fetchStub);

    const response = await call(
      jsonRequest('POST', '/api/v1/documents/import-url', {
        url: 'https://books.example.test/page',
      }),
    );
    expect(response.status).toBe(201);
    const doc = (await response.json()) as { id: string; title: string };
    expect(doc.title).toBe('real');
    expect(blob.has(`documents/${userId}/${doc.id}.pdf`)).toBe(true);

    const upstream = await call(
      jsonRequest('POST', '/api/v1/documents/import-url', {
        url: 'https://books.example.test/missing.pdf',
      }),
    );
    expect(upstream.status).toBe(502);
    errorSpy.mockRestore();
  });

  it('stores, updates and caps saved prompts', async () => {
    const created: string[] = [];
    for (let index = 0; index < 12; index += 1) {
      const response = await call(
        jsonRequest('POST', '/api/v1/prompts', {
          title: `Prompt ${index}`,
          body: `Body ${index}`,
        }),
      );
      expect(response.status).toBe(201);
      created.push(((await response.json()) as { id: string }).id);
    }
    const capped = await call(
      jsonRequest('POST', '/api/v1/prompts', { title: 'One more', body: 'Body' }),
    );
    expect(capped.status).toBe(409);
    expect(await capped.json()).toEqual({
      error: {
        code: 'prompt_cap_reached',
        message: 'You can keep at most twelve saved prompts.',
      },
    });

    const list = (await (await call(jsonRequest('GET', '/api/v1/prompts'))).json()) as {
      items: Array<{ id: string; title: string }>;
    };
    expect(list.items.map((item) => item.id)).toEqual(created);

    const updated = await call(
      jsonRequest('PUT', `/api/v1/prompts/${created[0]}`, { title: 'Renamed' }),
    );
    expect(updated.status).toBe(200);
    expect(await updated.json()).toEqual({
      id: created[0],
      title: 'Renamed',
      body: 'Body 0',
    });

    const deleted = await call(jsonRequest('DELETE', `/api/v1/prompts/${created[0]}`));
    expect(deleted.status).toBe(204);
    expect((await call(jsonRequest('DELETE', `/api/v1/prompts/${created[0]}`))).status).toBe(404);
  });

  it('stores and streams images with exact blob keys', async () => {
    const response = await call(imageRequest(PNG, 'crop.png'));
    expect(response.status).toBe(201);
    const image = (await response.json()) as {
      id: string;
      contentType: string;
      byteSize: number;
    };
    expect(image).toMatchObject({ contentType: 'image/png', byteSize: PNG.byteLength });
    expect(blob.has(`images/${userId}/${image.id}.png`)).toBe(true);

    const row = await pool.query(
      'select blob_key, content_type, byte_size from images where id = $1 and user_id = $2',
      [image.id, userId],
    );
    expect(row.rows[0]).toEqual({
      blob_key: `images/${userId}/${image.id}.png`,
      content_type: 'image/png',
      byte_size: String(PNG.byteLength),
    });

    const fetched = await call(jsonRequest('GET', `/api/v1/images/${image.id}`));
    expect(fetched.status).toBe(200);
    expect(fetched.headers.get('content-type')).toBe('image/png');
    expect(fetched.headers.get('cache-control')).toBe('private, max-age=3600');
    expect(new Uint8Array(await fetched.arrayBuffer())).toEqual(PNG);

    const notImage = await call(imageRequest(hexToBytes('68656c6c6f'), 'crop.png'));
    expect(notImage.status).toBe(415);
  });
});
