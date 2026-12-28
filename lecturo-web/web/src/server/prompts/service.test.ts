// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { EmptyPromptError, PromptCapReachedError } from './errors';
import {
  PgPromptRepository,
  type PromptRecord,
  type PromptRepository,
  type Queryable,
} from './repository';
import { PromptService } from './service';

class FakePromptRepository implements PromptRepository {
  created: { userId: string; title: string; body: string } | null = null;
  updateArgs: { userId: string; id: string; title: string | null; body: string | null } | null =
    null;
  createError: Error | null = null;

  async list(): Promise<PromptRecord[]> {
    return [];
  }

  async get(): Promise<PromptRecord> {
    return { id: 'p', title: 't', body: 'b' };
  }

  async create(userId: string, title: string, body: string): Promise<PromptRecord> {
    if (this.createError) throw this.createError;
    this.created = { userId, title, body };
    return { id: 'prompt-1', title, body };
  }

  async update(
    userId: string,
    id: string,
    title: string | null,
    body: string | null,
  ): Promise<PromptRecord> {
    this.updateArgs = { userId, id, title, body };
    return { id, title: title ?? 'old', body: body ?? 'old' };
  }

  async delete(): Promise<void> {}
}

describe('PromptService', () => {
  it('refuses an empty prompt without touching the repository', async () => {
    const repo = new FakePromptRepository();
    const service = new PromptService(repo);
    await expect(service.create('user', '   ', 'body')).rejects.toBeInstanceOf(EmptyPromptError);
    await expect(service.create('user', 'title', '  ')).rejects.toBeInstanceOf(EmptyPromptError);
    expect(repo.created).toBeNull();
  });

  it('passes the cap error through', async () => {
    const repo = new FakePromptRepository();
    repo.createError = new PromptCapReachedError();
    const service = new PromptService(repo);
    await expect(service.create('user', 'Title', 'Body')).rejects.toBeInstanceOf(
      PromptCapReachedError,
    );
  });

  it('stores the original (untrimmed) title and body', async () => {
    const repo = new FakePromptRepository();
    const service = new PromptService(repo);
    const prompt = await service.create('user-1', ' Title ', 'Body');
    expect(prompt).toEqual({ id: 'prompt-1', title: ' Title ', body: 'Body' });
    expect(repo.created).toEqual({ userId: 'user-1', title: ' Title ', body: 'Body' });
  });

  it('passes nil fields through on update', async () => {
    const repo = new FakePromptRepository();
    const service = new PromptService(repo);
    await service.update('user-1', 'prompt-1', 'New', null);
    expect(repo.updateArgs).toEqual({
      userId: 'user-1',
      id: 'prompt-1',
      title: 'New',
      body: null,
    });
  });
});

function fakePool(
  responses: Array<{ rows: Record<string, unknown>[]; rowCount?: number }>,
): Queryable {
  return {
    async query() {
      const next = responses.shift();
      if (!next) throw new Error('unexpected query');
      return next;
    },
  };
}

describe('PgPromptRepository', () => {
  it('maps rows and maps a missing insert row to the cap error', async () => {
    const pool = fakePool([
      { rows: [{ id: 'p1', title: 'T', body: 'B' }] },
      { rows: [], rowCount: 0 },
    ]);
    const repo = new PgPromptRepository(pool);
    expect(await repo.create('u', 'T', 'B')).toEqual({ id: 'p1', title: 'T', body: 'B' });
    await expect(repo.create('u', 'T', 'B')).rejects.toBeInstanceOf(PromptCapReachedError);
  });

  it('maps a missing update row to not found', async () => {
    const repo = new PgPromptRepository(fakePool([{ rows: [], rowCount: 0 }]));
    await expect(repo.update('u', 'missing', 'T', null)).rejects.toMatchObject({
      name: 'PromptNotFoundError',
    });
  });

  it('maps a delete with zero rows affected to not found', async () => {
    const repo = new PgPromptRepository(fakePool([{ rows: [], rowCount: 0 }]));
    await expect(repo.delete('u', 'missing')).rejects.toMatchObject({
      name: 'PromptNotFoundError',
    });
  });

  it('lists prompts in row order', async () => {
    const repo = new PgPromptRepository(
      fakePool([
        {
          rows: [
            { id: 'a', title: 'A', body: '1' },
            { id: 'b', title: 'B', body: '2' },
          ],
        },
      ]),
    );
    expect(await repo.list('u')).toEqual([
      { id: 'a', title: 'A', body: '1' },
      { id: 'b', title: 'B', body: '2' },
    ]);
  });
});
