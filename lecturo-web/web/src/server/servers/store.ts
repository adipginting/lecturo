import type { Secretbox } from '../secretbox';
import {
  EncryptionUnavailableError,
  type ServerCredentials,
  type ServerSettings,
  type ServerSettingsRepository,
  type ServerSettingsUpdate,
} from './types';

/** The slice of a pg Pool (or test double) the repository uses. */
export interface Queryable {
  query(text: string, values?: unknown[]): Promise<{ rows: Record<string, unknown>[] }>;
}

interface StoredRow {
  readonly calibreUrl: string | null;
  readonly calibreUser: string | null;
  readonly calibrePasswordEnc: Buffer | null;
  readonly zoteroUserId: string | null;
  readonly zoteroApiKeyEnc: Buffer | null;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function nullableString(value: unknown): string | null {
  return value === null || value === undefined ? null : String(value);
}

function nullableBuffer(value: unknown): Buffer | null {
  if (value === null || value === undefined) return null;
  if (Buffer.isBuffer(value)) return value;
  if (value instanceof Uint8Array) return Buffer.from(value);
  return Buffer.from(String(value));
}

function nilIfEmpty(value: string): string | null {
  return value === '' ? null : value;
}

/**
 * Postgres-backed server settings: non-secret values are plain text columns and
 * the Calibre password / Zotero API key are sealed with AES-256-GCM.
 */
export class PgServerSettingsRepository implements ServerSettingsRepository {
  constructor(
    private readonly pool: Queryable,
    private readonly box: Secretbox | null,
  ) {}

  async get(userId: string): Promise<ServerSettings> {
    let rows: Record<string, unknown>[];
    try {
      const result = await this.pool.query(
        `select calibre_url, calibre_user,
                (calibre_password_enc is not null) as has_calibre_password,
                zotero_user_id,
                (zotero_api_key_enc is not null) as has_zotero_key
         from server_settings where user_id = $1`,
        [userId],
      );
      rows = result.rows;
    } catch (error) {
      throw new Error(`servers: get: ${errorMessage(error)}`, { cause: error });
    }
    const row = rows[0];
    if (!row) {
      return {
        calibreUrl: '',
        calibreUser: '',
        hasCalibrePassword: false,
        zoteroUserId: '',
        hasZoteroKey: false,
      };
    }
    return {
      calibreUrl: nullableString(row['calibre_url']) ?? '',
      calibreUser: nullableString(row['calibre_user']) ?? '',
      hasCalibrePassword: row['has_calibre_password'] === true,
      zoteroUserId: nullableString(row['zotero_user_id']) ?? '',
      hasZoteroKey: row['has_zotero_key'] === true,
    };
  }

  async save(userId: string, upd: ServerSettingsUpdate): Promise<ServerSettings> {
    let row: StoredRow;
    try {
      const result = await this.pool.query(
        `select calibre_url, calibre_user, calibre_password_enc, zotero_user_id, zotero_api_key_enc
         from server_settings where user_id = $1`,
        [userId],
      );
      const found = result.rows[0];
      row = found
        ? {
            calibreUrl: nullableString(found['calibre_url']),
            calibreUser: nullableString(found['calibre_user']),
            calibrePasswordEnc: nullableBuffer(found['calibre_password_enc']),
            zoteroUserId: nullableString(found['zotero_user_id']),
            zoteroApiKeyEnc: nullableBuffer(found['zotero_api_key_enc']),
          }
        : {
            calibreUrl: null,
            calibreUser: null,
            calibrePasswordEnc: null,
            zoteroUserId: null,
            zoteroApiKeyEnc: null,
          };
    } catch (error) {
      throw new Error(`servers: load: ${errorMessage(error)}`, { cause: error });
    }

    let calibreUrl = row.calibreUrl;
    let calibreUser = row.calibreUser;
    let zoteroUserId = row.zoteroUserId;
    let calibrePasswordEnc = row.calibrePasswordEnc;
    let zoteroApiKeyEnc = row.zoteroApiKeyEnc;

    if (upd.calibreUrl !== undefined) calibreUrl = nilIfEmpty(upd.calibreUrl);
    if (upd.calibreUser !== undefined) calibreUser = nilIfEmpty(upd.calibreUser);
    if (upd.zoteroUserId !== undefined) zoteroUserId = nilIfEmpty(upd.zoteroUserId);

    if (upd.calibrePassword !== undefined) {
      calibrePasswordEnc = upd.calibrePassword === '' ? null : this.seal(upd.calibrePassword);
    }
    if (upd.zoteroApiKey !== undefined) {
      zoteroApiKeyEnc = upd.zoteroApiKey === '' ? null : this.seal(upd.zoteroApiKey);
    }

    try {
      await this.pool.query(
        `insert into server_settings
           (user_id, calibre_url, calibre_user, calibre_password_enc, zotero_user_id, zotero_api_key_enc, updated_at)
         values ($1, $2, $3, $4, $5, $6, now())
         on conflict (user_id) do update set
           calibre_url = excluded.calibre_url,
           calibre_user = excluded.calibre_user,
           calibre_password_enc = excluded.calibre_password_enc,
           zotero_user_id = excluded.zotero_user_id,
           zotero_api_key_enc = excluded.zotero_api_key_enc,
           updated_at = now()`,
        [userId, calibreUrl, calibreUser, calibrePasswordEnc, zoteroUserId, zoteroApiKeyEnc],
      );
    } catch (error) {
      throw new Error(`servers: save: ${errorMessage(error)}`, { cause: error });
    }
    return this.get(userId);
  }

  async credentials(userId: string): Promise<ServerCredentials> {
    let found: Record<string, unknown> | undefined;
    try {
      const result = await this.pool.query(
        `select calibre_url, calibre_user, calibre_password_enc, zotero_user_id, zotero_api_key_enc
         from server_settings where user_id = $1`,
        [userId],
      );
      found = result.rows[0];
    } catch (error) {
      throw new Error(`servers: credentials: ${errorMessage(error)}`, { cause: error });
    }

    const calibrePasswordEnc = nullableBuffer(found?.['calibre_password_enc']);
    const zoteroApiKeyEnc = nullableBuffer(found?.['zotero_api_key_enc']);
    return {
      calibreUrl: nullableString(found?.['calibre_url']) ?? '',
      calibreUser: nullableString(found?.['calibre_user']) ?? '',
      calibrePassword:
        calibrePasswordEnc && calibrePasswordEnc.length > 0 ? this.open(calibrePasswordEnc) : '',
      zoteroUserId: nullableString(found?.['zotero_user_id']) ?? '',
      zoteroApiKey: zoteroApiKeyEnc && zoteroApiKeyEnc.length > 0 ? this.open(zoteroApiKeyEnc) : '',
    };
  }

  private seal(plaintext: string): Buffer {
    if (!this.box) throw new EncryptionUnavailableError();
    return this.box.seal(Buffer.from(plaintext, 'utf8'));
  }

  private open(sealed: Uint8Array): string {
    if (!this.box) throw new EncryptionUnavailableError();
    return this.box.open(sealed).toString('utf8');
  }
}
