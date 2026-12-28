import type { RunStatus, Skill, SkillRun, RemoteSkill } from './types';

/** The slice of a pg Pool (or test double) the store uses. */
export interface Queryable {
  query(text: string, values?: unknown[]): Promise<{ rows: Record<string, unknown>[] }>;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function text(value: unknown): string {
  return value === null || value === undefined ? '' : String(value);
}

function isoDate(value: unknown): string {
  return value instanceof Date ? value.toISOString() : new Date(String(value)).toISOString();
}

const columns = `id::text, skill_id, name, description, author, version, scope, trigger, prompt, price, enabled`;

/** Postgres-backed skills and runs. */
export class PgSkillStore {
  constructor(private readonly pool: Queryable) {}

  /** Returns the user's installed skills, by name. */
  async list(userId: string): Promise<Skill[]> {
    let rows: Record<string, unknown>[];
    try {
      const result = await this.pool.query(
        `select ${columns} from skills where user_id = $1 order by lower(name)`,
        [userId],
      );
      rows = result.rows;
    } catch (error) {
      throw new Error(`skills: list: ${errorMessage(error)}`, { cause: error });
    }
    return rows.map((row) => ({
      id: text(row['id']),
      skillId: text(row['skill_id']),
      name: text(row['name']),
      description: text(row['description']),
      author: text(row['author']),
      version: text(row['version']),
      scope: text(row['scope']),
      trigger: text(row['trigger']),
      prompt: text(row['prompt']),
      price: text(row['price']),
      enabled: row['enabled'] === true,
    }));
  }

  /** Stores a marketplace skill, updating one already installed. */
  async install(userId: string, skill: RemoteSkill): Promise<void> {
    try {
      await this.pool.query(
        `insert into skills (user_id, skill_id, name, description, author, version, scope, trigger, prompt, price)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         on conflict (user_id, skill_id) do update set
           name = excluded.name, description = excluded.description, author = excluded.author,
           version = excluded.version, scope = excluded.scope, trigger = excluded.trigger,
           prompt = excluded.prompt, price = excluded.price`,
        [
          userId,
          skill.skillId,
          skill.name,
          skill.description,
          skill.author,
          skill.version,
          skill.scope,
          skill.trigger,
          skill.prompt,
          skill.price,
        ],
      );
    } catch (error) {
      throw new Error(`skills: install: ${errorMessage(error)}`, { cause: error });
    }
  }

  /** Removes an installed skill. */
  async uninstall(userId: string, skillId: string): Promise<void> {
    try {
      await this.pool.query(`delete from skills where user_id = $1 and skill_id = $2`, [
        userId,
        skillId,
      ]);
    } catch (error) {
      throw new Error(`skills: uninstall: ${errorMessage(error)}`, { cause: error });
    }
  }

  /** Toggles a skill. */
  async setEnabled(userId: string, skillId: string, enabled: boolean): Promise<void> {
    try {
      await this.pool.query(`update skills set enabled = $3 where user_id = $1 and skill_id = $2`, [
        userId,
        skillId,
        enabled,
      ]);
    } catch (error) {
      throw new Error(`skills: enable: ${errorMessage(error)}`, { cause: error });
    }
  }

  /** Records a run and returns its id. */
  async addRun(
    userId: string,
    skill: Pick<Skill, 'skillId' | 'name'>,
    documentId: string | null,
  ): Promise<string> {
    try {
      const result = await this.pool.query(
        `insert into skill_runs (user_id, skill_id, skill_name, document_id, status)
         values ($1, $2, $3, $4, 'running')
         returning id::text`,
        [userId, skill.skillId, skill.name, documentId],
      );
      const row = result.rows[0];
      if (!row) throw new Error('insert returned no row');
      return text(row['id']);
    } catch (error) {
      throw new Error(`skills: add run: ${errorMessage(error)}`, { cause: error });
    }
  }

  /** Records a run's outcome. */
  async completeRun(
    userId: string,
    runId: string,
    status: RunStatus,
    result: string,
    errText: string,
  ): Promise<void> {
    try {
      await this.pool.query(
        `update skill_runs set status = $3, result = $4, error = $5 where user_id = $1 and id = $2`,
        [userId, runId, status, result, errText],
      );
    } catch (error) {
      throw new Error(`skills: complete run: ${errorMessage(error)}`, { cause: error });
    }
  }

  /** Returns recent runs, optionally for one document. */
  async listRuns(userId: string, documentId: string | null): Promise<SkillRun[]> {
    let rows: Record<string, unknown>[];
    try {
      const result = await this.pool.query(
        `select id::text, skill_id, skill_name, document_id::text, status, result, error, created_at
         from skill_runs
         where user_id = $1 and ($2::uuid is null or document_id = $2)
         order by created_at desc limit 50`,
        [userId, documentId],
      );
      rows = result.rows;
    } catch (error) {
      throw new Error(`skills: list runs: ${errorMessage(error)}`, { cause: error });
    }
    return rows.map((row) => ({
      id: text(row['id']),
      skillId: text(row['skill_id']),
      skillName: text(row['skill_name']),
      documentId:
        row['document_id'] === null || row['document_id'] === undefined
          ? null
          : text(row['document_id']),
      status: text(row['status']) as RunStatus,
      result: text(row['result']),
      error: text(row['error']),
      createdAt: isoDate(row['created_at']),
    }));
  }
}
