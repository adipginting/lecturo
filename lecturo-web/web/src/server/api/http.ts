import { timingSafeEqual } from 'node:crypto';
import { CSRF_COOKIE, SESSION_COOKIE } from '../identity/sessions';
import type { ServerContext, RequestContext } from './types';

/**
 * Error codes shared with the client (api/openapi.yaml), plus the router's
 * method_not_allowed.
 */
export const errorCodes = {
  invalidPayload: 'invalid_payload',
  invalidEmail: 'invalid_email',
  weakPassword: 'weak_password',
  emailTaken: 'email_taken',
  invalidCredentials: 'invalid_credentials',
  unauthorized: 'unauthorized',
  csrfFailed: 'csrf_failed',
  notImplemented: 'not_implemented',
  internalError: 'internal_error',
  notFound: 'not_found',
  methodNotAllowed: 'method_not_allowed',
  notABook: 'not_a_book',
  payloadTooLarge: 'payload_too_large',
  upstreamFailed: 'upstream_failed',
  promptCapReached: 'prompt_cap_reached',
  providerUnconfigured: 'provider_unconfigured',
  encryptionUnavailable: 'encryption_unavailable',
  nothingToCompact: 'nothing_to_compact',
  notAnImage: 'not_an_image',
  visionUnsupported: 'vision_unsupported',
} as const;

export type ErrorCode = (typeof errorCodes)[keyof typeof errorCodes];

/** An expected HTTP failure. The router renders it as `{error:{code,message}}`. */
export class HttpError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'HttpError';
    this.status = status;
    this.code = code;
  }
}

export const MAX_JSON_BODY_BYTES = 1 << 20;

export interface JsonResponseInit {
  readonly status?: number;
  readonly headers?: HeadersInit;
}

/** JSON response helper. */
export function jsonResponse(
  body: unknown,
  statusOrInit: number | JsonResponseInit = 200,
  extraHeaders?: HeadersInit,
): Response {
  const status = typeof statusOrInit === 'number' ? statusOrInit : (statusOrInit.status ?? 200);
  const headers = new Headers(typeof statusOrInit === 'number' ? undefined : statusOrInit.headers);
  if (extraHeaders) {
    new Headers(extraHeaders).forEach((value, key) => {
      if (key.toLowerCase() === 'set-cookie') headers.append(key, value);
      else headers.set(key, value);
    });
  }
  headers.set('Content-Type', 'application/json');
  return new Response(JSON.stringify(body), { status, headers });
}

/** Canonical error envelope: `{"error":{"code":"...","message":"..."}}`. */
export function errorResponse(status: number, code: string, message: string): Response {
  return jsonResponse({ error: { code, message } }, status);
}

/** Returns a copy of a response with Set-Cookie headers appended. */
export function withCookies(response: Response, cookies: readonly string[]): Response {
  for (const cookie of cookies) response.headers.append('Set-Cookie', cookie);
  return response;
}

/**
 * Decodes a JSON body up to 1 MiB: any read or parse
 * failure (including an oversized body) is 400 invalid_payload.
 */
export async function decodeJson<T = unknown>(request: Request): Promise<T> {
  const invalid = (): HttpError =>
    new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');

  const declared = request.headers.get('content-length');
  if (declared !== null && Number(declared) > MAX_JSON_BODY_BYTES) throw invalid();

  let bytes: Uint8Array;
  try {
    bytes = new Uint8Array(await request.arrayBuffer());
  } catch {
    throw invalid();
  }
  if (bytes.byteLength > MAX_JSON_BODY_BYTES) throw invalid();

  const text = new TextDecoder().decode(bytes);
  if (text.trim() === '') throw invalid();
  try {
    return JSON.parse(text) as T;
  } catch {
    throw invalid();
  }
}

