import { detectImportFormat, type ImportFormat } from '../../domain/import-sniffing';
import { uuidV7 } from '../../domain/uuidv7';
import type { BlobStore } from '../blob';
import { NotABookError } from './types';

/** The slice of a pg Pool (or test double) the document store uses. */
export interface Queryable {
  query(text: string, values?: unknown[]): Promise<{ rows: Record<string, unknown>[] }>;
}

/** A locally stored document, including where it came from (provenance). */
export interface RemoteDocument {
  readonly id: string;
  readonly title: string;
  readonly format: ImportFormat;
  readonly locator: string | null;
  readonly byteSize: number | null;
  readonly source: string | null;
  readonly remoteId: string | null;
  readonly createdAt: string;
  readonly updatedAt: string;
}

export interface CreateRemoteDocumentInput {
  readonly userId: string;
  readonly title: string;
  readonly data: Uint8Array;
  readonly source: string | null;
  readonly remoteId: string | null;
}

export interface RemoteDocumentStore {
  create(input: CreateRemoteDocumentInput): Promise<RemoteDocument>;
  downloadedIds(
    userId: string,
    source: string,
    remoteIds: readonly string[],
  ): Promise<Map<string, string>>;
}

const DOCUMENT_COLUMNS = `id::text, title, format, locator, byte_size, source, remote_id, created_at, updated_at`;

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function toIso(value: unknown): string {
  return value instanceof Date ? value.toISOString() : new Date(String(value)).toISOString();
}

function nullableString(value: unknown): string | null {
  return value === null || value === undefined ? null : String(value);
}

/** MIME type for a document format. */
export function contentTypeForFormat(format: string): string {
  switch (format) {
    case 'pdf':
      return 'application/pdf';
    case 'epub':
      return 'application/epub+zip';
    default:
      return 'application/octet-stream';
  }
}

function mapDocument(row: Record<string, unknown>): RemoteDocument {
  return {
    id: String(row['id']),
    title: String(row['title']),
    format: row['format'] === 'epub' ? 'epub' : 'pdf',
    locator: nullableString(row['locator']),
    byteSize:
      row['byte_size'] === null || row['byte_size'] === undefined ? null : Number(row['byte_size']),
    source: nullableString(row['source']),
    remoteId: nullableString(row['remote_id']),
    createdAt: toIso(row['created_at']),
    updatedAt: toIso(row['updated_at']),
  };
}

/**
 * Stores a remote download: sniff the bytes (PDF/EPUB only), mint a UUIDv7,
 * put the bytes under
 * `documents/{user}/{id}.{format}`, then insert the provenance row. A failed
 * insert removes the blob again.
 */
export class PgRemoteDocumentStore implements RemoteDocumentStore {
  constructor(
    private readonly pool: Queryable,
    private readonly blob: BlobStore | null,
  ) {}

  async create(input: CreateRemoteDocumentInput): Promise<RemoteDocument> {
    if (!this.blob) throw new Error('library: blob storage is not configured');
    const format = await detectImportFormat(input.data);
    if (format === null) throw new NotABookError();

    const id = uuidV7();
    const key = `documents/${input.userId}/${id}.${format}`;
    await this.blob.put(key, input.data, contentTypeForFormat(format));

    const size = input.data.byteLength;
    try {
      const result = await this.pool.query(
        `insert into documents (id, user_id, title, format, byte_size, blob_key, source, remote_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         returning ${DOCUMENT_COLUMNS}`,
        [id, input.userId, input.title, format, size, key, input.source, input.remoteId],
      );
      const row = result.rows[0];
      if (!row) throw new Error('insert returned no row');
      return mapDocument(row);
    } catch (error) {
      await this.blob.delete(key).catch(() => undefined);
      throw new Error(`library: insert: ${errorMessage(error)}`, { cause: error });
    }
  }

  /** Maps remote ids that already have a local document to that document's id. */
  async downloadedIds(
    userId: string,
    source: string,
    remoteIds: readonly string[],
  ): Promise<Map<string, string>> {
    const found = new Map<string, string>();
    if (remoteIds.length === 0) return found;
    let rows: Record<string, unknown>[];
    try {
      const result = await this.pool.query(
        `select id::text, remote_id from documents
         where user_id = $1 and source = $2 and remote_id = any($3)`,
        [userId, source, [...remoteIds]],
      );
      rows = result.rows;
    } catch (error) {
      throw new Error(`library: downloaded ids: ${errorMessage(error)}`, { cause: error });
    }
    for (const row of rows) {
      const remoteId = nullableString(row['remote_id']);
      if (remoteId !== null) found.set(remoteId, String(row['id']));
    }
    return found;
  }
}
