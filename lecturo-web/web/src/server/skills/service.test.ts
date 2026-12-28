// @vitest-environment node
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Pool } from 'pg';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { loadConfig } from '../config';
import { HttpError } from '../api/http';
import { routes } from '../api/skills';
import type { RequestContext, ServerContext } from '../api/types';
import { PgSkillStore, type Queryable } from './store';

class FakeSkillsDb implements Queryable {
  skillRows: Record<string, unknown>[] = [];
  runRows: Record<string, unknown>[] = [];
  readonly calls: { text: string; values: unknown[] }[] = [];
  failOn: ((text: string) => Error | null) | null = null;

  async query(text: string, values: unknown[] = []): Promise<{ rows: Record<string, unknown>[] }> {
    this.calls.push({ text, values });
    const failure = this.failOn?.(text);
    if (failure) throw failure;
    if (text.includes('insert into skills')) return { rows: [] };
    if (text.includes('insert into skill_runs')) return { rows: [{ id: 'run-1' }] };
    if (text.includes('update skill_runs')) return { rows: [] };
    if (text.includes('from skills where')) return { rows: this.skillRows };
    if (text.includes('from skill_runs')) return { rows: this.runRows };
    return { rows: [] };
  }
}

const skillRow = {
  id: '01900000-0000-7000-8000-000000000001',
  skill_id: 'starter.summary',
  name: 'Summarise',
  description: 'A summary',
  author: 'Lecturo',
  version: '1',
  scope: 'book',
  trigger: 'manual',
  prompt: 'Summarise {{book}}',
  price: '',
  enabled: true,
};

describe('PgSkillStore', () => {
  it('lists installed skills by name and maps every column', async () => {
    const db = new FakeSkillsDb();
    db.skillRows = [skillRow];
    const store = new PgSkillStore(db);
    await expect(store.list('u1')).resolves.toEqual([
      {
        id: skillRow.id,
        skillId: 'starter.summary',
        name: 'Summarise',
        description: 'A summary',
        author: 'Lecturo',
        version: '1',
        scope: 'book',
        trigger: 'manual',
        prompt: 'Summarise {{book}}',
        price: '',
        enabled: true,
      },
    ]);
    expect(db.calls[0]?.text).toContain('order by lower(name)');
    expect(db.calls[0]?.values).toEqual(['u1']);

    db.skillRows = [];
    await expect(store.list('u1')).resolves.toEqual([]);
  });

  it('installs a marketplace skill with an upsert of the writable columns', async () => {
    const db = new FakeSkillsDb();
    await new PgSkillStore(db).install('u1', {
      skillId: 'a',
      name: 'A',
      description: 'd',
      author: 'Ada',
      version: '2',
      scope: 'conversation',
      trigger: 'on-save',
      prompt: 'Do {{book}}',
      price: '$5',
    });
    expect(db.calls[0]?.text).toContain('on conflict (user_id, skill_id) do update');
    expect(db.calls[0]?.text).not.toContain('enabled = excluded');
    expect(db.calls[0]?.values).toEqual([
      'u1',
      'a',
      'A',
      'd',
      'Ada',
      '2',
      'conversation',
      'on-save',
      'Do {{book}}',
      '$5',
    ]);
  });

  it('uninstalls and toggles by skill id scoped to the user', async () => {
    const db = new FakeSkillsDb();
    const store = new PgSkillStore(db);
    await store.uninstall('u1', 'a');
    await store.setEnabled('u1', 'a', false);
    expect(db.calls[0]?.values).toEqual(['u1', 'a']);
    expect(db.calls[0]?.text).toContain('delete from skills where user_id = $1 and skill_id = $2');
    expect(db.calls[1]?.values).toEqual(['u1', 'a', false]);
    expect(db.calls[1]?.text).toContain('update skills set enabled = $3');
  });

  it('records and completes runs', async () => {
    const db = new FakeSkillsDb();
    const store = new PgSkillStore(db);
    await expect(store.addRun('u1', { skillId: 'a', name: 'A' }, 'doc-1')).resolves.toBe('run-1');
    expect(db.calls[0]?.values).toEqual(['u1', 'a', 'A', 'doc-1']);
    expect(db.calls[0]?.text).toContain("values ($1, $2, $3, $4, 'running')");

    await store.completeRun('u1', 'run-1', 'done', 'result', '');
    expect(db.calls[1]?.values).toEqual(['u1', 'run-1', 'done', 'result', '']);
    expect(db.calls[1]?.text).toContain('update skill_runs set status = $3');
  });

  it('lists recent runs, optionally for one document, with ISO timestamps', async () => {
    const db = new FakeSkillsDb();
    db.runRows = [
      {
        id: 'run-1',
        skill_id: 'a',
        skill_name: 'A',
        document_id: null,
        status: 'done',
        result: 'ok',
        error: '',
        created_at: new Date('2026-02-03T04:05:06.789Z'),
      },
      {
        id: 'run-2',
        skill_id: 'b',
        skill_name: 'B',
        document_id: 'doc-1',
        status: 'failed',
        result: '',
        error: 'boom',
        created_at: '2026-02-04T00:00:00.000Z',
      },
    ];
    const store = new PgSkillStore(db);
    const runs = await store.listRuns('u1', 'doc-1');
    expect(runs).toEqual([
      {
        id: 'run-1',
        skillId: 'a',
        skillName: 'A',
        documentId: null,
        status: 'done',
        result: 'ok',
        error: '',
        createdAt: '2026-02-03T04:05:06.789Z',
      },
      {
        id: 'run-2',
        skillId: 'b',
        skillName: 'B',
        documentId: 'doc-1',
        status: 'failed',
        result: '',
        error: 'boom',
        createdAt: '2026-02-04T00:00:00.000Z',
      },
    ]);
    expect(db.calls[0]?.values).toEqual(['u1', 'doc-1']);
    expect(db.calls[0]?.text).toContain('($2::uuid is null or document_id = $2)');
    expect(db.calls[0]?.text).toContain('order by created_at desc limit 50');
  });

  it('wraps database failures with the operation scope', async () => {
    const db = new FakeSkillsDb();
    db.failOn = () => new Error('connection lost');
    await expect(new PgSkillStore(db).list('u1')).rejects.toThrow('skills: list: connection lost');
  });
});

