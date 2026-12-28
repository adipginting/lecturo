import type { Pool } from 'pg';
import type { BlobStore } from '../blob';

/** Read-only ports the chat engine uses for a conversation's frozen context. */

export interface DocumentTrace {
  readonly title: string;
  readonly locator: string | null;
}

export interface DocumentTraceSource {
  getTrace(userId: string, documentId: string): Promise<DocumentTrace | null>;
}

export interface PromptSource {
  /** The prompt body, or null when the prompt no longer exists for this user. */
  getBody(userId: string, promptId: string): Promise<string | null>;
}

export interface LoadedImage {
  readonly data: Uint8Array;
  readonly mediaType: string;
}

export interface ImageSource {
  load(userId: string, imageId: string): Promise<LoadedImage>;
}

/** The images store reads at most 20 MiB of an image for a vision turn. */
export const MAX_IMAGE_BYTES = 20 << 20;

export class PostgresDocumentTraceSource implements DocumentTraceSource {
  constructor(private readonly pool: Pool) {}

  async getTrace(userId: string, documentId: string): Promise<DocumentTrace | null> {
    const result = await this.pool.query(
      'select title, locator from documents where user_id = $1 and id = $2',
      [userId, documentId],
    );
    const row = result.rows[0];
    if (!row) return null;
    return {
      title: String(row['title']),
      locator: typeof row['locator'] === 'string' ? row['locator'] : null,
    };
  }
}

export class PostgresPromptSource implements PromptSource {
  constructor(private readonly pool: Pool) {}

  async getBody(userId: string, promptId: string): Promise<string | null> {
    const result = await this.pool.query(
      'select body from saved_prompts where user_id = $1 and id = $2',
      [userId, promptId],
    );
    const row = result.rows[0];
    if (!row) return null;
    return typeof row['body'] === 'string' ? row['body'] : null;
  }
}

export class PostgresImageSource implements ImageSource {
  constructor(
    private readonly pool: Pool,
    private readonly blob: BlobStore | null,
  ) {}

  async load(userId: string, imageId: string): Promise<LoadedImage> {
    const result = await this.pool.query(
      'select blob_key, content_type from images where user_id = $1 and id = $2',
      [userId, imageId],
    );
    const row = result.rows[0];
    if (!row) throw new Error('images: not found');
    if (!this.blob) throw new Error('image storage is not configured');

    const blobKey = String(row['blob_key']);
    const contentType = String(row['content_type']);
    const object = await this.blob.get(blobKey);
    let data: Uint8Array;
    if (object.body instanceof Uint8Array) {
      data = object.body;
    } else {
      data = new Uint8Array(await new Response(object.body).arrayBuffer());
    }
    if (data.byteLength > MAX_IMAGE_BYTES) data = data.subarray(0, MAX_IMAGE_BYTES);
    return { data, mediaType: contentType };
  }
}
