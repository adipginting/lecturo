import { timeoutSignal } from '../llm/abort';
import { statusLine, type FetchLike } from '../llm/http';
import { lookupProvider } from './catalog';
import { ProviderError } from './errors';

export const MODELS_TIMEOUT_MS = 20_000;

export interface ListProviderModelsOptions {
  readonly fetchImpl?: FetchLike;
  readonly timeoutMs?: number;
  readonly signal?: AbortSignal;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Fetches a provider's model list with server-side credentials: OpenAI-compatible
 * `/models`, Anthropic `/v1/models`, a 20s timeout, and only non-empty ids.
 */
export async function fetchProviderModels(
  providerId: string,
  baseUrl: string,
  apiKey: string,
  options: ListProviderModelsOptions = {},
): Promise<string[]> {
  const provider = lookupProvider(providerId);
  if (!provider) throw new ProviderError('unknown_provider');

  let base = baseUrl;
  if (base === '') base = provider.defaultBaseUrl ?? '';
  if (base === '') throw new ProviderError('unknown_provider');

  const endpoint = `${base.replace(/\/+$/, '')}${provider.anthropic ? '/v1/models' : '/models'}`;
  const scope = timeoutSignal(options.timeoutMs ?? MODELS_TIMEOUT_MS, options.signal);
  try {
    const headers: Record<string, string> = { Accept: 'application/json' };
    if (provider.anthropic) {
      headers['x-api-key'] = apiKey;
      headers['anthropic-version'] = '2023-06-01';
    } else if (apiKey !== '') {
      headers.Authorization = `Bearer ${apiKey}`;
    }

    const fetchImpl = options.fetchImpl ?? globalThis.fetch;
    let response: Response;
    try {
      response = await fetchImpl(endpoint, {
        method: 'GET',
        headers,
        signal: scope.signal,
      });
    } catch (error) {
      throw new Error(`provider: models request: ${errorMessage(error)}`, { cause: error });
    }
    if (response.status !== 200) {
      throw new Error(
        `provider: models: upstream answered ${statusLine(response.status, response.statusText)}`,
      );
    }

    let payload: unknown;
    try {
      payload = await response.json();
    } catch (error) {
      throw new Error(`provider: models decode: ${errorMessage(error)}`, { cause: error });
    }
    if (payload === null) return [];
    if (typeof payload !== 'object' || Array.isArray(payload)) {
      throw new Error('provider: models decode: expected an object');
    }
    const data = (payload as { readonly data?: unknown }).data;
    if (data === undefined || data === null) return [];
    if (!Array.isArray(data)) {
      throw new Error('provider: models decode: data must be an array');
    }
    const models: string[] = [];
    for (const item of data) {
      if (item === null || typeof item !== 'object') continue;
      const id = (item as { readonly id?: unknown }).id;
      if (typeof id === 'string' && id !== '') models.push(id);
    }
    return models;
  } finally {
    scope.dispose();
  }
}
