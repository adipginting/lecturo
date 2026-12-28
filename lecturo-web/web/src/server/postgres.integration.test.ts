// @vitest-environment node
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import pg from 'pg';
import { handleApi } from './api';
import type { ServerContext } from './api/types';
import { loadConfig } from './config';
import { createPool, openPool, poolConfigFromUrl, type Pool as PgPool } from './db';
import { hashSessionToken } from './identity/sessions';
import { migrate } from './migrate';
import { migrations } from './migrations';

// Integration tests against a real Postgres. Run with:
//   TEST_DATABASE_URL="postgres://postgres:postgres@localhost:55441/lecturo?sslmode=disable" pnpm test
// Skipped when TEST_DATABASE_URL is unset.
const databaseUrl = process.env.TEST_DATABASE_URL;
// This suite runs in its own schema so it cannot collide with other integration
// tests that truncate the public users table concurrently.
const TEST_SCHEMA = 'lecturo_stage2a_test';
const { Pool } = pg;

const GO_HASH =
  '$argon2id$v=19$m=65536,t=1,p=4$yYfykX0wYO3J+RXbtNwI/g$czoUKUFYDarSFPyrM/b5b1V6INigif+jgiiIlEXCLko';
const GO_PASSWORD = 'a-long-enough-password';

interface ApiCall {
  method?: string;
  body?: string;
  cookie?: string;
  csrf?: string;
}

function call(path: string, options: ApiCall = {}): Promise<Response> {
  const headers: Record<string, string> = {};
  if (options.body !== undefined) headers['content-type'] = 'application/json';
  if (options.cookie !== undefined) headers['cookie'] = options.cookie;
  if (options.csrf !== undefined) headers['x-csrf-token'] = options.csrf;
  return handleApi(
    new Request(`http://localhost${path}`, {
      method: options.method ?? 'GET',
      headers,
      ...(options.body === undefined ? {} : { body: options.body }),
    }),
    context,
  );
}

function cookieHeader(res: Response, name: string): string | undefined {
  return res.headers.getSetCookie().find((cookie) => cookie.startsWith(`${name}=`));
}

function cookieValue(res: Response, name: string): string | undefined {
  const header = cookieHeader(res, name);
  if (!header) return undefined;
  return header.slice(name.length + 1).split(';')[0];
}

function cookiePair(res: Response): string {
  const session = cookieValue(res, 'lecturo_session');
  const csrf = cookieValue(res, 'lecturo_csrf');
  return `lecturo_session=${session}; lecturo_csrf=${csrf}`;
}

let pool: PgPool;
let context: ServerContext;

const suite = databaseUrl ? describe : describe.skip;

