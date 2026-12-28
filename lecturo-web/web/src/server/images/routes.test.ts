// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import type { Pool } from 'pg';
import { handleApi } from '../api/index';
import { routes } from '../api/images';
import type { ServerContext } from '../api/types';
import { MemoryBlobStore } from '../blob';
import { loadConfig } from '../config';
import type { IdentityService } from '../identity/service';
import { isUuidV7 } from '../../domain/uuidv7';

const USER = {
  id: '01900000-0000-7000-8000-000000000001',
  email: 'reader@example.com',
  createdAt: '2026-01-01T00:00:00.000Z',
};
const BASE = 'http://localhost';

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

const PNG = new Uint8Array([
  0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0, 1, 2, 3, 4,
]);

function uploadRequest(
  form: FormData | Uint8Array,
  options: { cookie?: boolean; csrf?: boolean } = {},
): Request {
  const headers: Record<string, string> = {};
  if (options.cookie !== false) headers['cookie'] = 'lecturo_session=session-token';
  if (options.csrf !== false) headers['x-csrf-token'] = 'csrf-token';
  if (form instanceof FormData) {
    return new Request(`${BASE}/api/v1/images`, { method: 'POST', headers, body: form });
  }
  return new Request(`${BASE}/api/v1/images`, { method: 'POST', headers, body: form as BodyInit });
}

function pngForm(bytes: Uint8Array = PNG, filename = 'crop.png'): FormData {
  const form = new FormData();
  form.set('file', new File([bytes as BlobPart], filename, { type: 'image/png' }));
  return form;
}

function getRequest(id: string, options: { cookie?: boolean } = {}): Request {
  const headers: Record<string, string> = {};
  if (options.cookie !== false) headers['cookie'] = 'lecturo_session=session-token';
  return new Request(`${BASE}/api/v1/images/${id}`, { headers });
}

async function callImages(request: Request, ctx: ServerContext): Promise<Response> {
  return handleApi(request, ctx, [...routes]);
}

interface StoredImage {
  id: string;
  userId: string;
  contentType: string;
  byteSize: number;
  blobKey: string;
  createdAt: Date;
}

class FakeImageDb {
  readonly rows: StoredImage[] = [];
  failOnInsert: Error | null = null;

  async query(text: string, values: unknown[] = []) {
    if (text.includes('insert into images')) {
      if (this.failOnInsert) throw this.failOnInsert;
      const [id, userId, contentType, byteSize, blobKey] = values as [
        string,
        string,
        string,
        number,
        string,
      ];
      const row: StoredImage = {
        id,
        userId,
        contentType,
        byteSize: Number(byteSize),
        blobKey,
        createdAt: new Date('2026-02-03T04:05:06.789Z'),
      };
      this.rows.push(row);
      return {
        rows: [
          {
            id: row.id,
            content_type: row.contentType,
            byte_size: String(row.byteSize),
            created_at: row.createdAt,
          },
        ],
        rowCount: 1,
      };
    }
    if (text.includes('select blob_key, content_type from images')) {
      const [userId, id] = values as [string, string];
      const row = this.rows.find((candidate) => candidate.userId === userId && candidate.id === id);
      return row
        ? { rows: [{ blob_key: row.blobKey, content_type: row.contentType }], rowCount: 1 }
        : { rows: [], rowCount: 0 };
    }
    throw new Error(`unexpected SQL in FakeImageDb: ${text}`);
  }
}

describe('image routes: auth and configuration', () => {
  it('requires a signed-in user and CSRF on upload', async () => {
    const ctx = context(new FakeImageDb(), new MemoryBlobStore());
    const anonymous = await callImages(uploadRequest(pngForm(), { cookie: false }), ctx);
    expect(anonymous.status).toBe(401);

    const noCsrf = await callImages(uploadRequest(pngForm(), { csrf: false }), ctx);
    expect(noCsrf.status).toBe(403);
    expect(await noCsrf.json()).toEqual({
      error: { code: 'csrf_failed', message: 'The CSRF token is missing or invalid.' },
    });

    const getAnonymous = await callImages(getRequest('x', { cookie: false }), ctx);
    expect(getAnonymous.status).toBe(401);
  });

  it('returns 503 without a database and 503 without blob storage', async () => {
    const noDb = await callImages(uploadRequest(pngForm()), context(null, new MemoryBlobStore()));
    expect(noDb.status).toBe(503);
    expect(await noDb.json()).toEqual({
      error: { code: 'internal_error', message: 'The database is not configured.' },
    });

    const noBlob = await callImages(uploadRequest(pngForm()), context(new FakeImageDb(), null));
    expect(noBlob.status).toBe(503);
    expect(await noBlob.json()).toEqual({
      error: { code: 'internal_error', message: 'Blob storage is not configured.' },
    });
  });
});

