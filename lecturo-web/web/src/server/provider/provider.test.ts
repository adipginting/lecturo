// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import {
  ProviderError,
  ProviderService,
  destinationFor,
  fetchProviderModels,
  lookupProvider,
  providerBaseUrl,
  providerStatuses,
  resolveVision,
  visionOverrideKey,
} from './index';
import type { ProviderRepository } from './store';

describe('provider catalogue projection', () => {
  it('lists providers in canonical order with vision flags', () => {
    const statuses = providerStatuses(new Set(['openai', 'lecturo']));
    expect(statuses.map((status) => status.id)).toEqual([
      'openai',
      'kimi',
      'openrouter',
      'deepseek',
      'anthropic',
      'lecturo',
      'copilot',
    ]);
    expect(statuses.map((status) => status.supportsImages)).toEqual([
      true,
      false,
      true,
      false,
      true,
      true,
      false,
    ]);
    expect(statuses.map((status) => status.supported)).toEqual([
      true,
      true,
      true,
      true,
      true,
      true,
      false,
    ]);
    expect(statuses.map((status) => status.configured)).toEqual([
      true,
      false,
      false,
      false,
      false,
      true,
      false,
    ]);
  });

  it('resolves destinations and base URLs including the relay URL', () => {
    expect(destinationFor('lecturo')).toBe('Lecturo relay');
    expect(destinationFor('openai')).toBe('Your key');
    expect(providerBaseUrl('lecturo', 'https://relay.example')).toBe('https://relay.example');
    expect(providerBaseUrl('openai', 'https://relay.example')).toBe('https://api.openai.com/v1');
    expect(providerBaseUrl('copilot', '')).toBe('');
    expect(providerBaseUrl('nope', '')).toBe('');
    expect(lookupProvider('deepseek')?.defaultModel).toBe('deepseek-chat');
    expect(lookupProvider('nope')).toBeUndefined();
  });

  it('uses trimmed provider/model override keys and overrides win both ways', () => {
    expect(visionOverrideKey(' openai ', ' gpt-4o ')).toBe('openai/gpt-4o');
    expect(resolveVision('deepseek', 'deepseek-chat', null)).toBe(false);
    expect(resolveVision('openai', 'gpt-4o', null)).toBe(true);
    expect(resolveVision('openai', 'gpt-4o', false)).toBe(false);
    expect(resolveVision('deepseek', 'deepseek-chat', true)).toBe(true);
    expect(resolveVision('openrouter', 'openai/gpt-4o', null)).toBe(true);
    expect(resolveVision('lecturo', 'anything', null)).toBe(true);
  });
});