/** Reads a cookie value from a Cookie header (undecoded). */
export function readCookie(header: string | null, name: string): string | undefined {
  if (!header) return undefined;
  for (const part of header.split(';')) {
    const trimmed = part.trim();
    if (trimmed === '') continue;
    const equals = trimmed.indexOf('=');
    if (equals < 0) continue;
    if (trimmed.slice(0, equals) !== name) continue;
    let value = trimmed.slice(equals + 1);
    if (value.length >= 2 && value.startsWith('"') && value.endsWith('"')) {
      value = value.slice(1, -1);
    }
    return value;
  }
  return undefined;
}

/** Constant-time string comparison; false when the lengths differ. */
export function constantTimeEqual(left: string, right: string): boolean {
  const a = Buffer.from(left, 'utf8');
  const b = Buffer.from(right, 'utf8');
  if (a.length !== b.length) return false;
  return timingSafeEqual(a, b);
}

export interface CookieOptions {
  readonly name: string;
  readonly value: string;
  readonly path?: string;
  readonly expires?: Date;
  readonly maxAge?: number;
  readonly httpOnly?: boolean;
  readonly secure: boolean;
  readonly sameSite?: 'Lax' | 'Strict' | 'None';
}

/** Serializes a Set-Cookie value with a stable, test-pinned attribute order. */
export function serializeCookie(options: CookieOptions): string {
  const parts = [`${options.name}=${options.value}`];
  parts.push(`Path=${options.path ?? '/'}`);
  if (options.expires) parts.push(`Expires=${options.expires.toUTCString()}`);
  if (options.maxAge !== undefined) parts.push(`Max-Age=${Math.trunc(options.maxAge)}`);
  if (options.httpOnly) parts.push('HttpOnly');
  if (options.secure) parts.push('Secure');
  if (options.sameSite) parts.push(`SameSite=${options.sameSite}`);
  return parts.join('; ');
}

/** The two cookies a signed-in session sets. */
export function sessionCookieHeaders(
  token: string,
  csrfToken: string,
  expires: Date,
  secure: boolean,
): string[] {
  return [
    serializeCookie({
      name: SESSION_COOKIE,
      value: token,
      path: '/',
      expires,
      httpOnly: true,
      secure,
      sameSite: 'Lax',
    }),
    serializeCookie({
      name: CSRF_COOKIE,
      value: csrfToken,
      path: '/',
      expires,
      httpOnly: false,
      secure,
      sameSite: 'Lax',
    }),
  ];
}

/** The two cookies logout clears. */
export function clearSessionCookieHeaders(secure: boolean): string[] {
  return [
    serializeCookie({
      name: SESSION_COOKIE,
      value: '',
      path: '/',
      maxAge: 0,
      httpOnly: true,
      secure,
      sameSite: 'Lax',
    }),
    serializeCookie({
      name: CSRF_COOKIE,
      value: '',
      path: '/',
      maxAge: 0,
      httpOnly: false,
      secure,
      sameSite: 'Lax',
    }),
  ];
}

// ---- configuration guards (database / blob / encryption-key checks) ----

export function requirePool(ctx: ServerContext): NonNullable<ServerContext['pool']> {
  if (!ctx.pool) {
    throw new HttpError(503, errorCodes.internalError, 'The database is not configured.');
  }
  return ctx.pool;
}

export function requireBlob(ctx: ServerContext): NonNullable<ServerContext['blob']> {
  if (!ctx.blob) {
    throw new HttpError(503, errorCodes.internalError, 'Blob storage is not configured.');
  }
  return ctx.blob;
}

export function requireBox(ctx: ServerContext): NonNullable<ServerContext['secretbox']> {
  if (!ctx.secretbox) {
    throw new HttpError(
      503,
      errorCodes.encryptionUnavailable,
      'The server has no encryption key configured.',
    );
  }
  return ctx.secretbox;
}

/** Convenience for handlers that want the request context's URL query params. */
export function queryParam(rc: RequestContext, name: string): string | null {
  return rc.url.searchParams.get(name);
}
