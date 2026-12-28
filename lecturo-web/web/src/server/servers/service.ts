import type { Secretbox } from '../secretbox';
import { PgServerSettingsRepository, type Queryable } from './store';
import type {
  ServerCredentials,
  ServerSettings,
  ServerSettingsRepository,
  ServerSettingsUpdate,
} from './types';

/** Server-settings use cases. */
export class ServerSettingsService {
  constructor(private readonly repo: ServerSettingsRepository) {}

  /** Returns the settings, hiding secrets. */
  get(userId: string): Promise<ServerSettings> {
    return this.repo.get(userId);
  }

  /** Applies the given fields; omitted fields stay unchanged. */
  save(userId: string, update: ServerSettingsUpdate): Promise<ServerSettings> {
    return this.repo.save(userId, update);
  }

  /** Returns the decrypted values for server-side calls. */
  credentials(userId: string): Promise<ServerCredentials> {
    return this.repo.credentials(userId);
  }
}

/** Builds the Postgres-backed server-settings service. */
export function createServerSettingsService(
  pool: Queryable,
  box: Secretbox | null,
): ServerSettingsService {
  return new ServerSettingsService(new PgServerSettingsRepository(pool, box));
}

export * from './types';
