import type { Pool } from 'pg';
import { uuidV7 } from '../../domain/uuidv7';
import type { BlobBody, BlobStore } from '../blob';
import { IMAGE_LOAD_LIMIT, detectImageContentType, imageExtension } from './detect';
import { ImageNotFoundError, NotAnImageError } from './errors';

/** One stored crop (timestamps as ISO strings). */
export interface ImageRecord {
  readonly id: string;
  readonly contentType: string;
  readonly byteSize: number;
  readonly createdAt: string;
}

export interface OpenedImage {
  readonly body: BlobBody;
  readonly contentType: string;
}

export interface LoadedImage {
  readonly data: Uint8Array;
  readonly contentType: string;
}

/** The persistence port for the image use cases. */
export interface ImageRepository {
  create(userId: string, data: Uint8Array): Promise<ImageRecord>;
  open(userId: string, id: string): Promise<OpenedImage>;
  load(userId: string, id: string): Promise<LoadedImage>;
}

/** The slice of a pg Pool this repository needs; a test double can satisfy it. */
export interface Queryable {
  query(
    text: string,
    values?: unknown[],
  ): Promise<{ readonly rows: Record<string, unknown>[]; readonly rowCount?: number | null }>;
}

function iso(value: unknown): string {
  return value instanceof Date ? value.toISOString() : new Date(String(value)).toISOString();
}

function scoped(scope: string, error: unknown): Error {
  const message = error instanceof Error ? error.message : String(error);
  return new Error(`${scope}: ${message}`);
}

function concatChunks(chunks: readonly Uint8Array[], total: number): Uint8Array {
  const output = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    output.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return output;
}

/** Reads a blob body, stopping at `maxBytes`. */
async function readBodyLimited(body: BlobBody, maxBytes: number): Promise<Uint8Array> {
  if (body instanceof Uint8Array) {
    return body.byteLength > maxBytes ? body.slice(0, maxBytes) : body;
  }
  const reader = body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (value === undefined || value.byteLength === 0) continue;
    const remaining = maxBytes - total;
    if (value.byteLength >= remaining) {
      chunks.push(value.subarray(0, remaining));
      total += remaining;
      await reader.cancel().catch(() => undefined);
      break;
    }
    chunks.push(value);
    total += value.byteLength;
  }
  return concatChunks(chunks, total);
}

/** Postgres + BlobStore persistence. */
export class PgImageRepository implements ImageRepository {
  constructor(
    private readonly pool: Queryable,
    private readonly blob: BlobStore,
  ) {}

  async create(userId: string, data: Uint8Array): Promise<ImageRecord> {
    const contentType = detectImageContentType(data);
    if (contentType === '') throw new NotAnImageError();

    const id = uuidV7();
    const key = `images/${userId}/${id}.${imageExtension(contentType)}`;
    await this.blob.put(key, data, contentType);

    try {
      const result = await this.pool.query(
        `insert into images (id, user_id, content_type, byte_size, blob_key)
         values ($1, $2, $3, $4, $5)
         returning id::text, content_type, byte_size, created_at`,
        [id, userId, contentType, data.byteLength, key],
      );
      const row = result.rows[0];
      if (!row) throw new Error('images: insert returned no row');
      return {
        id: String(row['id']),
        contentType: String(row['content_type']),
        byteSize: Number(row['byte_size']),
        createdAt: iso(row['created_at']),
      };
    } catch (error) {
      try {
        await this.blob.delete(key);
      } catch {
        /* the original failure is what matters */
      }
      throw scoped('images: insert', error);
    }
  }

  async open(userId: string, id: string): Promise<OpenedImage> {
    let result: Awaited<ReturnType<Queryable['query']>>;
    try {
      result = await this.pool.query(
        `select blob_key, content_type from images
         where user_id = $1 and id = $2`,
        [userId, id],
      );
    } catch (error) {
      throw scoped('images: open', error);
    }
    const row = result.rows[0];
    if (!row) throw new ImageNotFoundError();

    const stored = await this.blob.get(String(row['blob_key']));
    return { body: stored.body, contentType: String(row['content_type']) };
  }

  async load(userId: string, id: string): Promise<LoadedImage> {
    const opened = await this.open(userId, id);
    try {
      const data = await readBodyLimited(opened.body, IMAGE_LOAD_LIMIT);
      return { data, contentType: opened.contentType };
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      throw new Error(`images: load: ${message}`);
    }
  }
}

/** Builds the Postgres repository from the server context's pool and blob store. */
export function createImageRepository(pool: Pool, blob: BlobStore): ImageRepository {
  return new PgImageRepository(pool as unknown as Queryable, blob);
}
