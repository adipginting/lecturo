// @vitest-environment node
import { describe, expect, it } from 'vitest';
import type { Pool } from 'pg';
import { MemoryBlobStore } from '../blob';
import { loadConfig, type Config } from '../config';
import {
  hashSessionToken,
  randomToken,
  SESSION_TTL_MS,
  type CreatedSession,
  type Session,
  type SessionRepository,
} from '../identity/sessions';
import { IdentityService } from '../identity/service';
import { type User, type UserRepository, type UserWithHash } from '../identity/users';
import { emailTaken } from '../identity/validation';
import { Secretbox } from '../secretbox';
import type { PasswordHasher } from '../passwords';
import { handleApi } from './index';
import {
  HttpError,
  jsonResponse,
  errorCodes,
  decodeJson,
  readCookie,
  serializeCookie,
  sessionCookieHeaders,
  clearSessionCookieHeaders,
  constantTimeEqual,
  withCookies,
} from './http';
import type { ApiRoute, RequestContext, ServerContext } from './types';

class MemoryUsers implements UserRepository {
  private readonly rows = new Map<string, UserWithHash>();
  private sequence = 0;

  constructor(private readonly onFindError?: () => void) {}

  async create(email: string, passwordHash: string): Promise<User> {
    for (const row of this.rows.values()) {
      if (row.user.email.toLowerCase() === email.toLowerCase()) throw emailTaken();
    }
    this.sequence += 1;
    const user: User = {
      id: `00000000-0000-7000-8000-${String(this.sequence).padStart(12, '0')}`,
      email,
      createdAt: '2026-01-02T03:04:05.000Z',
    };
    this.rows.set(user.id, { user, passwordHash });
    return user;
  }

  async findByEmail(email: string): Promise<UserWithHash | null> {
    for (const row of this.rows.values()) {
      if (row.user.email.toLowerCase() === email.toLowerCase()) return row;
    }
    return null;
  }

  async findByID(id: string): Promise<User | null> {
    this.onFindError?.();
    return this.rows.get(id)?.user ?? null;
  }

  delete(id: string): void {
    this.rows.delete(id);
  }

  get count(): number {
    return this.rows.size;
  }
}

class MemorySessions implements SessionRepository {
  readonly rows = new Map<string, Session>();
  getError: Error | null = null;
  createError: Error | null = null;
  deleteError: Error | null = null;
  deleteCalls = 0;

  async create(userId: string): Promise<CreatedSession> {
    if (this.createError) throw this.createError;
    const token = randomToken();
    const csrfToken = randomToken();
    const expiresAt = new Date(Date.now() + SESSION_TTL_MS);
    this.rows.set(hashSessionToken(token), { userId, csrfToken, expiresAt });
    return { token, csrfToken, expiresAt };
  }

  async get(token: string): Promise<Session | null> {
    if (this.getError) throw this.getError;
    const hash = hashSessionToken(token);
    const session = this.rows.get(hash);
    if (!session) return null;
    if (Date.now() > session.expiresAt.getTime()) {
      this.rows.delete(hash);
      return null;
    }
    return session;
  }

  async delete(token: string): Promise<void> {
    this.deleteCalls += 1;
    if (this.deleteError) throw this.deleteError;
    this.rows.delete(hashSessionToken(token));
  }

  expire(token: string): void {
    const session = this.rows.get(hashSessionToken(token));
    if (session) Object.assign(session, { expiresAt: new Date(Date.now() - 1_000) });
  }
}

const fakeHasher: PasswordHasher = {
  async hash(password: string): Promise<string> {
    return `fake-hash:${password}`;
  },
  async verify(encoded: string, password: string): Promise<boolean> {
    return encoded === `fake-hash:${password}`;
  },
};

function config(overrides: Record<string, string> = {}): Config {
  return loadConfig({ LECTURO_COOKIE_SECURE: 'false', ...overrides });
}

function makeIdentity(
  users = new MemoryUsers(),
  sessions = new MemorySessions(),
  hasher: PasswordHasher = fakeHasher,
): { users: MemoryUsers; sessions: MemorySessions; service: IdentityService } {
  return { users, sessions, service: new IdentityService({ users, sessions, hasher }) };
}

