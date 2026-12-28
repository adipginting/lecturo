// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import type { Pool } from 'pg';
import { handleApi } from '../api/index';
import { routes } from '../api/prompts';
import type { ServerContext } from '../api/types';
import { MemoryBlobStore } from '../blob';
import { loadConfig } from '../config';
import type { IdentityService } from '../identity/service';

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

function context(
  pool: unknown,
  blob: MemoryBlobStore | null = new MemoryBlobStore(),
): ServerContext {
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

async function call(
  path: string,
  ctx: ServerContext,
  options: RequestOptions = {},
): Promise<Response> {
  return handleApi(request(path, options), ctx, [...routes]);
}

interface StoredPrompt {
  id: string;
  userId: string;
  title: string;
  body: string;
  order: number;
}

interface QueryResult {
  readonly rows: Record<string, unknown>[];
  readonly rowCount?: number;
}

/** A tiny in-memory stand-in for the saved_prompts queries. */
class FakePromptDb {
  readonly rows: StoredPrompt[] = [];
  private sequence = 0;

  async query(text: string, values: unknown[] = []): Promise<QueryResult> {
    if (text.includes('insert into saved_prompts')) {
      const [userId, title, body, max] = values as [string, string, string, number];
      if (this.rows.filter((row) => row.userId === userId).length >= max) {
        return { rows: [], rowCount: 0 };
      }
      this.sequence += 1;
      const row: StoredPrompt = {
        id: `00000000-0000-7000-8000-${String(this.sequence).padStart(12, '0')}`,
        userId,
        title,
        body,
        order: this.sequence,
      };
      this.rows.push(row);
      return { rows: [this.toRow(row)], rowCount: 1 };
    }
    if (text.includes('update saved_prompts')) {
      const [userId, id, title, body] = values as [string, string, string | null, string | null];
      const row = this.rows.find((candidate) => candidate.userId === userId && candidate.id === id);
      if (!row) return { rows: [], rowCount: 0 };
      if (title !== null) row.title = title;
      if (body !== null) row.body = body;
      return { rows: [this.toRow(row)], rowCount: 1 };
    }
    if (text.includes('delete from saved_prompts')) {
      const [userId, id] = values as [string, string];
      const index = this.rows.findIndex(
        (candidate) => candidate.userId === userId && candidate.id === id,
      );
      if (index < 0) return { rows: [], rowCount: 0 };
      this.rows.splice(index, 1);
      return { rows: [], rowCount: 1 };
    }
    if (text.includes('order by created_at')) {
      const [userId] = values as [string];
      const rows = this.rows
        .filter((row) => row.userId === userId)
        .sort((left, right) => left.order - right.order)
        .map((row) => this.toRow(row));
      return { rows, rowCount: rows.length };
    }
    if (text.includes('where user_id = $1 and id = $2')) {
      const [userId, id] = values as [string, string];
      const row = this.rows.find((candidate) => candidate.userId === userId && candidate.id === id);
      return row ? { rows: [this.toRow(row)], rowCount: 1 } : { rows: [], rowCount: 0 };
    }
    throw new Error(`unexpected SQL in FakePromptDb: ${text}`);
  }

  private toRow(row: StoredPrompt): Record<string, unknown> {
    return { id: row.id, title: row.title, body: row.body };
  }
}

const noDb = {
  error: { code: 'internal_error', message: 'The database is not configured.' },
};

describe('prompt routes: auth and configuration', () => {
  it('requires a signed-in user', async () => {
    const response = await call('/api/v1/prompts', context(new FakePromptDb()), {
      cookie: false,
    });
    expect(response.status).toBe(401);
    expect(await response.json()).toEqual({
      error: { code: 'unauthorized', message: 'You are not signed in.' },
    });
  });

  it('requires the CSRF token for writes', async () => {
    const ctx = context(new FakePromptDb());
    for (const [method, path] of [
      ['POST', '/api/v1/prompts'],
      ['PUT', '/api/v1/prompts/00000000-0000-7000-8000-000000000001'],
      ['DELETE', '/api/v1/prompts/00000000-0000-7000-8000-000000000001'],
    ] as const) {
      const response = await call(path, ctx, {
        method,
        body: method === 'DELETE' ? undefined : { title: 'T', body: 'B' },
        csrf: false,
      });
      expect(response.status, `${method} ${path}`).toBe(403);
      expect(await response.json()).toEqual({
        error: { code: 'csrf_failed', message: 'The CSRF token is missing or invalid.' },
      });
    }
  });

  it('returns 503 when the database is not configured, before decoding JSON', async () => {
    const ctx = context(null);
    const list = await call('/api/v1/prompts', ctx);
    expect(list.status).toBe(503);
    expect(await list.json()).toEqual(noDb);

    const create = await call('/api/v1/prompts', ctx, { method: 'POST', body: '{bad json' });
    expect(create.status).toBe(503);
    expect(await create.json()).toEqual(noDb);
  });
});

describe('prompt routes: CRUD', () => {
  it('lists, creates, updates and deletes prompts', async () => {
    const db = new FakePromptDb();
    const ctx = context(db);

    const empty = await call('/api/v1/prompts', ctx);
    expect(empty.status).toBe(200);
    expect(await empty.json()).toEqual({ items: [] });

    const first = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: 'Summarise', body: 'Summarise this passage.' },
    });
    expect(first.status).toBe(201);
    const created = (await first.json()) as { id: string; title: string; body: string };
    expect(created).toMatchObject({ title: 'Summarise', body: 'Summarise this passage.' });
    expect(created.id).not.toBe('');

    const second = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: 'Explain', body: 'Explain it simply.' },
    });
    expect(second.status).toBe(201);
    const secondPrompt = (await second.json()) as { id: string };

    const list = await call('/api/v1/prompts', ctx);
    expect(list.status).toBe(200);
    expect(await list.json()).toEqual({
      items: [
        { id: created.id, title: 'Summarise', body: 'Summarise this passage.' },
        { id: secondPrompt.id, title: 'Explain', body: 'Explain it simply.' },
      ],
    });

    const update = await call(`/api/v1/prompts/${created.id}`, ctx, {
      method: 'PUT',
      body: { title: 'Summarise briefly' },
    });
    expect(update.status).toBe(200);
    expect(await update.json()).toEqual({
      id: created.id,
      title: 'Summarise briefly',
      body: 'Summarise this passage.',
    });

    const clear = await call(`/api/v1/prompts/${created.id}`, ctx, {
      method: 'PUT',
      body: { title: '', body: null },
    });
    expect(clear.status).toBe(200);
    expect(await clear.json()).toEqual({
      id: created.id,
      title: '',
      body: 'Summarise this passage.',
    });

    const remove = await call(`/api/v1/prompts/${created.id}`, ctx, { method: 'DELETE' });
    expect(remove.status).toBe(204);
    expect(await remove.text()).toBe('');

    const missing = await call(`/api/v1/prompts/${created.id}`, ctx, { method: 'DELETE' });
    expect(missing.status).toBe(404);
    expect(await missing.json()).toEqual({
      error: { code: 'not_found', message: 'That prompt does not exist.' },
    });
  });

  it('validates create input', async () => {
    const ctx = context(new FakePromptDb());

    const missingTitle = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { body: 'Body' },
    });
    expect(missingTitle.status).toBe(422);
    expect(await missingTitle.json()).toEqual({
      error: { code: 'invalid_payload', message: 'A saved prompt needs a title and a body.' },
    });

    const nullBody = await call('/api/v1/prompts', ctx, { method: 'POST', body: null });
    expect(nullBody.status).toBe(422);

    const whitespaceSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const whitespace = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: '   ', body: 'Body' },
    });
    whitespaceSpy.mockRestore();
    expect(whitespace.status).toBe(500);
    expect(await whitespace.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not save the prompt.' },
    });

    const badJson = await call('/api/v1/prompts', ctx, { method: 'POST', body: '{oops' });
    expect(badJson.status).toBe(400);
    expect(await badJson.json()).toEqual({
      error: { code: 'invalid_payload', message: 'The request body is not valid JSON.' },
    });

    const badType = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: 5, body: 'Body' },
    });
    expect(badType.status).toBe(400);

    const arrayBody = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: 'T', body: 'B', extra: [] },
    });
    expect(arrayBody.status).toBe(201);
  });

  it('refuses the thirteenth prompt with prompt_cap_reached', async () => {
    const ctx = context(new FakePromptDb());
    for (let index = 0; index < 12; index += 1) {
      const response = await call('/api/v1/prompts', ctx, {
        method: 'POST',
        body: { title: `Prompt ${index}`, body: `Body ${index}` },
      });
      expect(response.status).toBe(201);
    }
    const capped = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: 'One more', body: 'Body' },
    });
    expect(capped.status).toBe(409);
    expect(await capped.json()).toEqual({
      error: {
        code: 'prompt_cap_reached',
        message: 'You can keep at most twelve saved prompts.',
      },
    });
  });

  it('returns 404 for a missing prompt on update and validates its body', async () => {
    const ctx = context(new FakePromptDb());
    const missing = await call('/api/v1/prompts/00000000-0000-7000-8000-000000000099', ctx, {
      method: 'PUT',
      body: { title: 'Nope' },
    });
    expect(missing.status).toBe(404);
    expect(await missing.json()).toEqual({
      error: { code: 'not_found', message: 'That prompt does not exist.' },
    });

    const badType = await call('/api/v1/prompts/00000000-0000-7000-8000-000000000099', ctx, {
      method: 'PUT',
      body: { body: 5 },
    });
    expect(badType.status).toBe(400);
  });

  it('maps repository failures to 500 with the API messages', async () => {
    const failing = {
      async query(): Promise<QueryResult> {
        throw new Error('connection lost');
      },
    };
    const errorSpy = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    const ctx = context(failing);

    const list = await call('/api/v1/prompts', ctx);
    expect(list.status).toBe(500);
    expect(await list.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not load saved prompts.' },
    });

    const create = await call('/api/v1/prompts', ctx, {
      method: 'POST',
      body: { title: 'T', body: 'B' },
    });
    expect(create.status).toBe(500);
    expect(await create.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not save the prompt.' },
    });

    const update = await call('/api/v1/prompts/some-id', ctx, {
      method: 'PUT',
      body: { title: 'T' },
    });
    expect(update.status).toBe(500);
    expect(await update.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not update the prompt.' },
    });

    const remove = await call('/api/v1/prompts/some-id', ctx, { method: 'DELETE' });
    expect(remove.status).toBe(500);
    expect(await remove.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not delete the prompt.' },
    });
    errorSpy.mockRestore();
  });
});
