// @vitest-environment node
import { describe, expect, it } from 'vitest';
import type { Pool } from 'pg';
import { Secretbox } from '../secretbox';
import { PostgresProviderRepository } from './store';

interface CredentialRow {
  base_url: string | null;
  model: string | null;
  api_key_enc: Buffer | null;
}

interface QueryResult {
  readonly rows: Record<string, unknown>[];
  readonly rowCount: number;
}

/**
 * A small in-memory stand-in for the provider_* queries. It lets the tests
 * check the partial-update and vision-override rules without Postgres.
 */
class FakeProviderDb {
  selection: string | null = null;
  readonly credentials = new Map<string, CredentialRow>();
  readonly overrides = new Map<string, boolean>();
  readonly calls: { text: string; values: unknown[] }[] = [];

  async query(text: string, values: unknown[] = []): Promise<QueryResult> {
    this.calls.push({ text, values });
    const normalized = text.replace(/\s+/g, ' ').trim();

    if (normalized.startsWith('select provider from provider_settings')) {
      return {
        rows: this.selection === null ? [] : [{ provider: this.selection }],
        rowCount: this.selection === null ? 0 : 1,
      };
    }
    if (
      normalized.includes(
        'select base_url, model, coalesce(length(api_key_enc), 0)::int as key_len',
      )
    ) {
      const [userId, provider] = values as [string, string];
      const row = this.credentials.get(`${userId}:${provider}`);
      return {
        rows: row
          ? [
              {
                base_url: row.base_url,
                model: row.model,
                key_len: row.api_key_enc?.length ?? 0,
              },
            ]
          : [],
        rowCount: row ? 1 : 0,
      };
    }
    if (normalized.includes('select base_url, model, api_key_enc from provider_credentials')) {
      const [userId, provider] = values as [string, string];
      const row = this.credentials.get(`${userId}:${provider}`);
      return {
        rows: row
          ? [{ base_url: row.base_url, model: row.model, api_key_enc: row.api_key_enc }]
          : [],
        rowCount: row ? 1 : 0,
      };
    }
    if (normalized.includes('select base_url, model from provider_credentials')) {
      const [userId, provider] = values as [string, string];
      const row = this.credentials.get(`${userId}:${provider}`);
      return {
        rows: row ? [{ base_url: row.base_url, model: row.model }] : [],
        rowCount: row ? 1 : 0,
      };
    }
    if (normalized === 'select provider from provider_credentials where user_id = $1') {
      const [userId] = values as [string];
      const rows: Record<string, unknown>[] = [];
      for (const key of this.credentials.keys()) {
        const [owner, provider] = key.split(':');
        if (owner === userId) rows.push({ provider });
      }
      return { rows, rowCount: rows.length };
    }
    if (normalized.includes('insert into provider_credentials')) {
      const [userId, provider, baseUrl, model] = values as [
        string,
        string,
        string | null,
        string | null,
      ];
      const key = `${userId}:${provider}`;
      const existing = this.credentials.get(key);
      this.credentials.set(key, {
        base_url: baseUrl,
        model,
        api_key_enc: existing?.api_key_enc ?? null,
      });
      return { rows: [], rowCount: 1 };
    }
    if (normalized.includes('update provider_credentials set api_key_enc = $3')) {
      const [userId, provider, sealed] = values as [string, string, Buffer];
      const key = `${userId}:${provider}`;
      const existing = this.credentials.get(key);
      if (existing) existing.api_key_enc = sealed;
      return { rows: [], rowCount: existing ? 1 : 0 };
    }
    if (normalized.includes('update provider_credentials set api_key_enc = null')) {
      const [userId, provider] = values as [string, string];
      const existing = this.credentials.get(`${userId}:${provider}`);
      if (existing) existing.api_key_enc = null;
      return { rows: [], rowCount: existing ? 1 : 0 };
    }
    if (normalized.includes('insert into provider_settings')) {
      const [_userId, provider] = values as [string, string];
      this.selection = provider;
      return { rows: [], rowCount: 1 };
    }
    if (normalized.includes('select supports_images from model_vision_overrides')) {
      const [userId, key] = values as [string, string];
      const value = this.overrides.get(`${userId}:${key}`);
      return {
        rows: value === undefined ? [] : [{ supports_images: value }],
        rowCount: value === undefined ? 0 : 1,
      };
    }
    if (normalized.includes('delete from model_vision_overrides')) {
      const [userId, key] = values as [string, string];
      const existed = this.overrides.delete(`${userId}:${key}`);
      return { rows: [], rowCount: existed ? 1 : 0 };
    }
    if (normalized.includes('insert into model_vision_overrides')) {
      const [userId, key, supports] = values as [string, string, boolean];
      this.overrides.set(`${userId}:${key}`, supports);
      return { rows: [], rowCount: 1 };
    }
    throw new Error(`unexpected query: ${normalized}`);
  }
}

