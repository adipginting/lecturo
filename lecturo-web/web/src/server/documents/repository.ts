import type { Pool } from 'pg';
import { detectImportFormat } from '../../domain/import-sniffing';
import { uuidV7 } from '../../domain/uuidv7';
import type { BlobBody, BlobStore } from '../blob';
import { decodeDocumentCursor, encodeDocumentCursor } from './cursor';
import { DocumentNotFoundError, NotABookError } from './errors';
import { contentTypeForDocumentFormat } from './format';

/** One library document as the API returns it (timestamps are ISO strings). */
export interface DocumentRecord {
  readonly id: string;
  readonly title: string;
  readonly format: string;
  readonly locator: string | null;
  readonly byteSize: number | null;
  readonly source: string | null;
  readonly remoteId: string | null;
  readonly createdAt: string;
  readonly updatedAt: string;
}

export interface CreateDocumentInput {
  readonly userId: string;
  readonly title: string;
  readonly data: Uint8Array;
  readonly source?: string | null;
  readonly remoteId?: string | null;
}

export interface DocumentPage {
  readonly items: readonly DocumentRecord[];
  readonly nextCursor: string | null;
}

export interface OpenedDocument {
  readonly body: BlobBody;
  readonly contentType: string;
}

/** The persistence port for the document use cases. */
export interface DocumentRepository {
  list(userId: string, limit: number, cursor: string): Promise<DocumentPage>;
  create(input: CreateDocumentInput): Promise<DocumentRecord>;
  get(userId: string, id: string): Promise<DocumentRecord>;
  open(userId: string, id: string): Promise<OpenedDocument>;
  updatePosition(userId: string, id: string, locator: string): Promise<void>;
  delete(userId: string, id: string): Promise<void>;
  downloadedIds(
    userId: string,
    source: string,
    remoteIds: readonly string[],
  ): Promise<Map<string, string>>;
}

/** The slice of a pg Pool this repository needs; a test double can satisfy it. */
export interface Queryable {
  query(
    text: string,
    values?: unknown[],
  ): Promise<{ readonly rows: Record<string, unknown>[]; readonly rowCount?: number | null }>;
}

const DOCUMENT_COLUMNS =
  'id::text, title, format, locator, byte_size, source, remote_id, created_at, updated_at';

/** Cursor timestamp as RFC3339Nano from Postgres, not truncated to ms. */
const UPDATED_AT_CURSOR = `to_char(updated_at at time zone 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"Z"') as updated_at_cursor`;

function iso(value: unknown): string {
  return value instanceof Date ? value.toISOString() : new Date(String(value)).toISOString();
}

function nullableString(value: unknown): string | null {
  return value === null || value === undefined ? null : String(value);
}

function nullableNumber(value: unknown): number | null {
  return value === null || value === undefined ? null : Number(value);
}

function mapDocument(row: Record<string, unknown>): DocumentRecord {
  return {
    id: String(row['id']),
    title: String(row['title']),
    format: String(row['format']),
    locator: nullableString(row['locator']),
    byteSize: nullableNumber(row['byte_size']),
    source: nullableString(row['source']),
    remoteId: nullableString(row['remote_id']),
    createdAt: iso(row['created_at']),
    updatedAt: iso(row['updated_at']),
  };
}

function cursorStamp(row: Record<string, unknown>): string {
  const stamp = row['updated_at_cursor'];
  return typeof stamp === 'string' && stamp !== '' ? stamp : iso(row['updated_at']);
}

function scoped(scope: string, error: unknown): Error {
  const message = error instanceof Error ? error.message : String(error);
  return new Error(`${scope}: ${message}`);
}

/** Postgres + BlobStore persistence. */
export class PgDocumentRepository implements DocumentRepository {
  constructor(
    private readonly pool: Queryable,
    private readonly blob: BlobStore,
  ) {}

  async list(userId: string, limit: number, cursor: string): Promise<DocumentPage> {
    const pageSize = limit <= 0 || limit > 100 ? 50 : limit;

    let cursorTime: string | null = null;
    let cursorId: string | null = null;
    if (cursor !== '') {
      const decoded = decodeDocumentCursor(cursor);
      cursorTime = decoded.updatedAt;
      cursorId = decoded.id;
    }

    let result: Awaited<ReturnType<Queryable['query']>>;
    try {
      result = await this.pool.query(
        `select ${DOCUMENT_COLUMNS}, ${UPDATED_AT_CURSOR}
         from documents
         where user_id = $1
           and ($2::timestamptz is null or (updated_at, id) < ($2, $3))
         order by updated_at desc, id desc
         limit $4`,
        [userId, cursorTime, cursorId, pageSize + 1],
      );
    } catch (error) {
      throw scoped('library: list', error);
    }

    let rows = result.rows;
    let nextCursor: string | null = null;
    if (rows.length > pageSize) {
      rows = rows.slice(0, pageSize);
      const last = rows[rows.length - 1];
      if (last) {
        const doc = mapDocument(last);
        nextCursor = encodeDocumentCursor(cursorStamp(last), doc.id);
      }
    }
    return { items: rows.map(mapDocument), nextCursor };
  }

