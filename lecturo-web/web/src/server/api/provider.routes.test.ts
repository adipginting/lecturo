// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import type { Pool } from 'pg';
import type { IdentityService } from '../identity/service';
import type { ProviderRepository } from '../provider/store';
import { ProviderError, ProviderService } from '../provider';
import { handleApi } from './index';
import { routes, createProviderRoutes } from './provider';
import type { ServerContext } from './types';
import { loadConfig } from '../config';

const USER = {
  id: '01900000-0000-7000-8000-000000000001',
  email: 'reader@example.com',
  createdAt: '2026-01-01T00:00:00.000Z',
};
const BASE = 'http://localhost';

function fakeIdentity(): IdentityService {
  return {
    async session(token: string) {
      return token === 'session-token'
        ? {
            userId: USER.id,
            csrfToken: 'csrf-token',
            expiresAt: new Date(Date.now() + 3_600_000),
          }
        : null;
    },
    async user(id: string) {
      return id === USER.id ? USER : null;
    },
  } as unknown as IdentityService;
}

function context(): ServerContext {
  return {
    config: loadConfig({
      LECTURO_COOKIE_SECURE: 'false',
      LECTURO_RELAY_URL: 'https://relay.example',
    }),
    pool: {} as Pool,
    blob: null,
    secretbox: null,
    identity: fakeIdentity(),
  };
}

interface RequestOptions {
  readonly method?: string;
  readonly body?: unknown;
  readonly rawBody?: string;
  readonly cookie?: boolean;
  readonly csrf?: boolean;
}

function request(path: string, options: RequestOptions = {}): Request {
  const method = options.method ?? 'GET';
  const bodyText =
    options.rawBody !== undefined
      ? options.rawBody
      : options.body === undefined
        ? undefined
        : JSON.stringify(options.body);
  const headers: Record<string, string> = {};
  if (bodyText !== undefined) headers['content-type'] = 'application/json';
  if (options.cookie !== false) headers['cookie'] = 'lecturo_session=session-token';
  if (method !== 'GET' && options.csrf !== false) headers['x-csrf-token'] = 'csrf-token';
  return new Request(`${BASE}${path}`, {
    method,
    headers,
    ...(bodyText === undefined ? {} : { body: bodyText }),
  });
}

const SETTINGS = {
  provider: 'openai',
  baseUrl: 'https://api.openai.com/v1',
  model: 'gpt-4o-mini',
  hasKey: true,
  modelSupportsImages: true,
  destination: 'Your key',
  providers: [
    {
      id: 'openai',
      label: 'OpenAI',
      supportsImages: true,
      supported: true,
      configured: true,
    },
    {
      id: 'kimi',
      label: 'Kimi',
      supportsImages: false,
      supported: true,
      configured: false,
    },
  ],
};

function makeRepo(overrides: Partial<ProviderRepository> = {}) {
  const repo: ProviderRepository = {
    get: vi.fn(async () => SETTINGS),
    save: vi.fn(async () => SETTINGS),
    credentials: vi.fn(async () => ({
      baseUrl: 'https://api.openai.com/v1',
      model: 'gpt-4o-mini',
      apiKey: 'sk-stored',
    })),
    models: vi.fn(async () => ['gpt-4o-mini', 'gpt-4o']),
    visionOverride: vi.fn(async () => null),
    setVisionOverride: vi.fn(async () => undefined),
    ...overrides,
  };
  return repo;
}

function setup(overrides: Partial<ProviderRepository> = {}) {
  const repo = makeRepo(overrides);
  const service = new ProviderService(repo);
  const routesUnderTest = createProviderRoutes({ service: () => service });
  const call = async (path: string, options: RequestOptions = {}): Promise<Response> =>
    handleApi(request(path, options), context(), routesUnderTest);
  return { repo, call };
}