const BOX = new Secretbox(Buffer.alloc(32, 7));

function store(db: FakeProviderDb, box: Secretbox | null = BOX, relayUrl = '') {
  return new PostgresProviderRepository(db as unknown as Pool, box, relayUrl);
}

describe('PostgresProviderRepository', () => {
  it('resolves defaults without any stored rows', async () => {
    const db = new FakeProviderDb();
    const settings = await store(db).get('u1');
    expect(settings).toMatchObject({
      provider: 'deepseek',
      baseUrl: 'https://api.deepseek.com',
      model: '',
      hasKey: false,
      modelSupportsImages: false,
      destination: 'Your key',
    });
    expect(settings.providers).toHaveLength(7);
    expect(settings.providers.every((provider) => !provider.configured)).toBe(true);
  });

  it('selects, stores a sealed key, never leaks it, and returns configured flags', async () => {
    const db = new FakeProviderDb();
    const service = store(db);

    const saved = await service.save('u1', {
      provider: 'openai',
      baseUrl: 'https://proxy.example/v1',
      model: 'gpt-4o-mini',
      apiKey: 'sk-test-123',
    });
    expect(saved).toMatchObject({
      provider: 'openai',
      baseUrl: 'https://proxy.example/v1',
      model: 'gpt-4o-mini',
      hasKey: true,
      modelSupportsImages: true,
      destination: 'Your key',
    });
    expect(JSON.stringify(saved)).not.toContain('sk-test-123');
    expect(saved.providers.find((provider) => provider.id === 'openai')?.configured).toBe(true);
    expect(db.selection).toBe('openai');
    const row = db.credentials.get('u1:openai');
    expect(row?.api_key_enc).toBeInstanceOf(Buffer);
    expect(row?.api_key_enc?.toString('utf8')).not.toContain('sk-test-123');

    const credentials = await service.credentials('u1', 'openai');
    expect(credentials).toEqual({
      baseUrl: 'https://proxy.example/v1',
      model: 'gpt-4o-mini',
      apiKey: 'sk-test-123',
    });
  });

  it('leaves omitted fields unchanged and clears with empty strings', async () => {
    const db = new FakeProviderDb();
    const service = store(db);
    await service.save('u1', {
      provider: 'openai',
      baseUrl: 'https://proxy.example/v1',
      model: 'gpt-4o-mini',
      apiKey: 'sk-1',
    });

    // Omitted baseUrl/model/apiKey all stay as they were.
    const modelChange = await service.save('u1', { provider: 'openai', model: 'gpt-4o' });
    expect(modelChange).toMatchObject({
      provider: 'openai',
      baseUrl: 'https://proxy.example/v1',
      model: 'gpt-4o',
      hasKey: true,
    });

    // Empty strings clear base URL, model and key.
    const cleared = await service.save('u1', {
      provider: 'openai',
      baseUrl: '',
      model: '',
      apiKey: '',
    });
    expect(cleared).toMatchObject({
      provider: 'openai',
      baseUrl: 'https://api.openai.com/v1',
      model: '',
      hasKey: false,
      modelSupportsImages: true,
    });
    expect(db.credentials.get('u1:openai')?.api_key_enc).toBeNull();
    expect(db.credentials.get('u1:openai')?.base_url).toBeNull();
    expect(db.credentials.get('u1:openai')?.model).toBeNull();
    expect(cleared.providers.find((provider) => provider.id === 'openai')?.configured).toBe(true);
  });

  it('stores vision overrides under trimmed provider/model keys and resolves them', async () => {
    const db = new FakeProviderDb();
    const service = store(db);

    const forced = await service.save('u1', {
      provider: 'openai',
      model: 'gpt-3.5-turbo',
      visionOverride: true,
    });
    expect(forced.modelSupportsImages).toBe(true);
    expect(db.overrides.get('u1:openai/gpt-3.5-turbo')).toBe(true);

    // The override is tied to that exact provider/model.
    const switched = await service.save('u1', { provider: 'openai', model: 'gpt-4o' });
    expect(switched.modelSupportsImages).toBe(true);
    const fallbackModel = await service.save('u1', {
      provider: 'openai',
      model: '',
      visionOverride: false,
    });
    expect(fallbackModel.modelSupportsImages).toBe(false);
    expect(db.overrides.get('u1:openai/gpt-4o-mini')).toBe(false);

    const restored = await service.save('u1', {
      provider: 'openai',
      visionOverride: null,
    });
    expect(restored.modelSupportsImages).toBe(true);
    expect(db.overrides.has('u1:openai/gpt-4o-mini')).toBe(false);

    // A cleared override falls back to the model-family rule.
    const defaultVision = await service.get('u1');
    expect(defaultVision.modelSupportsImages).toBe(true);
  });

  it('requires the secretbox to store a new key and reports missing keys', async () => {
    const db = new FakeProviderDb();
    const noBox = store(db, null);
    await expect(noBox.save('u1', { provider: 'openai', apiKey: 'sk' })).rejects.toMatchObject({
      code: 'encryption_unavailable',
    });

    await noBox.save('u1', { provider: 'openai' });
    expect((await noBox.get('u1')).hasKey).toBe(false);
    await expect(noBox.credentials('u1', 'openai')).rejects.toMatchObject({
      code: 'no_key',
    });

    // An existing sealed key cannot be read without the box.
    db.credentials.get('u1:openai')!.api_key_enc = BOX.seal(Buffer.from('sk-live'));
    await expect(noBox.credentials('u1', 'openai')).rejects.toMatchObject({
      code: 'encryption_unavailable',
    });
  });

  it('routes Lecturo Cloud through the configured relay and needs no key', async () => {
    const db = new FakeProviderDb();
    const service = store(db, null, 'https://relay.example');
    const saved = await service.save('u1', { provider: 'lecturo' });
    expect(saved).toMatchObject({
      provider: 'lecturo',
      baseUrl: 'https://relay.example',
      hasKey: false,
      modelSupportsImages: true,
      destination: 'Lecturo relay',
    });
    await expect(service.credentials('u1', 'lecturo')).resolves.toEqual({
      baseUrl: 'https://relay.example',
      model: '',
      apiKey: '',
    });
    // A stored base URL still wins over the relay default.
    await service.save('u1', { provider: 'lecturo', baseUrl: 'https://custom.example' });
    await expect(service.credentials('u1', 'lecturo')).resolves.toMatchObject({
      baseUrl: 'https://custom.example',
    });
  });

  it('rejects unknown and unsupported providers', async () => {
    const service = store(new FakeProviderDb());
    await expect(service.save('u1', { provider: 'nope' })).rejects.toMatchObject({
      code: 'unknown_provider',
    });
    await expect(service.save('u1', { provider: 'copilot' })).rejects.toMatchObject({
      code: 'unsupported_provider',
    });
    await expect(service.credentials('u1', 'nope')).rejects.toMatchObject({
      code: 'unknown_provider',
    });
  });

  it('uses the default model for the settings vision check when no model is stored', async () => {
    const db = new FakeProviderDb();
    db.selection = 'anthropic';
    db.overrides.set('u1:anthropic/claude-sonnet-4-5', false);
    const settings = await store(db).get('u1');
    expect(settings).toMatchObject({
      provider: 'anthropic',
      model: '',
      modelSupportsImages: false,
      destination: 'Your key',
    });
  });
});