describe('fetchProviderModels', () => {
  it('calls the OpenAI-compatible /models endpoint with a bearer key', async () => {
    const fetchMock = vi.fn(
      async () =>
        new Response(
          JSON.stringify({
            data: [{ id: 'gpt-4o' }, { id: '' }, { id: 'gpt-4o-mini' }, {}],
          }),
          { status: 200, headers: { 'Content-Type': 'application/json' } },
        ),
    );
    vi.stubGlobal('fetch', fetchMock);

    const models = await fetchProviderModels('openai', 'https://api.openai.com/v1/', 'sk-test');
    expect(models).toEqual(['gpt-4o', 'gpt-4o-mini']);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as unknown as [
      string,
      { method: string; headers: Record<string, string>; signal: AbortSignal },
    ];
    expect(url).toBe('https://api.openai.com/v1/models');
    expect(init.method).toBe('GET');
    expect(init.headers).toEqual({
      Accept: 'application/json',
      Authorization: 'Bearer sk-test',
    });
    expect(init.signal).toBeInstanceOf(AbortSignal);

    // A missing base URL falls back to the catalogue default for non-Lecturo.
    await fetchProviderModels('deepseek', '', 'k');
    const [fallbackUrl] = fetchMock.mock.calls[1] as unknown as [string];
    expect(fallbackUrl).toBe('https://api.deepseek.com/models');
  });

  it('calls Anthropic /v1/models with x-api-key and anthropic-version', async () => {
    const fetchMock = vi.fn(
      async () =>
        new Response(JSON.stringify({ data: [{ id: 'claude-sonnet-4-5' }] }), {
          status: 200,
          headers: { 'Content-Type': 'application/json' },
        }),
    );
    vi.stubGlobal('fetch', fetchMock);

    const models = await fetchProviderModels('anthropic', '', 'ak-test');
    expect(models).toEqual(['claude-sonnet-4-5']);
    const [url, init] = fetchMock.mock.calls[0] as unknown as [
      string,
      { headers: Record<string, string> },
    ];
    expect(url).toBe('https://api.anthropic.com/v1/models');
    expect(init.headers).toEqual({
      Accept: 'application/json',
      'x-api-key': 'ak-test',
      'anthropic-version': '2023-06-01',
    });
  });

  it('omits Authorization when no key is supplied', async () => {
    const fetchMock = vi.fn(
      async () => new Response(JSON.stringify({ data: [] }), { status: 200 }),
    );
    vi.stubGlobal('fetch', fetchMock);
    await fetchProviderModels('lecturo', 'https://relay.example', '');
    const [url, init] = fetchMock.mock.calls[0] as unknown as [
      string,
      { headers: Record<string, string> },
    ];
    expect(url).toBe('https://relay.example/models');
    expect(init.headers['Authorization']).toBeUndefined();
  });

  it('rejects unknown providers and missing base URLs', async () => {
    await expect(fetchProviderModels('nope', 'https://x.test', 'k')).rejects.toMatchObject({
      name: 'ProviderError',
      code: 'unknown_provider',
    });
    await expect(fetchProviderModels('lecturo', '', 'k')).rejects.toMatchObject({
      name: 'ProviderError',
      code: 'unknown_provider',
    });
  });

  it('reports non-200 responses, bad JSON and null payloads', async () => {
    const fetchMock = vi
      .fn()
      .mockResolvedValueOnce(
        new Response('slow down', { status: 429, statusText: 'Too Many Requests' }),
      )
      .mockResolvedValueOnce(new Response('not json', { status: 200 }))
      .mockResolvedValueOnce(new Response('null', { status: 200 }))
      .mockResolvedValueOnce(new Response('{"data":null}', { status: 200 }));
    vi.stubGlobal('fetch', fetchMock);

    await expect(fetchProviderModels('openai', 'https://x.test', 'k')).rejects.toThrow(
      'provider: models: upstream answered 429 Too Many Requests',
    );
    await expect(fetchProviderModels('openai', 'https://x.test', 'k')).rejects.toThrow(
      'provider: models decode:',
    );
    await expect(fetchProviderModels('openai', 'https://x.test', 'k')).resolves.toEqual([]);
    await expect(fetchProviderModels('openai', 'https://x.test', 'k')).resolves.toEqual([]);
  });

  it('obeys its timeout and wraps request failures', async () => {
    const fetchImpl = vi.fn(
      (_url: string | URL | Request, init?: RequestInit) =>
        new Promise<Response>((_resolve, reject) => {
          init?.signal?.addEventListener('abort', () => {
            reject(new Error('aborted by timer'));
          });
        }),
    );
    await expect(
      fetchProviderModels('openai', 'https://x.test', 'k', {
        fetchImpl: fetchImpl as unknown as typeof fetch,
        timeoutMs: 5,
      }),
    ).rejects.toThrow('provider: models request: aborted by timer');
  });
});

describe('ProviderService', () => {
  it('delegates to the repository port', async () => {
    const repo: ProviderRepository = {
      get: vi.fn(async () => ({
        provider: 'deepseek',
        baseUrl: 'https://api.deepseek.com',
        model: '',
        hasKey: false,
        modelSupportsImages: false,
        destination: 'Your key',
        providers: [],
      })),
      save: vi.fn(async () => ({}) as never),
      credentials: vi.fn(async () => ({ baseUrl: '', model: '', apiKey: '' })),
      models: vi.fn(async () => ['m']),
      visionOverride: vi.fn(async () => null),
      setVisionOverride: vi.fn(async () => undefined),
    };
    const service = new ProviderService(repo);

    await expect(service.get('user-1')).resolves.toMatchObject({ provider: 'deepseek' });
    await expect(service.credentials('user-1', 'openai')).resolves.toEqual({
      baseUrl: '',
      model: '',
      apiKey: '',
    });
    await expect(service.models('openai', 'b', 'k')).resolves.toEqual(['m']);
    await expect(service.visionOverride('user-1', 'openai/gpt-4o')).resolves.toBeNull();
    await expect(service.get('user-1')).resolves.toBeTruthy();
    expect(repo.get).toHaveBeenCalledWith('user-1');
    expect(repo.credentials).toHaveBeenCalledWith('user-1', 'openai');
    expect(repo.models).toHaveBeenCalledWith('openai', 'b', 'k', undefined);
  });

  it('exposes the ProviderError code', () => {
    const error = new ProviderError('no_key');
    expect(error.code).toBe('no_key');
    expect(error.message).toBe('settings: no API key configured');
  });
});