function context(
  db: FakeSkillsDb,
  options: {
    method?: string;
    body?: string;
    query?: string;
    params?: Record<string, string>;
    pool?: boolean;
    user?: boolean;
  } = {},
): RequestContext {
  const method = options.method ?? 'GET';
  const pathname = `/api/v1/skills${options.query ? `?${options.query}` : ''}`;
  const request = new Request(`http://localhost${pathname}`, {
    method,
    ...(options.body === undefined
      ? {}
      : { body: options.body, headers: { 'content-type': 'application/json' } }),
  });
  const ctx: ServerContext = {
    config: loadConfig({}),
    pool: options.pool === false ? null : (db as unknown as Pool),
    blob: null,
    secretbox: null,
    identity: null,
  };
  return {
    request,
    url: new URL(request.url),
    params: options.params ?? {},
    ctx,
    user:
      options.user === false
        ? null
        : { id: 'u1', email: 'reader@example.com', createdAt: '2026-01-01T00:00:00.000Z' },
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

let marketplace: Server;
let marketplaceUrl = '';

beforeAll(async () => {
  marketplace = createServer((request, response) => {
    if (request.url === '/catalog.json') {
      response.writeHead(200, { 'content-type': 'application/json' });
      response.end(
        JSON.stringify({
          skills: [
            {
              id: 'summarize',
              name: 'Summarize',
              template: 'Summarize {{book}}',
              price: 'free',
              scope: 'book',
            },
            {
              id: 'premium',
              name: 'Premium',
              template: 'Deep dive {{book}}',
              price: '$5',
            },
            { id: 'invalid', name: 'Missing template' },
          ],
        }),
      );
      return;
    }
    response.writeHead(500);
    response.end('nope');
  });
  await new Promise<void>((resolve) => marketplace.listen(0, '127.0.0.1', resolve));
  const address = marketplace.address() as AddressInfo;
  marketplaceUrl = `http://127.0.0.1:${address.port}`;
});

afterAll(async () => {
  await new Promise<void>((resolve) => marketplace.close(() => resolve()));
});

describe('skills API', () => {
  it('declares the auth requirements', () => {
    expect(routes.map((r) => [r.method, r.pattern, r.auth])).toEqual([
      ['GET', '/api/v1/skills', 'user'],
      ['GET', '/api/v1/skills/runs', 'user'],
      ['POST', '/api/v1/skills/browse', 'csrf'],
      ['POST', '/api/v1/skills', 'csrf'],
      ['PATCH', '/api/v1/skills/:id', 'csrf'],
      ['DELETE', '/api/v1/skills/:id', 'csrf'],
    ]);
  });

  it('lists installed skills', async () => {
    const db = new FakeSkillsDb();
    db.skillRows = [skillRow];
    const response = await route('GET', '/api/v1/skills').handler(context(db));
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      items: [
        {
          id: skillRow.id,
          skillId: 'starter.summary',
          name: 'Summarise',
          description: 'A summary',
          author: 'Lecturo',
          version: '1',
          scope: 'book',
          trigger: 'manual',
          prompt: 'Summarise {{book}}',
          price: '',
          enabled: true,
        },
      ],
    });

    db.skillRows = [];
    const empty = await route('GET', '/api/v1/skills').handler(context(db));
    expect(await empty.json()).toEqual({ items: [] });
  });

  it('lists runs with and without a document filter', async () => {
    const db = new FakeSkillsDb();
    db.runRows = [
      {
        id: 'run-1',
        skill_id: 'a',
        skill_name: 'A',
        document_id: 'doc-1',
        status: 'done',
        result: 'ok',
        error: '',
        created_at: new Date('2026-02-03T04:05:06.789Z'),
      },
    ];
    const filtered = await route('GET', '/api/v1/skills/runs').handler(
      context(db, { query: 'documentId=doc-1' }),
    );
    expect(await filtered.json()).toEqual({
      items: [
        {
          id: 'run-1',
          skillId: 'a',
          skillName: 'A',
          documentId: 'doc-1',
          status: 'done',
          result: 'ok',
          error: '',
          createdAt: '2026-02-03T04:05:06.789Z',
        },
      ],
    });
    expect(db.calls[0]?.values).toEqual(['u1', 'doc-1']);

    await route('GET', '/api/v1/skills/runs').handler(context(db));
    expect(db.calls[1]?.values).toEqual(['u1', null]);
    await route('GET', '/api/v1/skills/runs').handler(context(db, { query: 'documentId=' }));
    expect(db.calls[2]?.values).toEqual(['u1', null]);
  });

  it('browses a marketplace URL server-side and flags paid skills', async () => {
    const db = new FakeSkillsDb();
    const response = await route('POST', '/api/v1/skills/browse').handler(
      context(db, {
        method: 'POST',
        body: JSON.stringify({ url: `${marketplaceUrl}/catalog.json` }),
      }),
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      items: [
        {
          id: 'summarize',
          name: 'Summarize',
          description: '',
          author: '',
          version: '',
          scope: 'book',
          trigger: 'manual',
          prompt: 'Summarize {{book}}',
          price: 'free',
          paid: false,
        },
        {
          id: 'premium',
          name: 'Premium',
          description: '',
          author: '',
          version: '',
          scope: 'book',
          trigger: 'manual',
          prompt: 'Deep dive {{book}}',
          price: '$5',
          paid: true,
        },
      ],
    });
  });

  it('maps marketplace failures and bad bodies to API statuses', async () => {
    const db = new FakeSkillsDb();
    const upstream = await route('POST', '/api/v1/skills/browse')
      .handler(
        context(db, {
          method: 'POST',
          body: JSON.stringify({ url: `${marketplaceUrl}/broken` }),
        }),
      )
      .catch((caught: unknown) => caught);
    expect(upstream).toBeInstanceOf(HttpError);
    expect(upstream).toMatchObject({
      status: 502,
      code: 'upstream_failed',
      message: 'Could not reach the marketplace.',
    });

    for (const body of ['{"url":5}', '[]', '"url"']) {
      const error = await route('POST', '/api/v1/skills/browse')
        .handler(context(db, { method: 'POST', body }))
        .catch((caught: unknown) => caught);
      expect(error).toMatchObject({ status: 400, code: 'invalid_payload' });
    }
  });

  it('installs a catalog entry and validates the id', async () => {
    const db = new FakeSkillsDb();
    const response = await route('POST', '/api/v1/skills').handler(
      context(db, {
        method: 'POST',
        body: JSON.stringify({
          id: 'a',
          name: 'A',
          description: 'd',
          author: 'Ada',
          version: '2',
          scope: 'conversation',
          trigger: 'on-save',
          prompt: 'Do {{book}}',
          price: '$5',
          paid: true,
        }),
      }),
    );
    expect(response.status).toBe(204);
    expect(await response.text()).toBe('');
    expect(db.calls[0]?.values).toEqual([
      'u1',
      'a',
      'A',
      'd',
      'Ada',
      '2',
      'conversation',
      'on-save',
      'Do {{book}}',
      '$5',
    ]);

    const missingId = await route('POST', '/api/v1/skills')
      .handler(context(db, { method: 'POST', body: JSON.stringify({ name: 'A' }) }))
      .catch((caught: unknown) => caught);
    expect(missingId).toMatchObject({
      status: 422,
      code: 'invalid_payload',
      message: 'A skill needs an id.',
    });
  });

  it('rejects wrong types when installing and maps store failures to 500', async () => {
    const db = new FakeSkillsDb();
    const wrong = await route('POST', '/api/v1/skills')
      .handler(
        context(db, {
          method: 'POST',
          body: JSON.stringify({ id: 'a', name: 5 }),
        }),
      )
      .catch((caught: unknown) => caught);
    expect(wrong).toMatchObject({ status: 400, code: 'invalid_payload' });

    db.failOn = () => new Error('db down');
    const failed = await route('POST', '/api/v1/skills')
      .handler(context(db, { method: 'POST', body: JSON.stringify({ id: 'a' }) }))
      .catch((caught: unknown) => caught);
    expect(failed).toMatchObject({
      status: 500,
      code: 'internal_error',
      message: 'Could not install the skill.',
    });
  });

  it('enables/disables and uninstalls by skill id', async () => {
    const db = new FakeSkillsDb();
    const disabled = await route('PATCH', '/api/v1/skills/:id').handler(
      context(db, {
        method: 'PATCH',
        body: JSON.stringify({ enabled: false }),
        params: { id: 'a' },
      }),
    );
    expect(disabled.status).toBe(204);
    expect(db.calls[0]?.values).toEqual(['u1', 'a', false]);

    // The `enabled` field is a bool, so a missing/null value means false.
    const missing = await route('PATCH', '/api/v1/skills/:id').handler(
      context(db, { method: 'PATCH', body: '{}', params: { id: 'a' } }),
    );
    expect(missing.status).toBe(204);
    expect(db.calls[1]?.values).toEqual(['u1', 'a', false]);

    const wrong = await route('PATCH', '/api/v1/skills/:id')
      .handler(
        context(db, {
          method: 'PATCH',
          body: JSON.stringify({ enabled: 'no' }),
          params: { id: 'a' },
        }),
      )
      .catch((caught: unknown) => caught);
    expect(wrong).toMatchObject({ status: 400, code: 'invalid_payload' });

    const deleted = await route('DELETE', '/api/v1/skills/:id').handler(
      context(db, { method: 'DELETE', params: { id: 'a' } }),
    );
    expect(deleted.status).toBe(204);
    expect(db.calls.at(-1)?.values).toEqual(['u1', 'a']);
  });

  it('maps store failures on toggle/delete/runs to 500 and requires a pool', async () => {
    const db = new FakeSkillsDb();
    db.failOn = () => new Error('db down');
    for (const [method, pattern, options] of [
      ['PATCH', '/api/v1/skills/:id', { body: '{"enabled":true}', params: { id: 'a' } }],
      ['DELETE', '/api/v1/skills/:id', { params: { id: 'a' } }],
      ['GET', '/api/v1/skills/runs', {}],
    ] as const) {
      const error = await route(method, pattern)
        .handler(context(db, { method, ...options }))
        .catch((caught: unknown) => caught);
      expect(error).toMatchObject({ status: 500, code: 'internal_error' });
    }

    const noPool = await route('GET', '/api/v1/skills')
      .handler(context(new FakeSkillsDb(), { pool: false }))
      .catch((caught: unknown) => caught);
    expect(noPool).toMatchObject({
      status: 503,
      code: 'internal_error',
      message: 'The database is not configured.',
    });
  });
});