describe('provider routes', () => {
  it('exposes the expected methods, patterns and auth levels', () => {
    expect(routes.map((route) => `${route.method} ${route.pattern} ${route.auth}`)).toEqual([
      'GET /api/v1/provider user',
      'PUT /api/v1/provider csrf',
      'GET /api/v1/provider/models user',
    ]);
  });

  it('returns settings without secrets and maps empty strings to null', async () => {
    const { call } = setup({
      get: vi.fn(async () => ({ ...SETTINGS, baseUrl: '', model: '' })),
    });
    const response = await call('/api/v1/provider');
    expect(response.status).toBe(200);
    const body = await response.json();
    expect(body).toEqual({
      provider: 'openai',
      baseUrl: null,
      model: null,
      hasKey: true,
      modelSupportsImages: true,
      destination: 'Your key',
      providers: SETTINGS.providers,
    });
    expect(JSON.stringify(body)).not.toContain('apiKey');
  });

  it('requires a session and maps load failures', async () => {
    const { call } = setup({
      get: vi.fn(async () => {
        throw new Error('db down');
      }),
    });
    const unauthorized = await call('/api/v1/provider', { cookie: false });
    expect(unauthorized.status).toBe(401);
    expect(await unauthorized.json()).toEqual({
      error: { code: 'unauthorized', message: 'You are not signed in.' },
    });
    const failed = await call('/api/v1/provider');
    expect(failed.status).toBe(500);
    expect(await failed.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not load provider settings.' },
    });
  });

  it('requires the CSRF header on PUT', async () => {
    const { call, repo } = setup();
    const response = await call('/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai' },
      csrf: false,
    });
    expect(response.status).toBe(403);
    expect(await response.json()).toEqual({
      error: { code: 'csrf_failed', message: 'The CSRF token is missing or invalid.' },
    });
    expect(repo.save).not.toHaveBeenCalled();
  });

  it('validates the provider and JSON body before saving', async () => {
    const { call, repo } = setup();
    for (const body of [{}, { provider: '' }, { provider: null }, null]) {
      const response = await call('/api/v1/provider', { method: 'PUT', body });
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: { code: 'invalid_payload', message: 'Choose a provider.' },
      });
    }
    const badJson = await call('/api/v1/provider', {
      method: 'PUT',
      rawBody: '{',
    });
    expect(badJson.status).toBe(400);
    expect((await badJson.json()).error.code).toBe('invalid_payload');

    for (const body of [
      { provider: 5 },
      { provider: 'openai', baseUrl: 5 },
      { provider: 'openai', model: [] },
      { provider: 'openai', apiKey: {} },
      { provider: 'openai', visionOverride: 'yes' },
      [],
    ]) {
      const response = await call('/api/v1/provider', { method: 'PUT', body });
      expect(response.status).toBe(400);
      expect((await response.json()).error).toEqual({
        code: 'invalid_payload',
        message: 'The request body is not valid JSON.',
      });
    }
    expect(repo.save).not.toHaveBeenCalled();
  });

  it('passes partial updates through and never echoes the key', async () => {
    const { call, repo } = setup();
    const response = await call('/api/v1/provider', {
      method: 'PUT',
      body: {
        provider: 'openai',
        baseUrl: '',
        apiKey: 'sk-test-123',
        visionOverride: true,
      },
    });
    expect(response.status).toBe(200);
    expect(repo.save).toHaveBeenCalledWith(USER.id, {
      provider: 'openai',
      baseUrl: '',
      apiKey: 'sk-test-123',
      visionOverride: true,
    });
    const text = await response.text();
    expect(text).not.toContain('sk-test-123');
    const body = JSON.parse(text);
    expect(body.baseUrl).toBe('https://api.openai.com/v1');

    // Explicit null leaves baseUrl/model/apiKey unchanged, while a null
    // visionOverride clears the stored override.
    const second = await call('/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', baseUrl: null, apiKey: null, visionOverride: null },
    });
    expect(second.status).toBe(200);
    expect(repo.save).toHaveBeenLastCalledWith(USER.id, {
      provider: 'openai',
      visionOverride: null,
    });
  });

  it('maps save errors to the API statuses and codes', async () => {
    const cases = [
      ['unknown_provider', 422, 'invalid_payload', 'Unknown provider.'],
      ['unsupported_provider', 422, 'invalid_payload', 'That provider is not supported yet.'],
      [
        'encryption_unavailable',
        503,
        'encryption_unavailable',
        'The server has no encryption key configured, so keys cannot be stored.',
      ],
    ] as const;
    for (const [code, status, errorCode, message] of cases) {
      const { call } = setup({
        save: vi.fn(async () => {
          throw new ProviderError(code);
        }),
      });
      const response = await call('/api/v1/provider', {
        method: 'PUT',
        body: { provider: 'openai' },
      });
      expect(response.status).toBe(status);
      expect(await response.json()).toEqual({ error: { code: errorCode, message } });
    }

    const { call } = setup({
      save: vi.fn(async () => {
        throw new Error('db down');
      }),
    });
    const response = await call('/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai' },
    });
    expect(response.status).toBe(500);
    expect(await response.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not save provider settings.' },
    });
  });

  it('lists models using the selected provider and stored credentials', async () => {
    const { call, repo } = setup();
    const response = await call('/api/v1/provider/models');
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({ items: ['gpt-4o-mini', 'gpt-4o'] });
    expect(repo.credentials).toHaveBeenCalledWith(USER.id, 'openai');
    const args = (repo.models as ReturnType<typeof vi.fn>).mock.calls[0] as unknown[];
    expect(args.slice(0, 3)).toEqual(['openai', 'https://api.openai.com/v1', 'sk-stored']);
    expect(args[3]).toBeInstanceOf(AbortSignal);
  });

  it('maps model-listing failures to API errors', async () => {
    {
      const { call } = setup({
        get: vi.fn(async () => {
          throw new Error('db');
        }),
      });
      const response = await call('/api/v1/provider/models');
      expect(response.status).toBe(500);
      expect((await response.json()).error.message).toBe('Could not load provider settings.');
    }
    {
      const { call } = setup({
        credentials: vi.fn(async () => {
          throw new ProviderError('no_key');
        }),
      });
      const response = await call('/api/v1/provider/models');
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: {
          code: 'provider_unconfigured',
          message: 'No API key configured for OpenAI.',
        },
      });
    }
    {
      const { call } = setup({
        credentials: vi.fn(async () => {
          throw new ProviderError('encryption_unavailable');
        }),
      });
      const response = await call('/api/v1/provider/models');
      expect(response.status).toBe(500);
      expect((await response.json()).error.message).toBe('Could not read provider credentials.');
    }
    {
      const { call } = setup({
        models: vi.fn(async () => {
          throw new Error('upstream answered 500');
        }),
      });
      const response = await call('/api/v1/provider/models');
      expect(response.status).toBe(502);
      expect(await response.json()).toEqual({
        error: {
          code: 'upstream_failed',
          message: 'The provider did not return a model list.',
        },
      });
    }
  });
});