function makeContext(
  options: {
    identity?: IdentityService | null;
    pool?: Pool | null;
    config?: Config;
  } = {},
): ServerContext {
  return {
    config: options.config ?? config(),
    pool: options.pool ?? null,
    blob: new MemoryBlobStore(),
    secretbox: new Secretbox(Buffer.alloc(32, 1)),
    ...(options.identity === undefined ? {} : { identity: options.identity }),
  };
}

const BASE = 'http://localhost';

function request(
  path: string,
  options: {
    method?: string;
    body?: unknown;
    cookie?: string;
    csrf?: string;
    headers?: Record<string, string>;
  } = {},
): Request {
  const headers: Record<string, string> = { ...(options.headers ?? {}) };
  if (options.body !== undefined) headers['content-type'] = 'application/json';
  if (options.cookie !== undefined) headers['cookie'] = options.cookie;
  if (options.csrf !== undefined) headers['x-csrf-token'] = options.csrf;
  const body =
    options.body === undefined
      ? undefined
      : typeof options.body === 'string'
        ? options.body
        : JSON.stringify(options.body);
  return new Request(`${BASE}${path}`, {
    method: options.method ?? 'GET',
    headers,
    ...(body === undefined ? {} : { body }),
  });
}

function setCookie(response: Response, name: string): string | undefined {
  return response.headers.getSetCookie().find((cookie) => cookie.startsWith(`${name}=`));
}

function cookieValue(response: Response, name: string): string | undefined {
  const header = setCookie(response, name);
  return header?.slice(name.length + 1).split(';')[0];
}

async function bodyOf(response: Response): Promise<Record<string, unknown>> {
  return (await response.json()) as Record<string, unknown>;
}

interface Registered {
  response: Response;
  user: { id: string; email: string; createdAt: string };
  token: string;
  csrf: string;
  cookie: string;
}

async function register(
  ctx: ServerContext,
  email = 'Reader@Example.com',
  password = 'a-long-enough-password',
): Promise<Registered> {
  const response = await handleApi(
    request('/api/v1/auth/register', { method: 'POST', body: { email, password } }),
    ctx,
  );
  const token = cookieValue(response, 'lecturo_session') as string;
  const csrf = cookieValue(response, 'lecturo_csrf') as string;
  return {
    response,
    user: (await bodyOf(response)) as unknown as Registered['user'],
    token,
    csrf,
    cookie: `lecturo_session=${token}; lecturo_csrf=${csrf}`,
  };
}

describe('health', () => {
  it('answers /health and /api/v1/health with ok when there is no database', async () => {
    const ctx = makeContext({ identity: null });
    for (const path of ['/health', '/api/v1/health']) {
      const response = await handleApi(request(path), ctx);
      expect(response.status).toBe(200);
      expect(await response.json()).toEqual({ status: 'ok' });
    }
  });

  it('pings a configured pool and reports degraded when the ping fails', async () => {
    const okPool = { query: async () => ({ rows: [{ '?column?': 1 }] }) } as unknown as Pool;
    const ok = await handleApi(request('/health'), makeContext({ identity: null, pool: okPool }));
    expect(await ok.json()).toEqual({ status: 'ok' });

    const badPool = { query: async () => Promise.reject(new Error('down')) } as unknown as Pool;
    const degraded = await handleApi(
      request('/health'),
      makeContext({ identity: null, pool: badPool }),
    );
    expect(degraded.status).toBe(200);
    expect(await degraded.json()).toEqual({ status: 'degraded' });
  });

  it('answers HEAD without a body but keeps the JSON headers', async () => {
    const response = await handleApi(
      request('/health', { method: 'HEAD' }),
      makeContext({ identity: null }),
    );
    expect(response.status).toBe(200);
    expect(response.headers.get('content-type')).toBe('application/json');
    expect(response.body).toBeNull();
  });
});

