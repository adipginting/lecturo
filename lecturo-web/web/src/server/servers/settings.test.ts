// @vitest-environment node
import type { Pool } from 'pg';
import { describe, expect, it } from 'vitest';
import { loadConfig } from '../config';
import { Secretbox } from '../secretbox';
import { routes } from '../api/servers';
import { HttpError } from '../api/http';
import type { RequestContext, ServerContext } from '../api/types';
import { PgServerSettingsRepository, type Queryable } from './store';
import { EncryptionUnavailableError } from './types';

interface StoredRow {
  calibre_url: string | null;
  calibre_user: string | null;
  calibre_password_enc: Buffer | null;
  zotero_user_id: string | null;
  zotero_api_key_enc: Buffer | null;
}

class FakeServerSettingsDb implements Queryable {
  row: StoredRow | null = null;
  readonly calls: { text: string; values: unknown[] }[] = [];

  async query(text: string, values: unknown[] = []): Promise<{ rows: Record<string, unknown>[] }> {
    this.calls.push({ text, values });
    if (text.includes('insert into server_settings')) {
      const [userId, calibreUrl, calibreUser, calibrePasswordEnc, zoteroUserId, zoteroApiKeyEnc] =
        values;
      this.row = {
        calibre_url: (calibreUrl as string | null) ?? null,
        calibre_user: (calibreUser as string | null) ?? null,
        calibre_password_enc: (calibrePasswordEnc as Buffer | null) ?? null,
        zotero_user_id: (zoteroUserId as string | null) ?? null,
        zotero_api_key_enc: (zoteroApiKeyEnc as Buffer | null) ?? null,
      };
      this.lastUserId = String(userId);
      return { rows: [] };
    }
    if (text.includes('has_calibre_password')) {
      if (!this.row) return { rows: [] };
      return {
        rows: [
          {
            calibre_url: this.row.calibre_url,
            calibre_user: this.row.calibre_user,
            has_calibre_password: this.row.calibre_password_enc !== null,
            zotero_user_id: this.row.zotero_user_id,
            has_zotero_key: this.row.zotero_api_key_enc !== null,
          },
        ],
      };
    }
    if (!this.row) return { rows: [] };
    return { rows: [{ ...this.row }] };
  }

  lastUserId = '';
}

const key = new Uint8Array(32).fill(7);

function newBox(): Secretbox {
  return new Secretbox(key);
}

