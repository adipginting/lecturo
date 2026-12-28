import type { Pool } from 'pg';
import { PromptCapReachedError, PromptNotFoundError } from './errors';

/** One saved template. */
export interface PromptRecord {
  readonly id: string;
  readonly title: string;
  readonly body: string;
}

/** The twelve-template cap. */
export const MAX_PROMPTS = 12;

/** The persistence port for the prompt use cases. */
export interface PromptRepository {
  list(userId: string): Promise<PromptRecord[]>;
  get(userId: string, id: string): Promise<PromptRecord>;
  create(userId: string, title: string, body: string): Promise<PromptRecord>;
  update(
    userId: string,
    id: string,
    title: string | null,
    body: string | null,
  ): Promise<PromptRecord>;
  delete(userId: string, id: string): Promise<void>;
}

/** The slice of a pg Pool this repository needs; a test double can satisfy it. */
export interface Queryable {
  query(
    text: string,
    values?: unknown[],
  ): Promise<{ readonly rows: Record<string, unknown>[]; readonly rowCount?: number | null }>;
}

function mapPrompt(row: Record<string, unknown>): PromptRecord {
  return {
    id: String(row['id']),
    title: String(row['title']),
    body: String(row['body']),
  };
}

function scoped(scope: string, error: unknown): Error {
  const message = error instanceof Error ? error.message : String(error);
  return new Error(`${scope}: ${message}`);
}

/** Postgres persistence for saved prompts. */
export class PgPromptRepository implements PromptRepository {
  constructor(private readonly pool: Queryable) {}

  async list(userId: string): Promise<PromptRecord[]> {
    try {
      const result = await this.pool.query(
        `select id::text, title, body from saved_prompts
         where user_id = $1
         order by created_at`,
        [userId],
      );
      return result.rows.map(mapPrompt);
    } catch (error) {
      throw scoped('prompts: list', error);
    }
  }

  async get(userId: string, id: string): Promise<PromptRecord> {
    try {
      const result = await this.pool.query(
        `select id::text, title, body from saved_prompts where user_id = $1 and id = $2`,
        [userId, id],
      );
      const row = result.rows[0];
      if (!row) throw new PromptNotFoundError();
      return mapPrompt(row);
    } catch (error) {
      if (error instanceof PromptNotFoundError) throw error;
      throw scoped('prompts: get', error);
    }
  }

  async create(userId: string, title: string, body: string): Promise<PromptRecord> {
    try {
      const result = await this.pool.query(
        `insert into saved_prompts (user_id, title, body)
         select $1, $2, $3
         where (select count(*) from saved_prompts where user_id = $1) < $4
         returning id::text, title, body`,
        [userId, title, body, MAX_PROMPTS],
      );
      const row = result.rows[0];
      if (!row) throw new PromptCapReachedError();
      return mapPrompt(row);
    } catch (error) {
      if (error instanceof PromptCapReachedError) throw error;
      throw scoped('prompts: create', error);
    }
  }

  async update(
    userId: string,
    id: string,
    title: string | null,
    body: string | null,
  ): Promise<PromptRecord> {
    try {
      const result = await this.pool.query(
        `update saved_prompts
         set title = coalesce($3, title), body = coalesce($4, body)
         where user_id = $1 and id = $2
         returning id::text, title, body`,
        [userId, id, title, body],
      );
      const row = result.rows[0];
      if (!row) throw new PromptNotFoundError();
      return mapPrompt(row);
    } catch (error) {
      if (error instanceof PromptNotFoundError) throw error;
      throw scoped('prompts: update', error);
    }
  }

  async delete(userId: string, id: string): Promise<void> {
    let rowCount: number | null | undefined;
    try {
      const result = await this.pool.query(
        `delete from saved_prompts where user_id = $1 and id = $2`,
        [userId, id],
      );
      rowCount = result.rowCount;
    } catch (error) {
      throw scoped('prompts: delete', error);
    }
    if ((rowCount ?? 0) === 0) throw new PromptNotFoundError();
  }
}

/** Builds the Postgres repository from the server context's pool. */
export function createPromptRepository(pool: Pool): PromptRepository {
  return new PgPromptRepository(pool as unknown as Queryable);
}