describe('image routes: flow', () => {
  it('uploads, sniffs, stores and streams back an image', async () => {
    const db = new FakeImageDb();
    const blob = new MemoryBlobStore();
    const ctx = context(db, blob);

    const upload = await callImages(uploadRequest(pngForm()), ctx);
    expect(upload.status).toBe(201);
    const created = (await upload.json()) as {
      id: string;
      contentType: string;
      byteSize: number;
      createdAt: string;
    };
    expect(created.contentType).toBe('image/png');
    expect(created.byteSize).toBe(PNG.byteLength);
    expect(created.createdAt).toBe('2026-02-03T04:05:06.789Z');
    expect(isUuidV7(created.id)).toBe(true);

    const key = `images/${USER.id}/${created.id}.png`;
    expect(blob.keys()).toEqual([key]);
    expect(blob.has(key)).toBe(true);
    const stored = await blob.get(key);
    expect(stored.contentType).toBe('image/png');
    expect([...(stored.body as Uint8Array)]).toEqual([...PNG]);

    const fetched = await callImages(getRequest(created.id), ctx);
    expect(fetched.status).toBe(200);
    expect(fetched.headers.get('content-type')).toBe('image/png');
    expect(fetched.headers.get('cache-control')).toBe('private, max-age=3600');
    expect(new Uint8Array(await fetched.arrayBuffer())).toEqual(PNG);
  });

  it('refuses bytes that are not an image without storing anything', async () => {
    const db = new FakeImageDb();
    const blob = new MemoryBlobStore();
    const ctx = context(db, blob);

    const form = new FormData();
    form.set('file', new File(['just some text'], 'crop.png', { type: 'image/png' }));
    const response = await callImages(uploadRequest(form), ctx);
    expect(response.status).toBe(415);
    expect(await response.json()).toEqual({
      error: {
        code: 'not_an_image',
        message: 'Only PNG, JPEG, GIF and WEBP images are supported.',
      },
    });
    expect(blob.keys()).toEqual([]);
    expect(db.rows).toEqual([]);
  });

  it('requires a file field and reports 404 for missing images', async () => {
    const ctx = context(new FakeImageDb(), new MemoryBlobStore());

    const form = new FormData();
    form.set('note', 'hello');
    const missing = await callImages(uploadRequest(form), ctx);
    expect(missing.status).toBe(400);
    expect(await missing.json()).toEqual({
      error: { code: 'invalid_payload', message: 'Attach an image under the `file` field.' },
    });

    const notFound = await callImages(getRequest('01900000-0000-7000-8000-000000000099'), ctx);
    expect(notFound.status).toBe(404);
    expect(await notFound.json()).toEqual({
      error: { code: 'not_found', message: 'That image does not exist.' },
    });
  });

  it('maps a missing blob to 502 upstream_failed', async () => {
    const db = new FakeImageDb();
    db.rows.push({
      id: '01900000-0000-7000-8000-000000000010',
      userId: USER.id,
      contentType: 'image/png',
      byteSize: 4,
      blobKey: 'images/missing/key.png',
      createdAt: new Date(),
    });
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const response = await callImages(
      getRequest('01900000-0000-7000-8000-000000000010'),
      context(db, new MemoryBlobStore()),
    );
    expect(response.status).toBe(502);
    expect(await response.json()).toEqual({
      error: { code: 'upstream_failed', message: 'Could not read the image.' },
    });
    errorSpy.mockRestore();
  });

  it('removes the uploaded blob when the row insert fails', async () => {
    const db = new FakeImageDb();
    db.failOnInsert = new Error('insert failed');
    const blob = new MemoryBlobStore();
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const response = await callImages(uploadRequest(pngForm()), context(db, blob));
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not store the image.' },
    });
    expect(blob.keys()).toEqual([]);
    errorSpy.mockRestore();
  });
});