  async create(input: CreateDocumentInput): Promise<DocumentRecord> {
    const format = await detectImportFormat(input.data);
    if (format === null) throw new NotABookError();

    const id = uuidV7();
    const key = `documents/${input.userId}/${id}.${format}`;
    await this.blob.put(key, input.data, contentTypeForDocumentFormat(format));

    try {
      const result = await this.pool.query(
        `insert into documents (id, user_id, title, format, byte_size, blob_key, source, remote_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         returning ${DOCUMENT_COLUMNS}`,
        [
          id,
          input.userId,
          input.title,
          format,
          input.data.byteLength,
          key,
          input.source ?? null,
          input.remoteId ?? null,
        ],
      );
      const row = result.rows[0];
      if (!row) throw new Error('library: insert returned no row');
      return mapDocument(row);
    } catch (error) {
      // Don't leave an orphaned blob behind.
      try {
        await this.blob.delete(key);
      } catch {
        /* the original failure is what matters */
      }
      throw scoped('library: insert', error);
    }
  }

  async get(userId: string, id: string): Promise<DocumentRecord> {
    const result = await this.pool.query(
      `select ${DOCUMENT_COLUMNS}
       from documents where user_id = $1 and id = $2`,
      [userId, id],
    );
    const row = result.rows[0];
    if (!row) throw new DocumentNotFoundError();
    return mapDocument(row);
  }

  async open(userId: string, id: string): Promise<OpenedDocument> {
    let result: Awaited<ReturnType<Queryable['query']>>;
    try {
      result = await this.pool.query(
        `select blob_key, format from documents
         where user_id = $1 and id = $2`,
        [userId, id],
      );
    } catch (error) {
      throw scoped('library: open', error);
    }
    const row = result.rows[0];
    if (!row) throw new DocumentNotFoundError();

    const stored = await this.blob.get(String(row['blob_key']));
    return { body: stored.body, contentType: contentTypeForDocumentFormat(String(row['format'])) };
  }

  async updatePosition(userId: string, id: string, locator: string): Promise<void> {
    let rowCount: number | null | undefined;
    try {
      const result = await this.pool.query(
        `update documents set locator = $3, updated_at = now()
         where user_id = $1 and id = $2`,
        [userId, id, locator],
      );
      rowCount = result.rowCount;
    } catch (error) {
      throw scoped('library: position', error);
    }
    if ((rowCount ?? 0) === 0) throw new DocumentNotFoundError();
  }

  async delete(userId: string, id: string): Promise<void> {
    let key: string;
    try {
      const result = await this.pool.query(
        `delete from documents where user_id = $1 and id = $2
         returning blob_key`,
        [userId, id],
      );
      const row = result.rows[0];
      if (!row) throw new DocumentNotFoundError();
      key = String(row['blob_key']);
    } catch (error) {
      if (error instanceof DocumentNotFoundError) throw error;
      throw scoped('library: delete', error);
    }
    // Best effort: the row is gone either way.
    try {
      await this.blob.delete(key);
    } catch {
      /* ignore */
    }
  }

  /** Remote IDs that already have a local document, for the catalog markers. */
  async downloadedIds(
    userId: string,
    source: string,
    remoteIds: readonly string[],
  ): Promise<Map<string, string>> {
    const found = new Map<string, string>();
    if (remoteIds.length === 0) return found;

    let result: Awaited<ReturnType<Queryable['query']>>;
    try {
      result = await this.pool.query(
        `select id::text, remote_id from documents
         where user_id = $1 and source = $2 and remote_id = any($3::text[])`,
        [userId, source, [...remoteIds]],
      );
    } catch (error) {
      throw scoped('library: downloaded ids', error);
    }
    for (const row of result.rows) {
      found.set(String(row['remote_id']), String(row['id']));
    }
    return found;
  }
}

/** Builds the Postgres repository from the server context's pool and blob store. */
export function createDocumentRepository(pool: Pool, blob: BlobStore): DocumentRepository {
  return new PgDocumentRepository(pool as unknown as Queryable, blob);
}
