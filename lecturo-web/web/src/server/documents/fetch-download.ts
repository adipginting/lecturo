import { detectImportFormat } from '../../domain/import-sniffing';
import { concatBytes } from './bytes';
import { DownloadTooLargeError, NotABookError } from './errors';
import { MAX_DOCUMENT_BYTES } from './format';
import { nextDownloadUrl } from './import-page';
import { titleFromUrl } from './titles';

export const MAX_DOWNLOAD_HOPS = 3;
export const URL_FETCH_TIMEOUT_MS = 60_000;

export interface FetchDocumentOptions {
  readonly fetch?: typeof fetch;
  readonly timeoutMs?: number;
  readonly maxBytes?: number;
  readonly maxHops?: number;
  readonly detect?: (bytes: Uint8Array) => Promise<string | null>;
}

export interface FetchedDocument {
  readonly data: Uint8Array;
  readonly title: string;
}

interface LimitedBody {
  readonly data: Uint8Array;
  readonly tooLarge: boolean;
}

async function readLimitedBody(response: Response, maxBytes: number): Promise<LimitedBody> {
  const body = response.body;
  if (body === null) return { data: new Uint8Array(0), tooLarge: false };
  const reader = body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (value !== undefined) {
        total += value.byteLength;
        if (total > maxBytes) {
          await reader.cancel().catch(() => undefined);
          return { data: new Uint8Array(0), tooLarge: true };
        }
        chunks.push(value);
      }
    }
  } catch (error) {
    await reader.cancel().catch(() => undefined);
    throw error;
  }
  return { data: concatBytes(chunks, total), tooLarge: false };
}

/**
 * Downloads a document from a URL, following an HTML "download page" (a meta
 * refresh or a direct link to a PDF/EPUB) for at most `MAX_DOWNLOAD_HOPS`
 * fetches. The payload is judged by its bytes, never by the URL or its
 * Content-Type.
 */
export async function fetchDocument(
  start: URL,
  options: FetchDocumentOptions = {},
): Promise<FetchedDocument> {
  const fetchImpl = options.fetch ?? globalThis.fetch;
  const timeoutMs = options.timeoutMs ?? URL_FETCH_TIMEOUT_MS;
  const maxBytes = options.maxBytes ?? MAX_DOCUMENT_BYTES;
  const maxHops = options.maxHops ?? MAX_DOWNLOAD_HOPS;
  const detect = options.detect ?? detectImportFormat;

  let current = start;
  let title = titleFromUrl(start, '');

  for (let hop = 0; hop < maxHops; hop += 1) {
    const response = await fetchImpl(current.toString(), {
      redirect: 'follow',
      signal: AbortSignal.timeout(timeoutMs),
    });
    const disposition = response.headers.get('content-disposition') ?? '';

    let read: LimitedBody = { data: new Uint8Array(0), tooLarge: false };
    let readError: unknown = null;
    try {
      read = await readLimitedBody(response, maxBytes);
    } catch (error) {
      readError = error;
    }

    // Check the status before propagating a body-read failure.
    if (response.status !== 200) {
      throw new Error(`upstream answered ${response.status}`);
    }
    if (readError !== null) throw readError;
    if (read.tooLarge) throw new DownloadTooLargeError();

    const data = read.data;
    title = titleFromUrl(current, disposition);
    if ((await detect(data)) !== null) return { data, title };

    const next = nextDownloadUrl(data, current);
    if (next === '') throw new NotABookError(title);
    let parsed: URL;
    try {
      parsed = new URL(next);
    } catch {
      throw new NotABookError(title);
    }
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      throw new NotABookError(title);
    }
    current = parsed;
  }
  throw new NotABookError(title);
}
