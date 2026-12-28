/** Shared HTTP helpers for the remote-library sources. */

/** The largest remote file the server will buffer. */
export const MAX_REMOTE_BYTES = 256 << 20;

/** The read cap for catalog/JSON feeds (8 MiB). */
export const MAX_FEED_BYTES = 8 << 20;

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export class BodyTooLargeError extends Error {
  constructor(message = 'response body is too large') {
    super(message);
    this.name = 'BodyTooLargeError';
  }
}

/**
 * Reads a response body up to `limit` bytes. `overflow: 'error'` reads one byte
 * past the limit and rejects if it exists; `overflow: 'truncate'` stops at the
 * limit.
 */
export async function readResponseBytes(
  response: Response,
  limit: number,
  overflow: 'error' | 'truncate',
): Promise<Uint8Array> {
  const body = response.body;
  if (!body) {
    const buffer = new Uint8Array(await response.arrayBuffer());
    if (buffer.byteLength > limit) {
      if (overflow === 'error') throw new BodyTooLargeError();
      return buffer.subarray(0, limit);
    }
    return buffer;
  }

  const reader = body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    if (!value || value.byteLength === 0) continue;
    if (total + value.byteLength > limit) {
      if (overflow === 'error') {
        await reader.cancel().catch(() => undefined);
        throw new BodyTooLargeError();
      }
      const keep = limit - total;
      if (keep > 0) chunks.push(value.subarray(0, keep));
      total = limit;
      await reader.cancel().catch(() => undefined);
      break;
    }
    chunks.push(value);
    total += value.byteLength;
  }

  if (chunks.length === 1) return chunks[0] as Uint8Array;
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}