describe('routing', () => {
  it('returns 501 not_implemented for unknown /api/v1 paths, whatever the method', async () => {
    const ctx = makeContext({ identity: null });
    for (const [method, path] of [
      ['GET', '/api/v1/nope'],
      ['POST', '/api/v1/auth/register/extra'],
      ['DELETE', '/api/v1/'],
      ['GET', '/api/v1'],
    ] as const) {
      const response = await handleApi(request(path, { method }), ctx);
      expect(response.status, `${method} ${path}`).toBe(501);
      expect(await response.json()).toEqual({
        error: { code: 'not_implemented', message: 'Not implemented yet.' },
      });
    }
  });

  it('returns 405 method_not_allowed with Allow for a known path, wrong method', async () => {
    const response = await handleApi(
      request('/api/v1/auth/me', { method: 'DELETE' }),
      makeContext(),
    );
    expect(response.status).toBe(405);
    expect(response.headers.get('allow')).toBe('GET');
    expect(await response.json()).toEqual({
      error: { code: 'method_not_allowed', message: 'Method not allowed.' },
    });
  });

  it('returns canonical 404 for unknown non-API paths', async () => {
    const response = await handleApi(request('/nope'), makeContext({ identity: null }));
    expect(response.status).toBe(404);
    expect(await response.json()).toEqual({
      error: { code: 'not_found', message: 'Not found.' },
    });
  });

  it('matches :param segments, decodes them, enforces auth and passes user/session', async () => {
    const { service } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const seen: RequestContext[] = [];
    const extra: ApiRoute[] = [
      {
        method: 'GET',
        pattern: '/api/v1/echo/:id/:second',
        auth: 'user',
        handler: (rc) => {
          seen.push(rc);
          return jsonResponse({ id: rc.params['id'], second: rc.params['second'], user: rc.user });
        },
      },
      {
        method: 'GET',
        pattern: '/api/v1/public/:name',
        auth: 'public',
        handler: (rc) => jsonResponse({ name: rc.params['name'], user: rc.user }),
      },
    ];

    const anonymous = await handleApi(request('/api/v1/echo/a%20b/c'), ctx, extra);
    expect(anonymous.status).toBe(401);

    const { cookie, user, token } = await register(ctx);
    const response = await handleApi(request('/api/v1/echo/a%20b/c', { cookie }), ctx, extra);
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({ id: 'a b', second: 'c', user });
    expect(seen[0]?.user).toEqual(user);
    expect(seen[0]?.session?.userId).toBe(user.id);
    expect(seen[0]?.sessionToken).toBe(token);
    expect(seen[0]?.url.pathname).toBe('/api/v1/echo/a%20b/c');

    const publicResponse = await handleApi(request('/api/v1/public/hello', { cookie }), ctx, extra);
    expect(await publicResponse.json()).toEqual({ name: 'hello', user: null });
  });

  it('lets extra routes override registry entries and keeps params isolated', async () => {
    const extra: ApiRoute[] = [
      {
        method: 'GET',
        pattern: '/health',
        auth: 'public',
        handler: () => jsonResponse({ status: 'overridden' }),
      },
    ];
    const response = await handleApi(request('/health'), makeContext({ identity: null }), extra);
    expect(await response.json()).toEqual({ status: 'overridden' });
  });
});

describe('auth without a database', () => {
  it('returns 503 for register/login before reading the body; me/logout are 401', async () => {
    const ctx = makeContext({ identity: null });
    const noDb = {
      error: { code: 'internal_error', message: 'The database is not configured.' },
    };

    // The handler checks the database before decoding JSON, so a bad body still gets 503.
    const registerNoDb = await handleApi(
      request('/api/v1/auth/register', { method: 'POST', body: '{bad json' }),
      ctx,
    );
    expect(registerNoDb.status).toBe(503);
    expect(await registerNoDb.json()).toEqual(noDb);

    const loginNoDb = await handleApi(
      request('/api/v1/auth/login', { method: 'POST', body: { email: 'a@b.com', password: 'x' } }),
      ctx,
    );
    expect(loginNoDb.status).toBe(503);
    expect(await loginNoDb.json()).toEqual(noDb);

    const meNoDb = await handleApi(request('/api/v1/auth/me'), ctx);
    expect(meNoDb.status).toBe(401);
    expect(await meNoDb.json()).toEqual({
      error: { code: 'unauthorized', message: 'You are not signed in.' },
    });

    const logoutNoDb = await handleApi(request('/api/v1/auth/logout', { method: 'POST' }), ctx);
    expect(logoutNoDb.status).toBe(401);
  });
});

