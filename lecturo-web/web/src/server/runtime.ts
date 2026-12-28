import type { ServerContext } from './api/types';
import { createBlobStore } from './blob';
import { loadConfig } from './config';
import { openPool, setPool, type Pool } from './db';
import { migrate } from './migrate';
import { Secretbox } from './secretbox';

export interface RuntimeLogger {
  info(message: string): void;
}

export interface CreateRuntimeOptions {
  readonly logger?: RuntimeLogger;
  readonly runMigrations?: boolean;
}

export interface ServerRuntime {
  readonly context: ServerContext;
  close(): Promise<void>;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Composition root: load config, open and ping the pool, migrate, create the
 * blob store (ensuring its bucket), build the secretbox. Failures are thrown
 * with scoped messages ("database: ...", "migrate: ...", "blob: ...",
 * "encryption key: ...") so the entry point can fail fast.
 */
export async function createServerRuntime(
  env: Record<string, string | undefined> = process.env,
  options: CreateRuntimeOptions = {},
): Promise<ServerRuntime> {
  const logger = options.logger ?? console;
  const config = loadConfig(env);

  let pool: Pool | null = null;
  if (config.databaseUrl !== null) {
    try {
      pool = await openPool(config.databaseUrl);
    } catch (error) {
      throw new Error(`database: ${errorMessage(error)}`);
    }
    setPool(pool);
    if (options.runMigrations !== false) {
      try {
        await migrate(pool);
      } catch (error) {
        await pool.end().catch(() => undefined);
        setPool(null);
        throw new Error(`migrate: ${errorMessage(error)}`);
      }
    }
    logger.info('database ready');
  } else {
    logger.info('DATABASE_URL not set; auth endpoints will return 503');
  }

  const blob = createBlobStore(config.blob);
  if (blob) {
    try {
      await blob.ensureBucket();
    } catch (error) {
      if (pool) {
        await pool.end().catch(() => undefined);
        setPool(null);
      }
      throw new Error(`blob: ${errorMessage(error)}`);
    }
    logger.info(
      `blob store ready (endpoint ${config.blob.endpoint}, bucket ${config.blob.bucket})`,
    );
  } else {
    logger.info('BLOB_ENDPOINT not set; blob storage disabled');
  }

  const secretbox = config.encryptionKey ? new Secretbox(config.encryptionKey) : null;
  if (secretbox) logger.info('secret encryption ready');
  else logger.info('LECTURO_ENCRYPTION_KEY not set; storing API keys will return 503');

  const context: ServerContext = { config, pool, blob, secretbox };
  return {
    context,
    async close() {
      if (pool) {
        await pool.end().catch(() => undefined);
        setPool(null);
      }
    },
  };
}

// ---- lazy runtime for the dev resource route (and tests) ----

let runtimePromise: Promise<ServerRuntime> | null = null;

/** Starts the runtime once per process; a failed start is retried on the next call. */
export function getServerRuntime(): Promise<ServerRuntime> {
  if (!runtimePromise) {
    runtimePromise = createServerRuntime().catch((error: unknown) => {
      runtimePromise = null;
      throw error;
    });
  }
  return runtimePromise;
}

/** For tests: forget the cached runtime (does not close the pool). */
export function resetServerRuntimeForTests(): void {
  runtimePromise = null;
}
