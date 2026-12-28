import type { Pool } from 'pg';
import { migrations as embeddedMigrations, type Migration } from './migrations';

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Applies every migration not yet recorded in `schema_migrations`, in filename
 * order, each inside its own transaction. Idempotent: applied versions are
 * skipped by name.
 */
export async function migrate(
  pool: Pool,
  list: readonly Migration[] = embeddedMigrations,
): Promise<void> {
  try {
    await pool.query(`
      create table if not exists schema_migrations (
        version    text primary key,
        applied_at timestamptz not null default now()
      )`);
  } catch (error) {
    throw new Error(`create schema_migrations: ${errorMessage(error)}`);
  }

  const ordered = [...list].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));

  for (const migration of ordered) {
    let applied = false;
    try {
      const result = await pool.query(
        `select exists(select 1 from schema_migrations where version = $1) as applied`,
        [migration.name],
      );
      applied = result.rows[0]?.['applied'] === true;
    } catch (error) {
      throw new Error(`check ${migration.name}: ${errorMessage(error)}`);
    }
    if (applied) continue;

    let client;
    try {
      client = await pool.connect();
    } catch (error) {
      throw new Error(`begin ${migration.name}: ${errorMessage(error)}`);
    }

    try {
      try {
        await client.query('begin');
        await client.query(migration.sql);
        await client.query(`insert into schema_migrations (version) values ($1)`, [migration.name]);
        await client.query('commit');
      } catch (error) {
        try {
          await client.query('rollback');
        } catch {
          /* keep the original failure */
        }
        throw new Error(`apply ${migration.name}: ${errorMessage(error)}`);
      }
    } finally {
      client.release();
    }
  }
}