describe('POST /api/v1/auth/register', () => {
  it('creates the account, sets session/CSRF cookies and returns the user', async () => {
    const { service, users, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const response = await handleApi(
      request('/api/v1/auth/register', {
        method: 'POST',
        body: { email: '  Reader@Example.com  ', password: 'a-long-enough-password' },
      }),
      ctx,
    );
    expect(response.status).toBe(201);
    const user = await bodyOf(response);
    expect(user).toEqual({
      id: '00000000-0000-7000-8000-000000000001',
      email: 'reader@example.com',
      createdAt: '2026-01-02T03:04:05.000Z',
    });
    expect(user).not.toHaveProperty('passwordHash');
    expect(users.count).toBe(1);
    expect(sessions.rows.size).toBe(1);

    const sessionCookie = setCookie(response, 'lecturo_session') as string;
    const csrfCookie = setCookie(response, 'lecturo_csrf') as string;
    expect(sessionCookie).toMatch(
      /^lecturo_session=[A-Za-z0-9_-]{43}; Path=\/; Expires=.+; HttpOnly; SameSite=Lax$/,
    );
    expect(csrfCookie).toMatch(
      /^lecturo_csrf=[A-Za-z0-9_-]{43}; Path=\/; Expires=.+; SameSite=Lax$/,
    );
    expect(sessionCookie).not.toContain('Secure');
    const token = cookieValue(response, 'lecturo_session') as string;
    expect(sessions.rows.has(hashSessionToken(token))).toBe(true);
    expect(sessions.rows.has(token)).toBe(false);
  });

  it('sets Secure cookies by default and when LECTURO_COOKIE_SECURE is not "false"', async () => {
    const { service } = makeIdentity();
    const ctx = makeContext({
      identity: service,
      config: config({ LECTURO_COOKIE_SECURE: 'true' }),
    });
    const response = await handleApi(
      request('/api/v1/auth/register', {
        method: 'POST',
        body: { email: 'secure@example.com', password: 'a-long-enough-password' },
      }),
      ctx,
    );
    expect(response.status).toBe(201);
    expect(setCookie(response, 'lecturo_session')).toContain('; Secure; SameSite=Lax');
    expect(setCookie(response, 'lecturo_csrf')).toContain('; Secure; SameSite=Lax');

    const defaultCtx = makeContext({ identity: makeIdentity().service, config: loadConfig({}) });
    const defaultResponse = await handleApi(
      request('/api/v1/auth/register', {
        method: 'POST',
        body: { email: 'default@example.com', password: 'a-long-enough-password' },
      }),
      defaultCtx,
    );
    expect(setCookie(defaultResponse, 'lecturo_session')).toContain('; Secure;');
  });

  it('maps validation failures to the expected statuses and messages', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    const register = (body: unknown): Promise<Response> =>
      handleApi(request('/api/v1/auth/register', { method: 'POST', body }), ctx);

    const invalidEmail = await register({
      email: 'not-an-email',
      password: 'a-long-enough-password',
    });
    expect(invalidEmail.status).toBe(422);
    expect(await invalidEmail.json()).toEqual({
      error: { code: 'invalid_email', message: 'Enter a valid email address.' },
    });

    const weak = await register({ email: 'weak@example.com', password: 'short' });
    expect(weak.status).toBe(422);
    expect(await weak.json()).toEqual({
      error: { code: 'weak_password', message: 'Choose a password of at least 12 characters.' },
    });

    expect(
      (await register({ email: 'first@example.com', password: 'a-long-enough-password' })).status,
    ).toBe(201);
    const duplicate = await register({
      email: 'FIRST@example.com',
      password: 'a-long-enough-password',
    });
    expect(duplicate.status).toBe(409);
    expect(await duplicate.json()).toEqual({
      error: { code: 'email_taken', message: 'That email is already registered.' },
    });
  });

  it('maps invalid JSON and wrong field types to 400 invalid_payload', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    for (const body of [
      '{not json',
      '[]',
      'true',
      JSON.stringify({ email: 42, password: 'x' }),
      JSON.stringify({ email: 'a@b.com', password: ['x'] }),
    ]) {
      const response = await handleApi(
        request('/api/v1/auth/register', { method: 'POST', body }),
        ctx,
      );
      expect(response.status, body).toBe(400);
      expect(await response.json()).toEqual({
        error: { code: 'invalid_payload', message: 'The request body is not valid JSON.' },
      });
    }
  });

  it('treats JSON null and missing fields as empty credentials', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    for (const body of ['null', '{}', JSON.stringify({ email: null, password: null })]) {
      const response = await handleApi(
        request('/api/v1/auth/register', { method: 'POST', body }),
        ctx,
      );
      expect(response.status, body).toBe(422);
      expect(await response.json()).toEqual({
        error: { code: 'invalid_email', message: 'Enter a valid email address.' },
      });
    }
  });

  it('rejects bodies over 1 MiB with 400 invalid_payload', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    const body = JSON.stringify({
      email: 'big@example.com',
      password: 'a-long-enough-password',
      padding: 'x'.repeat(1 << 20),
    });
    expect(body.length).toBeGreaterThan(1 << 20);
    // Content-Length is not set on a synthetic Request, so the byte-limit path runs.
    const response = await handleApi(
      request('/api/v1/auth/register', { method: 'POST', body }),
      ctx,
    );
    expect(response.status).toBe(400);
    expect(await response.json()).toEqual({
      error: { code: 'invalid_payload', message: 'The request body is not valid JSON.' },
    });
  });
});

