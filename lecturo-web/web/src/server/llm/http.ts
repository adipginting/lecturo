import { STATUS_CODES } from 'node:http';
import { LlmProviderError } from './errors';
import type { ImagePart } from './types';

export type FetchLike = (input: string | URL | Request, init?: RequestInit) => Promise<Response>;

/** Renders an image part as a base64 data URL. */
export function dataUrl(image: ImagePart): string {
  return `data:${image.mediaType};base64,${Buffer.from(image.data).toString('base64')}`;
}

/** Trims whitespace and bounds the provider detail to 500 bytes. */
export function trimProviderDetail(text: string): string {
  const trimmed = text.trim();
  const bytes = Buffer.from(trimmed, 'utf8');
  if (bytes.length <= 500) return trimmed;
  return bytes.subarray(0, 500).toString('utf8');
}

/** `401 Unauthorized`-style status line. */
export function statusLine(status: number, statusText: string): string {
  const text = statusText !== '' ? statusText : (STATUS_CODES[status] ?? '');
  return text === '' ? `${status}` : `${status} ${text}`;
}

/** The reason phrase, falling back to the canonical Node table when blank. */
export function reasonPhrase(response: Response): string {
  return response.statusText !== '' ? response.statusText : (STATUS_CODES[response.status] ?? '');
}

/** Reads at most `limit` bytes from a response body as UTF-8. */
export async function readBodyLimited(response: Response, limit: number): Promise<string> {
  if (!response.body) return '';
  const reader = response.body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done || !value) break;
      const remaining = limit - total;
      if (remaining <= 0) break;
      const piece = value.length > remaining ? value.subarray(0, remaining) : value;
      chunks.push(piece);
      total += piece.length;
      if (total >= limit) break;
    }
  } finally {
    try {
      await reader.cancel();
    } catch {
      /* body may already be closed */
    }
  }
  return Buffer.concat(chunks.map((chunk) => Buffer.from(chunk))).toString('utf8');
}

function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export interface PostRequest {
  readonly url: string;
  readonly headers: Record<string, string>;
  readonly body: string;
  readonly signal?: AbortSignal;
  readonly fetchImpl?: FetchLike;
}

/**
 * POSTs a JSON request and returns the streaming response. Network failures are
 * wrapped as `llm: <message>`; non-200 responses throw `LlmProviderError`
 * carrying the upstream body detail.
 */
export async function postSseRequest(request: PostRequest): Promise<Response> {
  const fetchImpl = request.fetchImpl ?? globalThis.fetch;
  let response: Response;
  try {
    response = await fetchImpl(request.url, {
      method: 'POST',
      headers: request.headers,
      body: request.body,
      ...(request.signal === undefined ? {} : { signal: request.signal }),
    });
  } catch (error) {
    throw new Error(`llm: ${messageOf(error)}`, { cause: error });
  }
  if (response.status !== 200) {
    const detail = trimProviderDetail(await readBodyLimited(response, 4096));
    throw new LlmProviderError(response.status, reasonPhrase(response), detail);
  }
  return response;
}
