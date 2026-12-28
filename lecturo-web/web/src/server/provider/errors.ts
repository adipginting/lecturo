/** Provider settings domain errors. */

export type ProviderErrorCode =
  'unknown_provider' | 'unsupported_provider' | 'no_key' | 'encryption_unavailable';

export class ProviderError extends Error {
  readonly code: ProviderErrorCode;

  constructor(code: ProviderErrorCode, message?: string) {
    super(message ?? DEFAULT_MESSAGES[code]);
    this.name = 'ProviderError';
    this.code = code;
  }
}

const DEFAULT_MESSAGES: Record<ProviderErrorCode, string> = {
  unknown_provider: 'settings: unknown provider',
  unsupported_provider: 'settings: provider not supported',
  no_key: 'settings: no API key configured',
  encryption_unavailable: 'settings: encryption key not configured',
};

export function isProviderError(error: unknown): error is ProviderError {
  return error instanceof ProviderError;
}