suite('Postgres integration', () => {
  beforeAll(async () => {
    const admin = createPool(databaseUrl as string);
    try {
      await admin.query(`drop schema if exists ${TEST_SCHEMA} cascade`);
      await admin.query(`create schema ${TEST_SCHEMA}`);
    } finally {
      await admin.end();
    }
    pool = new Pool({
      ...poolConfigFromUrl(databaseUrl as string),
      options: `-c search_path=${TEST_SCHEMA}`,
    });
    await migrate(pool);
    context = {
      config: loadConfig({ DATABASE_URL: databaseUrl, LECTURO_COOKIE_SECURE: 'false' }),
      pool,
      blob: null,
      secretbox: null,
    };
  });

  afterAll(async () => {
    await pool?.end();
    if (databaseUrl) {
      const admin = createPool(databaseUrl);
      try {
        await admin.query(`drop schema if exists ${TEST_SCHEMA} cascade`);
      } finally {
        await admin.end();
      }
    }
  });

  describe('migrate', () => {
    it('records the baseline and is idempotent', async () => {
      const before = await pool.query(
        'select version, applied_at from schema_migrations order by version',
      );
      expect(before.rows.map((row) => row['version'])).toEqual(['0001_init.sql']);

      const tables = await pool.query(
        `select table_name from information_schema.tables
         where table_schema = $1 order by table_name`,
        [TEST_SCHEMA],
      );
      expect(tables.rows.map((row) => row['table_name'])).toEqual(
        expect.arrayContaining([
          'schema_migrations',
          'users',
          'sessions',
          'documents',
          'saved_prompts',
          'images',
          'conversations',
          'messages',
          'provider_settings',
          'provider_credentials',
          'server_settings',
          'model_vision_overrides',
          'skills',
          'skill_runs',
        ]),
      );

      await migrate(pool);
      const after = await pool.query(
        'select version, applied_at from schema_migrations order by version',
      );
      expect(after.rows).toEqual(before.rows);
    });

    it('applies migrations in filename order, not list order', async () => {
      const list = [
        {
          name: '9002_second.sql',
          sql: 'create table mig_second (id int primary key, first_id int references mig_first(id));',
        },
        {
          name: '9001_first.sql',
          sql: 'create table mig_first (id int primary key);',
        },
      ];
      await migrate(pool, list);
      const applied = await pool.query(
        `select version from schema_migrations where version like '900%' order by version`,
      );
      expect(applied.rows.map((row) => row['version'])).toEqual([
        '9001_first.sql',
        '9002_second.sql',
      ]);
    });

    it('rolls back a failing migration in its own transaction', async () => {
      const bad = {
        name: '9999_bad.sql',
        sql: 'create table should_not_exist (id int); select * from table_that_does_not_exist;',
      };
      await expect(migrate(pool, [...migrations, bad])).rejects.toThrow(/apply 9999_bad\.sql:/);
      const table = await pool.query(`select to_regclass('should_not_exist') as name`);
      expect(table.rows[0]?.['name']).toBeNull();
      const recorded = await pool.query(
        `select 1 from schema_migrations where version = '9999_bad.sql'`,
      );
      expect(recorded.rows).toHaveLength(0);
    });
  });

  describe('auth through handleApi', () => {
    it('registers, sets cookies, resolves me, logs out with CSRF, and logs in again', async () => {
      const email = `Reader-${Date.now()}@Example.com`;
      const normalized = email.toLowerCase();
      const password = 'a-long-enough-password';

      const registered = await call('/api/v1/auth/register', {
        method: 'POST',
        body: JSON.stringify({ email, password }),
      });
      expect(registered.status).toBe(201);
      const user = (await registered.json()) as Record<string, unknown>;
      expect(user['email']).toBe(normalized);
      expect(typeof user['id']).toBe('string');
      expect(new Date(String(user['createdAt'])).toISOString()).toBe(user['createdAt']);
      expect(user).not.toHaveProperty('passwordHash');
      expect(user).not.toHaveProperty('password');

      const sessionCookie = cookieHeader(registered, 'lecturo_session');
      const csrfCookie = cookieHeader(registered, 'lecturo_csrf');
      expect(sessionCookie).toMatch(/^lecturo_session=[A-Za-z0-9_-]{43}; Path=\/; Expires=/);
      expect(sessionCookie).toContain('HttpOnly');
      expect(sessionCookie).toContain('SameSite=Lax');
      expect(sessionCookie).not.toContain('Secure');
      expect(csrfCookie).toMatch(/^lecturo_csrf=[A-Za-z0-9_-]{43}; Path=\/; Expires=/);
      expect(csrfCookie).not.toContain('HttpOnly');

      const token = cookieValue(registered, 'lecturo_session') as string;
      const csrf = cookieValue(registered, 'lecturo_csrf') as string;
      const cookie = cookiePair(registered);

      // Database stores only the SHA-256 of the token, the lowercase email and
      // an Argon2id PHC hash.
      const storedUser = await pool.query('select email, password_hash from users where id = $1', [
        user['id'],
      ]);
      expect(storedUser.rows[0]?.['email']).toBe(normalized);
      expect(storedUser.rows[0]?.['password_hash']).toMatch(
        /^\$argon2id\$v=19\$m=65536,t=1,p=4\$[A-Za-z0-9+/]{22}\$[A-Za-z0-9+/]{43}$/,
      );
      const storedSession = await pool.query(
        'select token_hash, user_id::text, csrf_token, expires_at from sessions where token_hash = $1',
        [hashSessionToken(token)],
      );
      expect(storedSession.rows).toHaveLength(1);
      expect(storedSession.rows[0]?.['token_hash']).not.toBe(token);
      expect(storedSession.rows[0]?.['csrf_token']).toBe(csrf);
      expect(storedSession.rows[0]?.['user_id']).toBe(user['id']);
      const ttlDays =
        (new Date(storedSession.rows[0]?.['expires_at'] as Date).getTime() - Date.now()) /
        86_400_000;
      expect(ttlDays).toBeGreaterThan(29.9);
      expect(ttlDays).toBeLessThanOrEqual(30);

      const me = await call('/api/v1/auth/me', { cookie });
      expect(me.status).toBe(200);
      expect(await me.json()).toEqual(user);

      const noCsrf = await call('/api/v1/auth/logout', { method: 'POST', cookie });
      expect(noCsrf.status).toBe(403);
      expect(await noCsrf.json()).toEqual({
        error: { code: 'csrf_failed', message: 'The CSRF token is missing or invalid.' },
      });

      const wrongCsrf = await call('/api/v1/auth/logout', {
        method: 'POST',
        cookie,
        csrf: 'nope',
      });
      expect(wrongCsrf.status).toBe(403);

      const loggedOut = await call('/api/v1/auth/logout', {
        method: 'POST',
        cookie,
        csrf,
      });
      expect(loggedOut.status).toBe(204);
      expect(loggedOut.headers.getSetCookie()).toEqual([
        'lecturo_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax',
        'lecturo_csrf=; Path=/; Max-Age=0; SameSite=Lax',
      ]);
      const sessionsLeft = await pool.query('select 1 from sessions where user_id = $1', [
        user['id'],
      ]);
      expect(sessionsLeft.rows).toHaveLength(0);

      const meAfter = await call('/api/v1/auth/me', { cookie });
      expect(meAfter.status).toBe(401);
      expect(await meAfter.json()).toEqual({
        error: { code: 'unauthorized', message: 'You are not signed in.' },
      });

      const wrongPassword = await call('/api/v1/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email: normalized, password: 'definitely-not-it' }),
      });
      expect(wrongPassword.status).toBe(401);
      expect(await wrongPassword.json()).toEqual({
        error: { code: 'invalid_credentials', message: 'Wrong email or password.' },
      });

      const unknownEmail = await call('/api/v1/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email: 'nobody@example.com', password }),
      });
      expect(unknownEmail.status).toBe(401);

      const loggedIn = await call('/api/v1/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email: email.toUpperCase(), password }),
      });
      expect(loggedIn.status).toBe(200);
      expect(await loggedIn.json()).toEqual(user);
      const meAgain = await call('/api/v1/auth/me', { cookie: cookiePair(loggedIn) });
      expect(meAgain.status).toBe(200);

      const duplicate = await call('/api/v1/auth/register', {
        method: 'POST',
        body: JSON.stringify({ email: email.toUpperCase(), password }),
      });
      expect(duplicate.status).toBe(409);
      expect(await duplicate.json()).toEqual({
        error: { code: 'email_taken', message: 'That email is already registered.' },
      });
    });

    it('matches the validation statuses and codes', async () => {
      const register = (body: string): Promise<Response> =>
        call('/api/v1/auth/register', { method: 'POST', body });

      const invalidJson = await register('{not json');
      expect(invalidJson.status).toBe(400);
      expect(await invalidJson.json()).toEqual({
        error: { code: 'invalid_payload', message: 'The request body is not valid JSON.' },
      });

      const arrayBody = await register('[]');
      expect(arrayBody.status).toBe(400);

      const wrongFieldType = await register(JSON.stringify({ email: 42, password: 'x' }));
      expect(wrongFieldType.status).toBe(400);

      const nullBody = await register('null');
      expect(nullBody.status).toBe(422);
      expect(await nullBody.json()).toEqual({
        error: { code: 'invalid_email', message: 'Enter a valid email address.' },
      });

      const invalidEmail = await register(
        JSON.stringify({ email: 'not-an-email', password: 'a-long-enough-password' }),
      );
      expect(invalidEmail.status).toBe(422);
      expect(await invalidEmail.json()).toEqual({
        error: { code: 'invalid_email', message: 'Enter a valid email address.' },
      });

      const weak = await register(
        JSON.stringify({ email: `Weak-${Date.now()}@example.com`, password: 'short' }),
      );
      expect(weak.status).toBe(422);
      expect(await weak.json()).toEqual({
        error: {
          code: 'weak_password',
          message: 'Choose a password of at least 12 characters.',
        },
      });

      const emptyObject = await register('{}');
      expect(emptyObject.status).toBe(422);
      expect((await emptyObject.json()) as { error: { code: string } }).toMatchObject({
        error: { code: 'invalid_email' },
      });
    });

    it('verifies a reference Argon2id password hash and accepts login', async () => {
      const email = `go-reader-${Date.now()}@example.com`;
      const inserted = await pool.query(
        `insert into users (email, password_hash) values ($1, $2) returning id::text`,
        [email, GO_HASH],
      );
      const id = inserted.rows[0]?.['id'];
      const loggedIn = await call('/api/v1/auth/login', {
        method: 'POST',
        body: JSON.stringify({ email, password: GO_PASSWORD }),
      });
      expect(loggedIn.status).toBe(200);
      expect(((await loggedIn.json()) as { id: string }).id).toBe(id);
    });

    it('treats an expired session as signed out and deletes it', async () => {
      const email = `expired-${Date.now()}@example.com`;
      const registered = await call('/api/v1/auth/register', {
        method: 'POST',
        body: JSON.stringify({ email, password: 'a-long-enough-password' }),
      });
      expect(registered.status).toBe(201);
      const token = cookieValue(registered, 'lecturo_session') as string;
      const cookie = cookiePair(registered);
      await pool.query(
        `update sessions set expires_at = now() - interval '1 second' where token_hash = $1`,
        [hashSessionToken(token)],
      );
      const me = await call('/api/v1/auth/me', { cookie });
      expect(me.status).toBe(401);
      const rows = await pool.query('select 1 from sessions where token_hash = $1', [
        hashSessionToken(token),
      ]);
      expect(rows.rows).toHaveLength(0);
    });

    it('serves health ok with a live pool and degraded with a closed one', async () => {
      const ok = await call('/health');
      expect(ok.status).toBe(200);
      expect(await ok.json()).toEqual({ status: 'ok' });

      const closedPool = await openPool(databaseUrl as string);
      await closedPool.end();
      const degradedContext: ServerContext = { ...context, pool: closedPool };
      const degraded = await handleApi(new Request('http://localhost/health'), degradedContext);
      expect(degraded.status).toBe(200);
      expect(await degraded.json()).toEqual({ status: 'degraded' });
    });
  });
});