describe('PgServerSettingsRepository', () => {
  it('returns empty settings when no row exists', async () => {
    const db = new FakeServerSettingsDb();
    const repo = new PgServerSettingsRepository(db, newBox());
    await expect(repo.get('u1')).resolves.toEqual({
      calibreUrl: '',
      calibreUser: '',
      hasCalibrePassword: false,
      zoteroUserId: '',
      hasZoteroKey: false,
    });
    await expect(repo.credentials('u1')).resolves.toEqual({
      calibreUrl: '',
      calibreUser: '',
      calibrePassword: '',
      zoteroUserId: '',
      zoteroApiKey: '',
    });
  });

  it('seals secrets at rest and decrypts them only for credentials', async () => {
    const db = new FakeServerSettingsDb();
    const box = newBox();
    const repo = new PgServerSettingsRepository(db, box);

    const saved = await repo.save('u1', {
      calibreUrl: 'http://calibre:8080/',
      calibreUser: 'reader',
      calibrePassword: 'secret',
      zoteroUserId: '42',
      zoteroApiKey: 'api-key',
    });
    expect(saved).toEqual({
      calibreUrl: 'http://calibre:8080/',
      calibreUser: 'reader',
      hasCalibrePassword: true,
      zoteroUserId: '42',
      hasZoteroKey: true,
    });
    expect(db.lastUserId).toBe('u1');

    const stored = db.row!;
    expect(stored.calibre_password_enc).toBeInstanceOf(Buffer);
    expect(stored.calibre_password_enc!.equals(Buffer.from('secret'))).toBe(false);
    expect(stored.zotero_api_key_enc!.equals(Buffer.from('api-key'))).toBe(false);
    expect(box.open(stored.calibre_password_enc!).toString('utf8')).toBe('secret');
    expect(box.open(stored.zotero_api_key_enc!).toString('utf8')).toBe('api-key');

    await expect(repo.credentials('u1')).resolves.toEqual({
      calibreUrl: 'http://calibre:8080/',
      calibreUser: 'reader',
      calibrePassword: 'secret',
      zoteroUserId: '42',
      zoteroApiKey: 'api-key',
    });
  });

  it('applies partial updates and clears fields with an empty string', async () => {
    const db = new FakeServerSettingsDb();
    const repo = new PgServerSettingsRepository(db, newBox());
    await repo.save('u1', {
      calibreUrl: 'http://calibre',
      calibreUser: 'reader',
      calibrePassword: 'secret',
      zoteroUserId: '42',
      zoteroApiKey: 'key',
    });

    const partial = await repo.save('u1', { calibreUser: 'other' });
    expect(partial).toMatchObject({
      calibreUrl: 'http://calibre',
      calibreUser: 'other',
      hasCalibrePassword: true,
      zoteroUserId: '42',
      hasZoteroKey: true,
    });

    const cleared = await repo.save('u1', {
      calibreUrl: '',
      calibrePassword: '',
    });
    expect(cleared).toEqual({
      calibreUrl: '',
      calibreUser: 'other',
      hasCalibrePassword: false,
      zoteroUserId: '42',
      hasZoteroKey: true,
    });
    expect(db.row?.calibre_password_enc).toBeNull();
    expect(db.row?.calibre_url).toBeNull();
  });

  it('refuses to seal a new secret without an encryption key', async () => {
    const db = new FakeServerSettingsDb();
    const repo = new PgServerSettingsRepository(db, null);
    await expect(
      repo.save('u1', { calibreUrl: 'http://calibre', calibrePassword: 'secret' }),
    ).rejects.toBeInstanceOf(EncryptionUnavailableError);
    expect(db.row).toBeNull();

    const onlyNonSecret = await repo.save('u1', {
      calibreUrl: 'http://calibre',
      calibreUser: 'reader',
    });
    expect(onlyNonSecret).toEqual({
      calibreUrl: 'http://calibre',
      calibreUser: 'reader',
      hasCalibrePassword: false,
      zoteroUserId: '',
      hasZoteroKey: false,
    });
  });

  it('can clear a stored secret without the encryption key, but cannot decrypt one', async () => {
    const db = new FakeServerSettingsDb();
    const withBox = new PgServerSettingsRepository(db, newBox());
    await withBox.save('u1', { calibrePassword: 'secret', zoteroApiKey: 'key' });

    const noBox = new PgServerSettingsRepository(db, null);
    await expect(noBox.credentials('u1')).rejects.toBeInstanceOf(EncryptionUnavailableError);
    await expect(noBox.save('u1', { calibrePassword: '' })).resolves.toMatchObject({
      hasCalibrePassword: false,
      hasZoteroKey: true,
    });
    await expect(noBox.save('u1', { zoteroApiKey: '' })).resolves.toMatchObject({
      hasCalibrePassword: false,
      hasZoteroKey: false,
    });
    await expect(noBox.credentials('u1')).resolves.toMatchObject({
      calibrePassword: '',
      zoteroApiKey: '',
    });
  });
});

