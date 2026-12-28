import pg from 'pg';
import type { Pool, PoolConfig } from 'pg';
import type { Config } from './config';

const { Pool: PgPool } = pg;

export type { Pool } from 'pg';

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Pool settings for a DSN: bounded connections with a
 * one-hour maximum connection lifetime.
 */
export function poolConfigFromUrl(connectionString: string): PoolConfig {
  return {
    connectionString,
    max: 10,
    idleTimeoutMillis: 30_000,
    connectionTimeoutMillis: 5_000,
    maxLifetimeSeconds: 3600,
  };
}

/**
 * Creates a pg Pool without connecting. Parses the DSN first, like startup does:
 * malformed DSNs throw `parse database url: ...`.
 */
export function createPool(connectionString: string): Pool {
  const trimmed = connectionString.trim();
  if (trimmed === '') {
    throw new Error('parse database url: empty connection string');
  }
  // pg accepts URLs and libpq key/value DSNs; reject obviously wrong strings early.
  if (!/^postgres(ql)?:\/\//i.test(trimmed) && !trimmed.includes('=')) {
    throw new Error('parse database url: scheme must be postgres:// or postgresql://');
  }
  try {
    return new PgPool(poolConfigFromUrl(connectionString));
  } catch (error) {
    throw new Error(`parse database url: ${errorMessage(error)}`);
  }
}

/** Pings the database with `select 1`, bounded by a timeout. */
export async function pingPool(pool: Pick<Pool, 'query'>, timeoutMs = 5_000): Promise<void> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      pool.query('select 1'),
      new Promise<never>((_, reject) => {
        timer = setTimeout(() => reject(new Error(`timeout after ${timeoutMs}ms`)), timeoutMs);
        timer.unref?.();
      }),
    ]);
  } finally {
    if (timer) clearTimeout(timer);
  }
}

/**
 * Connects to Postgres and verifies the connection with a 5s ping, matching
 * Error scopes for opening a pool (`parse database url:`, `connect:`, `ping:`).
 */
export async function openPool(connectionString: string): Promise<Pool> {
  let pool: Pool;
  try {
    pool = createPool(connectionString);
  } catch (error) {
    throw new Error(errorMessage(error));
  }
  try {
    await pingPool(pool, 5_000);
  } catch (error) {
    await pool.end().catch(() => undefined);
    throw new Error(`ping: ${errorMessage(error)}`);
  }
  return pool;
}

/** Creates the pool a config calls for, or null without DATABASE_URL. */
export function createPoolFromConfig(config: Pick<Config, 'databaseUrl'>): Pool | null {
  return config.databaseUrl === null ? null : createPool(config.databaseUrl);
}

// ---- process-wide pool (the composition root's pool, exposed for feature modules) ----

let sharedPool: Pool | null = null;

/** The process-wide pool created at server startup, or null when no DB is configured. */
export function getPool(): Pool | null {
  return sharedPool;
}

/** Registers the process-wide pool (called by the server runtime). */
export function setPool(pool: Pool | null): void {
  sharedPool = pool;
}
