/**
 * Canonical JSON error envelope.
 *
 * Pinned by `spec/fixtures/error-envelope.json`.
 */

/** Stable snake_case relay/server error codes. */
export const ERROR_CODES = {
  invalidPayload: 'invalid_payload',
  unauthorized: 'unauthorized',
  notFound: 'not_found',
  methodNotAllowed: 'method_not_allowed',
  quotaExceeded: 'quota_exceeded',
  upstreamFailed: 'upstream_failed',
} as const;

export interface ErrorBody {
  readonly code: string;
  readonly message: string;
}

export interface ErrorEnvelope {
  readonly error: ErrorBody;
}

/** Build the canonical envelope. */
export function makeErrorEnvelope(code: string, message: string): ErrorEnvelope {
  return { error: { code, message } };
}

/** The canonical envelope is `{"error":{"code":"<string>","message":"<string>"}}`. */
export function isErrorEnvelope(value: unknown): value is ErrorEnvelope {
  if (typeof value !== 'object' || value === null) return false;
  const body = (value as { error?: unknown }).error;
  if (typeof body !== 'object' || body === null) return false;
  const { code, message } = body as { code?: unknown; message?: unknown };
  return typeof code === 'string' && code.length > 0 && typeof message === 'string';
}

/** Parse an envelope, or `null` when the value is not canonical. */
export function parseErrorEnvelope(value: unknown): ErrorEnvelope | null {
  return isErrorEnvelope(value) ? makeErrorEnvelope(value.error.code, value.error.message) : null;
}