function context(
  db: FakeServerSettingsDb,
  options: {
    method?: string;
    body?: string;
    box?: Secretbox | null;
    pool?: boolean;
  } = {},
): RequestContext {
  const method = options.method ?? 'GET';
  const request = new Request('http://localhost/api/v1/servers', {
    method,
    ...(options.body === undefined
      ? {}
      : { body: options.body, headers: { 'content-type': 'application/json' } }),
  });
  const ctx: ServerContext = {
    config: loadConfig({}),
    pool: options.pool === false ? null : (db as unknown as Pool),
    blob: null,
    secretbox: options.box === undefined ? newBox() : options.box,
    identity: null,
  };
  return {
    request,
    url: new URL(request.url),
    params: {},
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

function route(method: string): { handler: (rc: RequestContext) => Promise<Response> } {
  const found = routes.find((candidate) => candidate.method === method);
  if (!found) throw new Error(`missing ${method} route`);
  return { handler: async (rc) => await found.handler(rc) };
}

describe('server settings API', () => {
  it('declares the auth requirements', () => {
    expect(routes.map((r) => [r.method, r.pattern, r.auth])).toEqual([
      ['GET', '/api/v1/servers', 'user'],
      ['PUT', '/api/v1/servers', 'csrf'],
    ]);
  });

  it('returns the non-secret view from GET', async () => {
    const db = new FakeServerSettingsDb();
    const box = newBox();
    await new PgServerSettingsRepository(db, box).save('u1', {
      calibreUrl: 'http://calibre',
      calibrePassword: 'secret',
      zoteroUserId: '42',
    });
    const response = await route('GET').handler(context(db, { box }));
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      calibreUrl: 'http://calibre',
      calibreUser: null,
      calibreHasPassword: true,
      zoteroUserId: '42',
      zoteroHasKey: false,
    });
  });

  it('saves fields and reports secret flags from PUT', async () => {
    const db = new FakeServerSettingsDb();
    const response = await route('PUT').handler(
      context(db, {
        method: 'PUT',
        body: JSON.stringify({
          calibreUrl: 'http://calibre',
          calibreUser: 'reader',
          calibrePassword: 'secret',
          zoteroUserId: '42',
          zoteroApiKey: 'key',
        }),
      }),
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      calibreUrl: 'http://calibre',
      calibreUser: 'reader',
      calibreHasPassword: true,
      zoteroUserId: '42',
      zoteroHasKey: true,
    });
    expect(db.row?.calibre_password_enc).not.toBeNull();
  });

  it('omitted fields stay unchanged and empty strings clear them', async () => {
    const db = new FakeServerSettingsDb();
    await new PgServerSettingsRepository(db, newBox()).save('u1', {
      calibreUrl: 'http://calibre',
      calibrePassword: 'secret',
    });
    const response = await route('PUT').handler(
      context(db, {
        method: 'PUT',
        body: JSON.stringify({ calibreUrl: '', calibrePassword: '' }),
      }),
    );
    expect(await response.json()).toEqual({
      calibreUrl: null,
      calibreUser: null,
      calibreHasPassword: false,
      zoteroUserId: null,
      zoteroHasKey: false,
    });
  });

  it('maps a missing encryption key to 503 encryption_unavailable', async () => {
    const db = new FakeServerSettingsDb();
    await expect(
      route('PUT').handler(
        context(db, {
          method: 'PUT',
          body: JSON.stringify({ calibrePassword: 'secret' }),
          box: null,
        }),
      ),
    ).rejects.toMatchObject({
      status: 503,
      code: 'encryption_unavailable',
      message: 'The server has no encryption key configured, so passwords cannot be stored.',
    });
    expect(db.row).toBeNull();
  });

  it('rejects wrong JSON types and non-object bodies with 400 invalid_payload', async () => {
    const db = new FakeServerSettingsDb();
    for (const body of ['{"calibreUrl":5}', '[]', '"text"', '{"zoteroApiKey":true}']) {
      const error = await route('PUT')
        .handler(context(db, { method: 'PUT', body }))
        .catch((caught: unknown) => caught);
      expect(error).toBeInstanceOf(HttpError);
      expect(error).toMatchObject({ status: 400, code: 'invalid_payload' });
    }
  });

  it('treats null fields as omitted', async () => {
    const db = new FakeServerSettingsDb();
    await new PgServerSettingsRepository(db, newBox()).save('u1', {
      calibreUrl: 'http://calibre',
    });
    const response = await route('PUT').handler(
      context(db, {
        method: 'PUT',
        body: JSON.stringify({ calibreUrl: null, calibreUser: 'reader' }),
      }),
    );
    expect(await response.json()).toMatchObject({
      calibreUrl: 'http://calibre',
      calibreUser: 'reader',
    });
  });

  it('returns 503 when no database is configured', async () => {
    const db = new FakeServerSettingsDb();
    await expect(route('GET').handler(context(db, { pool: false }))).rejects.toMatchObject({
      status: 503,
      code: 'internal_error',
    });
  });
});
