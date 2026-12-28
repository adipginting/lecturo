/**
 * Errors returned by the LLM clients.
 */

export class LlmUnsupportedProviderError extends Error {
  readonly providerId: string;

  constructor(providerId: string) {
    super(`llm: unsupported provider: ${providerId}`);
    this.name = 'LlmUnsupportedProviderError';
    this.providerId = providerId;
  }
}

/**
 * A provider answered with a non-2xx status. The message is
 * `llm: provider error: <status>: <body>` (body trimmed and bounded to 500
 * bytes).
 */
export class LlmProviderError extends Error {
  readonly status: number;
  readonly statusText: string;
  readonly detail: string;

  constructor(status: number, statusText: string, detail: string) {
    const line = statusText === '' ? `${status}` : `${status} ${statusText}`;
    super(
      detail === '' ? `llm: provider error: ${line}` : `llm: provider error: ${line}: ${detail}`,
    );
    this.name = 'LlmProviderError';
    this.status = status;
    this.statusText = statusText;
    this.detail = detail;
  }
}
