// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { IdentityError } from './validation';
import {
  CSRF_COOKIE,
  hashSessionToken,
  PgSessionRepository,
  randomToken,
  SESSION_COOKIE,
  SESSION_TTL_MS,
} from './sessions';
import { PgUserRepository, type Queryable } from './users';

interface QueryResult {
  rows: Record<string, unknown>[];
}

class FakeDb implements Queryable {
  readonly calls: { text: string; values: unknown[] | undefined }[] = [];

  constructor(
    private readonly handler: (
      text: string,
      values: unknown[] | undefined,
    ) => QueryResult | Promise<QueryResult> = () => ({ rows: [] }),
  ) {}

  async query(text: string, values?: unknown[]): Promise<QueryResult> {
    this.calls.push({ text, values });
    return this.handler(text, values);
  }
}

describe('session tokens', () => {
  it('uses the expected cookie names', () => {
    expect(SESSION_COOKIE).toBe('lecturo_session');
    expect(CSRF_COOKIE).toBe('lecturo_csrf');
    expect(SESSION_TTL_MS).toBe(30 * 24 * 60 * 60 * 1000);
  });

  it('mints 32 random bytes as base64url without padding', () => {
    const token = randomToken();
    expect(token).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(Buffer.from(token, 'base64url')).toHaveLength(32);
    expect(randomToken()).not.toBe(token);
  });

  it('hashes tokens as hex SHA-256 (the only form stored in Postgres)', () => {
    expect(hashSessionToken('abc')).toBe(
      'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad',
    );
    const token = randomToken();
    expect(hashSessionToken(token)).toMatch(/^[0-9a-f]{64}$/);
    expect(hashSessionToken(token)).not.toContain(token);
  });
});

describe('PgSessionRepository', () => {
  it('inserts a hashed token, CSRF token and 30-day expiry, then cleans up', async () => {
    const db = new FakeDb();
    const repo = new PgSessionRepository(db);
    const before = Date.now();
    const created = await repo.create('user-1');

    expect(created.token).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(created.csrfToken).toMatch(/^[A-Za-z0-9_-]{43}$/);
    expect(created.csrfToken).not.toBe(created.token);
    expect(created.expiresAt.getTime()).toBeGreaterThanOrEqual(before + SESSION_TTL_MS);
    expect(created.expiresAt.getTime()).toBeLessThanOrEqual(Date.now() + SESSION_TTL_MS);

    expect(db.calls).toHaveLength(2);
    const insert = db.calls[0]!;
    expect(insert.text).toContain('insert into sessions');
    expect(insert.values?.[0]).toBe(hashSessionToken(created.token));
    expect(insert.values?.[0]).not.toBe(created.token);
    expect(insert.values?.[1]).toBe('user-1');
    expect(insert.values?.[2]).toBe(created.csrfToken);
    expect(insert.values?.[3]).toBe(created.expiresAt);

    const cleanup = db.calls[1]!;
    expect(cleanup.text).toContain(
      'delete from sessions where user_id = $1 and expires_at < now()',
    );
    expect(cleanup.values).toEqual(['user-1']);
  });

  it('does not fail sign-in when the opportunistic cleanup fails', async () => {
    const db = new FakeDb((text) => {
      if (text.includes('delete from sessions where user_id')) {
        return Promise.reject(new Error('cleanup failed'));
      }
      return { rows: [] };
    });
    const created = await new PgSessionRepository(db).create('user-1');
    expect(created.token).toHaveLength(43);
  });

  it('resolves a live session by token hash', async () => {
    const expiresAt = new Date(Date.now() + 60_000);
    const db = new FakeDb(() => ({
      rows: [{ user_id: 'user-1', csrf_token: 'csrf-1', expires_at: expiresAt }],
    }));
    const session = await new PgSessionRepository(db).get('cookie-token');
    expect(session).toEqual({ userId: 'user-1', csrfToken: 'csrf-1', expiresAt });
    expect(db.calls).toHaveLength(1);
    expect(db.calls[0]!.text).toContain('from sessions where token_hash = $1');
    expect(db.calls[0]!.values).toEqual([hashSessionToken('cookie-token')]);
  });

  it('returns null for an unknown token', async () => {
    const db = new FakeDb(() => ({ rows: [] }));
    await expect(new PgSessionRepository(db).get('missing')).resolves.toBeNull();
    expect(db.calls).toHaveLength(1);
  });

  it('deletes an expired session and returns null', async () => {
    const past = new Date(Date.now() - 1_000);
    const db = new FakeDb((text) => {
      if (text.includes('select user_id::text')) {
        return {
          rows: [{ user_id: 'user-1', csrf_token: 'csrf-1', expires_at: past }],
        };
      }
      return { rows: [] };
    });
    await expect(new PgSessionRepository(db).get('expired-token')).resolves.toBeNull();
    expect(db.calls).toHaveLength(2);
    expect(db.calls[1]!.text).toContain('delete from sessions where token_hash = $1');
    expect(db.calls[1]!.values).toEqual([hashSessionToken('expired-token')]);
  });

  it('deletes a session by token hash', async () => {
    const db = new FakeDb();
    await new PgSessionRepository(db).delete('cookie-token');
    expect(db.calls).toHaveLength(1);
    expect(db.calls[0]!.text).toContain('delete from sessions where token_hash = $1');
    expect(db.calls[0]!.values).toEqual([hashSessionToken('cookie-token')]);
  });
});