describe('POST /api/v1/auth/login', () => {
  it('returns 401 invalid_credentials for unknown email, bad email and wrong password', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    await register(ctx, 'reader@example.com');
    const login = (email: string, password: string): Promise<Response> =>
      handleApi(request('/api/v1/auth/login', { method: 'POST', body: { email, password } }), ctx);
    const expected = {
      error: { code: 'invalid_credentials', message: 'Wrong email or password.' },
    };

    for (const [email, password] of [
      ['reader@example.com', 'definitely-not-it'],
      ['nobody@example.com', 'a-long-enough-password'],
      ['not-an-email', 'a-long-enough-password'],
      ['', ''],
    ] as const) {
      const response = await login(email, password);
      expect(response.status, `${email}/${password}`).toBe(401);
      expect(await response.json()).toEqual(expected);
    }
  });

  it('signs in with a normalized email, sets fresh cookies and creates a new session', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const registered = await register(ctx, 'reader@example.com');
    expect(sessions.rows.size).toBe(1);

    const response = await handleApi(
      request('/api/v1/auth/login', {
        method: 'POST',
        body: { email: 'READER@Example.com', password: 'a-long-enough-password' },
      }),
      ctx,
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual(registered.user);
    expect(sessions.rows.size).toBe(2);
    expect(setCookie(response, 'lecturo_session')).toBeDefined();
    expect(setCookie(response, 'lecturo_csrf')).toBeDefined();
  });

  it('maps session-creation failure to 500 "Could not sign in."', async () => {
    const users = new MemoryUsers();
    const sessions = new MemorySessions();
    const { service } = makeIdentity(users, sessions);
    const ctx = makeContext({ identity: service });
    await register(ctx, 'reader@example.com');
    sessions.createError = new Error('insert failed');
    const response = await handleApi(
      request('/api/v1/auth/login', {
        method: 'POST',
        body: { email: 'reader@example.com', password: 'a-long-enough-password' },
      }),
      ctx,
    );
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not sign in.' },
    });
  });
});