describe('PgUserRepository', () => {
  const row = {
    id: '0190a5a0-0000-7000-8000-000000000001',
    email: 'reader@example.com',
    password_hash: '$argon2id$stored',
    created_at: new Date('2026-12-28T10:00:00.000Z'),
  };

  it('creates a user and returns ISO createdAt', async () => {
    const db = new FakeDb(() => ({ rows: [row] }));
    const user = await new PgUserRepository(db).create('reader@example.com', 'hash');
    expect(user).toEqual({
      id: row.id,
      email: 'reader@example.com',
      createdAt: '2026-12-28T10:00:00.000Z',
    });
    expect(db.calls[0]!.text).toContain('insert into users (email, password_hash)');
    expect(db.calls[0]!.values).toEqual(['reader@example.com', 'hash']);
  });

  it('maps a unique violation (23505) to email_taken', async () => {
    const db = new FakeDb(() => {
      throw Object.assign(new Error('duplicate key value violates unique constraint'), {
        code: '23505',
      });
    });
    await expect(
      new PgUserRepository(db).create('reader@example.com', 'hash'),
    ).rejects.toMatchObject({ name: 'IdentityError', code: 'email_taken' });
    await expect(
      new PgUserRepository(db).create('reader@example.com', 'hash'),
    ).rejects.toBeInstanceOf(IdentityError);
  });

  it('rethrows other insert failures', async () => {
    const db = new FakeDb(() => {
      throw new Error('connection lost');
    });
    await expect(new PgUserRepository(db).create('reader@example.com', 'hash')).rejects.toThrow(
      'connection lost',
    );
  });

  it('finds by email case-insensitively in SQL and returns the stored hash', async () => {
    const db = new FakeDb(() => ({ rows: [row] }));
    const found = await new PgUserRepository(db).findByEmail('reader@example.com');
    expect(found?.user.id).toBe(row.id);
    expect(found?.passwordHash).toBe('$argon2id$stored');
    expect(db.calls[0]!.text).toContain('where lower(email) = $1');
    expect(db.calls[0]!.values).toEqual(['reader@example.com']);
  });

  it('returns null when no account matches', async () => {
    const db = new FakeDb(() => ({ rows: [] }));
    await expect(new PgUserRepository(db).findByEmail('nobody@example.com')).resolves.toBeNull();
    await expect(new PgUserRepository(db).findByID(row.id)).resolves.toBeNull();
  });

  it('finds by id without selecting the password hash', async () => {
    const db = new FakeDb(() => ({ rows: [{ ...row, password_hash: undefined }] }));
    const user = await new PgUserRepository(db).findByID(row.id);
    expect(user).toEqual({
      id: row.id,
      email: 'reader@example.com',
      createdAt: '2026-12-28T10:00:00.000Z',
    });
    expect(db.calls[0]!.text).toContain(
      'select id::text, email, created_at from users where id = $1',
    );
    expect(db.calls[0]!.values).toEqual([row.id]);
  });
});