describe('GET /api/v1/auth/me', () => {
  it('returns the user for a live session cookie', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    const { cookie, user } = await register(ctx);
    const response = await handleApi(request('/api/v1/auth/me', { cookie }), ctx);
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual(user);
  });

  it('returns 401 without, with an unknown, or with an expired session cookie', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie, token } = await register(ctx);

    const bare = await handleApi(request('/api/v1/auth/me'), ctx);
    expect(bare.status).toBe(401);

    const unknown = await handleApi(
      request('/api/v1/auth/me', { cookie: `lecturo_session=${randomToken()}` }),
      ctx,
    );
    expect(unknown.status).toBe(401);

    sessions.expire(token);
    const expired = await handleApi(request('/api/v1/auth/me', { cookie }), ctx);
    expect(expired.status).toBe(401);
    expect(await expired.json()).toEqual({
      error: { code: 'unauthorized', message: 'You are not signed in.' },
    });
    expect(sessions.rows.size).toBe(0);
  });

  it('treats a session whose user disappeared as signed out', async () => {
    const { service, users } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie, user } = await register(ctx);
    users.delete(user.id);
    const response = await handleApi(request('/api/v1/auth/me', { cookie }), ctx);
    expect(response.status).toBe(401);
  });

  it('returns 500 internal_error when the session store fails', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie } = await register(ctx);
    sessions.getError = new Error('connection lost');
    const response = await handleApi(request('/api/v1/auth/me', { cookie }), ctx);
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not load the session.' },
    });
  });

  it('does not resolve sessions for public routes', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie } = await register(ctx);
    sessions.getError = new Error('should not be called for public routes');
    const login = await handleApi(
      request('/api/v1/auth/login', {
        method: 'POST',
        body: { email: 'nobody@example.com', password: 'a-long-enough-password' },
        cookie,
      }),
      ctx,
    );
    // Login is public: the broken session lookup is never consulted (401, not 500).
    expect(login.status).toBe(401);
  });
});

describe('POST /api/v1/auth/logout', () => {
  it('requires a session and a CSRF token matching the session', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie, csrf } = await register(ctx);

    const noSession = await handleApi(request('/api/v1/auth/logout', { method: 'POST' }), ctx);
    expect(noSession.status).toBe(401);

    const noCsrf = await handleApi(request('/api/v1/auth/logout', { method: 'POST', cookie }), ctx);
    expect(noCsrf.status).toBe(403);
    expect(await noCsrf.json()).toEqual({
      error: { code: 'csrf_failed', message: 'The CSRF token is missing or invalid.' },
    });

    for (const bad of ['', 'wrong', `${csrf}x`, csrf.slice(0, -1)]) {
      const response = await handleApi(
        request('/api/v1/auth/logout', { method: 'POST', cookie, csrf: bad }),
        ctx,
      );
      expect(response.status, bad).toBe(403);
    }

    // GET is not matched for logout -> 405, never deletes.
    const wrongMethod = await handleApi(
      request('/api/v1/auth/logout', { method: 'GET', cookie, csrf }),
      ctx,
    );
    expect(wrongMethod.status).toBe(405);
    expect(wrongMethod.headers.get('allow')).toBe('POST');
    expect(sessions.rows.size).toBe(1);
  });

  it('deletes the session, clears both cookies and returns 204', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie, csrf, user } = await register(ctx);
    const response = await handleApi(
      request('/api/v1/auth/logout', { method: 'POST', cookie, csrf }),
      ctx,
    );
    expect(response.status).toBe(204);
    expect(response.body).toBeNull();
    expect(response.headers.getSetCookie()).toEqual([
      'lecturo_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax',
      'lecturo_csrf=; Path=/; Max-Age=0; SameSite=Lax',
    ]);
    expect(sessions.rows.size).toBe(0);
    expect(sessions.deleteCalls).toBe(1);

    const me = await handleApi(request('/api/v1/auth/me', { cookie }), ctx);
    expect(me.status).toBe(401);
    // The cookie once belonged to a real user; the row is gone.
    expect(user.id).toBeTruthy();
  });

  it('still clears cookies when deleting the session row fails', async () => {
    const { service, sessions } = makeIdentity();
    const ctx = makeContext({ identity: service });
    const { cookie, csrf } = await register(ctx);
    sessions.deleteError = new Error('delete failed');
    const response = await handleApi(
      request('/api/v1/auth/logout', { method: 'POST', cookie, csrf }),
      ctx,
    );
    expect(response.status).toBe(204);
    expect(setCookie(response, 'lecturo_session')).toContain('Max-Age=0');
  });
});

describe('API helpers', () => {
  it('exposes all API error codes plus method_not_allowed', () => {
    expect(Object.values(errorCodes)).toEqual(
      expect.arrayContaining([
        'invalid_payload',
        'invalid_email',
        'weak_password',
        'email_taken',
        'invalid_credentials',
        'unauthorized',
        'csrf_failed',
        'not_implemented',
        'internal_error',
        'not_found',
        'not_a_book',
        'payload_too_large',
        'upstream_failed',
        'prompt_cap_reached',
        'provider_unconfigured',
        'encryption_unavailable',
        'nothing_to_compact',
        'not_an_image',
        'vision_unsupported',
        'method_not_allowed',
      ]),
    );
  });

  it('builds canonical error envelopes and lets HttpError escape handlers', async () => {
    const ctx = makeContext({ identity: makeIdentity().service });
    const extra: ApiRoute[] = [
      {
        method: 'GET',
        pattern: '/api/v1/boom',
        auth: 'public',
        handler: () => {
          throw new HttpError(418, 'teapot', 'short and stout');
        },
      },
      {
        method: 'GET',
        pattern: '/api/v1/crash',
        auth: 'public',
        handler: () => {
          throw new Error('unexpected');
        },
      },
    ];
    const expected = await handleApi(request('/api/v1/boom'), ctx, extra);
    expect(expected.status).toBe(418);
    expect(await expected.json()).toEqual({
      error: { code: 'teapot', message: 'short and stout' },
    });

    const crash = await handleApi(request('/api/v1/crash'), ctx, extra);
    expect(crash.status).toBe(500);
    expect(await crash.json()).toEqual({
      error: { code: 'internal_error', message: 'Something went wrong.' },
    });
  });

  it('reads cookies from a Cookie header', () => {
    expect(readCookie('lecturo_session=abc; lecturo_csrf=def', 'lecturo_session')).toBe('abc');
    expect(readCookie('lecturo_csrf=def; lecturo_session=abc', 'lecturo_session')).toBe('abc');
    expect(readCookie('lecturo_session=abc; lecturo_csrf=def', 'missing')).toBeUndefined();
    expect(readCookie('lecturo_session="quoted"', 'lecturo_session')).toBe('quoted');
    expect(readCookie(null, 'lecturo_session')).toBeUndefined();
    expect(readCookie('', 'lecturo_session')).toBeUndefined();
  });

  it('compares CSRF tokens in constant time with length handling', () => {
    expect(constantTimeEqual('abc', 'abc')).toBe(true);
    expect(constantTimeEqual('abc', 'abd')).toBe(false);
    expect(constantTimeEqual('abc', 'abcd')).toBe(false);
    expect(constantTimeEqual('', '')).toBe(true);
    expect(constantTimeEqual('ü', 'ü')).toBe(true);
  });

  it('serializes cookies with the expected attribute order', () => {
    const expires = new Date('2027-01-02T03:04:05.000Z');
    expect(
      serializeCookie({
        name: 'lecturo_session',
        value: 'token',
        expires,
        httpOnly: true,
        secure: true,
        sameSite: 'Lax',
      }),
    ).toBe(
      'lecturo_session=token; Path=/; Expires=Sat, 02 Jan 2027 03:04:05 GMT; HttpOnly; Secure; SameSite=Lax',
    );
    expect(sessionCookieHeaders('t', 'c', expires, false)).toEqual([
      'lecturo_session=t; Path=/; Expires=Sat, 02 Jan 2027 03:04:05 GMT; HttpOnly; SameSite=Lax',
      'lecturo_csrf=c; Path=/; Expires=Sat, 02 Jan 2027 03:04:05 GMT; SameSite=Lax',
    ]);
    expect(clearSessionCookieHeaders(true)).toEqual([
      'lecturo_session=; Path=/; Max-Age=0; HttpOnly; Secure; SameSite=Lax',
      'lecturo_csrf=; Path=/; Max-Age=0; Secure; SameSite=Lax',
    ]);
  });

  it('appends cookies to responses and decodes JSON', async () => {
    const response = withCookies(jsonResponse({ ok: true }, 201), ['a=1', 'b=2']);
    expect(response.status).toBe(201);
    expect(response.headers.getSetCookie()).toEqual(['a=1', 'b=2']);
    expect(await response.json()).toEqual({ ok: true });

    await expect(
      decodeJson(new Request(BASE, { method: 'POST', body: '{"a":1}' })),
    ).resolves.toEqual({ a: 1 });
    await expect(decodeJson(new Request(BASE, { method: 'POST', body: '' }))).rejects.toMatchObject(
      {
        status: 400,
        code: 'invalid_payload',
      },
    );
  });
});
