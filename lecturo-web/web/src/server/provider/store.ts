import type { Pool } from 'pg';
import type { Secretbox } from '../secretbox';
import {
  DEFAULT_PROVIDER_ID,
  destinationFor,
  lookupProvider,
  providerBaseUrl,
  providerStatuses,
  resolveVision,
  visionOverrideKey,
  type ProviderCredentials,
  type ProviderSettings,
  type ProviderUpdate,
} from './catalog';
import { ProviderError } from './errors';
import { fetchProviderModels } from './models';

/** Persistence port for provider settings. */
export interface ProviderRepository {
  get(userId: string): Promise<ProviderSettings>;
  save(userId: string, update: ProviderUpdate): Promise<ProviderSettings>;
  credentials(userId: string, providerId: string): Promise<ProviderCredentials>;
  models(
    providerId: string,
    baseUrl: string,
    apiKey: string,
    signal?: AbortSignal,
  ): Promise<string[]>;
  visionOverride(userId: string, key: string): Promise<boolean | null>;
  setVisionOverride(userId: string, key: string, supports: boolean | null): Promise<void>;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function nilIfEmpty(value: string): string | null {
  return value === '' ? null : value;
}

function isSealed(value: unknown): value is Uint8Array {
  return value instanceof Uint8Array && value.length > 0;
}

/**
 * Postgres-backed provider settings and credentials. API keys are sealed with
 * AES-256-GCM (`secretbox`) and never returned; vision overrides are stored
 * under the canonical, trimmed `provider/model` key.
 */
export class PostgresProviderRepository implements ProviderRepository {
  constructor(
    private readonly pool: Pool,
    private readonly box: Secretbox | null,
    private readonly relayUrl: string,
  ) {}

  async get(userId: string): Promise<ProviderSettings> {
    let selected = DEFAULT_PROVIDER_ID;
    let selection;
    try {
      selection = await this.pool.query(
        'select provider from provider_settings where user_id = $1',
        [userId],
      );
    } catch (error) {
      throw new Error(`provider: get selection: ${errorMessage(error)}`, { cause: error });
    }
    if (selection.rows.length > 0) {
      const value = selection.rows[0]?.['provider'];
      if (typeof value === 'string') selected = value;
    }

    const { baseUrl, model, hasKey } = await this.credentialsInfo(userId, selected);
    const configured = await this.configuredSet(userId);
    const info = lookupProvider(selected);
    const visionModel = model !== '' ? model : (info?.defaultModel ?? '');
    const override = await this.visionOverride(userId, visionOverrideKey(selected, visionModel));

    return {
      provider: selected,
      baseUrl,
      model,
      hasKey,
      modelSupportsImages: resolveVision(selected, visionModel, override),
      destination: destinationFor(selected),
      providers: providerStatuses(configured),
    };
  }

  async save(userId: string, update: ProviderUpdate): Promise<ProviderSettings> {
    const info = lookupProvider(update.provider);
    if (!info) throw new ProviderError('unknown_provider');
    if (!info.supported) throw new ProviderError('unsupported_provider');

    let storedBase: string | null = null;
    let storedModel: string | null = null;
    try {
      const existing = await this.pool.query(
        `select base_url, model from provider_credentials
         where user_id = $1 and provider = $2`,
        [userId, update.provider],
      );
      const row = existing.rows[0];
      if (row) {
        storedBase = typeof row['base_url'] === 'string' ? row['base_url'] : null;
        storedModel = typeof row['model'] === 'string' ? row['model'] : null;
      }
    } catch (error) {
      throw new Error(`provider: get credentials: ${errorMessage(error)}`, { cause: error });
    }

    if (update.baseUrl !== undefined) storedBase = nilIfEmpty(update.baseUrl);
    if (update.model !== undefined) storedModel = nilIfEmpty(update.model);

    let sealed: Buffer | null = null;
    let clearKey = false;
    if (update.apiKey !== undefined) {
      if (update.apiKey === '') {
        clearKey = true;
      } else {
        if (!this.box) throw new ProviderError('encryption_unavailable');
        sealed = this.box.seal(Buffer.from(update.apiKey, 'utf8'));
      }
    }

    try {
      await this.pool.query(
        `insert into provider_credentials (user_id, provider, base_url, model, api_key_enc, updated_at)
         values ($1, $2, $3, $4, null, now())
         on conflict (user_id, provider) do update set
           base_url = excluded.base_url,
           model = excluded.model,
           updated_at = now()`,
        [userId, update.provider, storedBase, storedModel],
      );
    } catch (error) {
      throw new Error(`provider: upsert credentials: ${errorMessage(error)}`, { cause: error });
    }

    if (sealed !== null) {
      try {
        await this.pool.query(
          `update provider_credentials set api_key_enc = $3, updated_at = now()
           where user_id = $1 and provider = $2`,
          [userId, update.provider, sealed],
        );
      } catch (error) {
        throw new Error(`provider: store key: ${errorMessage(error)}`, { cause: error });
      }
    } else if (clearKey) {
      try {
        await this.pool.query(
          `update provider_credentials set api_key_enc = null, updated_at = now()
           where user_id = $1 and provider = $2`,
          [userId, update.provider],
        );
      } catch (error) {
        throw new Error(`provider: clear key: ${errorMessage(error)}`, { cause: error });
      }
    }

    if (update.visionOverride !== undefined) {
      const resolvedModel =
        storedModel !== null && storedModel !== '' ? storedModel : info.defaultModel;
      if (resolvedModel !== '') {
        await this.setVisionOverride(
          userId,
          visionOverrideKey(update.provider, resolvedModel),
          update.visionOverride,
        );
      }
    }

    try {
      await this.pool.query(
        `insert into provider_settings (user_id, provider, updated_at)
         values ($1, $2, now())
         on conflict (user_id) do update set provider = excluded.provider, updated_at = now()`,
        [userId, update.provider],
      );
    } catch (error) {
      throw new Error(`provider: upsert selection: ${errorMessage(error)}`, { cause: error });
    }

    return this.get(userId);
  }

  async credentials(userId: string, providerId: string): Promise<ProviderCredentials> {
    const info = lookupProvider(providerId);
    if (!info) throw new ProviderError('unknown_provider');

    let base: string | null = null;
    let model = '';
    let sealed: Uint8Array | null = null;
    try {
      const result = await this.pool.query(
        `select base_url, model, api_key_enc from provider_credentials
         where user_id = $1 and provider = $2`,
        [userId, providerId],
      );
      const row = result.rows[0];
      if (row) {
        base = typeof row['base_url'] === 'string' ? row['base_url'] : null;
        model = typeof row['model'] === 'string' ? row['model'] : '';
        if (isSealed(row['api_key_enc'])) sealed = row['api_key_enc'];
      }
    } catch (error) {
      throw new Error(`provider: key: ${errorMessage(error)}`, { cause: error });
    }

    const baseUrl =
      base !== null && base !== '' ? base : providerBaseUrl(providerId, this.relayUrl);
    let apiKey = '';
    if (sealed !== null) {
      if (!this.box) throw new ProviderError('encryption_unavailable');
      try {
        apiKey = this.box.open(sealed).toString('utf8');
      } catch (error) {
        throw new Error(`provider: decrypt key: ${errorMessage(error)}`, { cause: error });
      }
    }
    if (info.requiresKey && apiKey === '') throw new ProviderError('no_key');
    return { baseUrl, model, apiKey };
  }

  async models(
    providerId: string,
    baseUrl: string,
    apiKey: string,
    signal?: AbortSignal,
  ): Promise<string[]> {
    return fetchProviderModels(providerId, baseUrl, apiKey, {
      ...(signal === undefined ? {} : { signal }),
    });
  }

  async visionOverride(userId: string, key: string): Promise<boolean | null> {
    if (key === '') return null;
    let result;
    try {
      result = await this.pool.query(
        `select supports_images from model_vision_overrides
         where user_id = $1 and model = $2`,
        [userId, key],
      );
    } catch (error) {
      throw new Error(`provider: vision override: ${errorMessage(error)}`, { cause: error });
    }
    const row = result.rows[0];
    if (!row) return null;
    return row['supports_images'] === true;
  }

  async setVisionOverride(userId: string, key: string, supports: boolean | null): Promise<void> {
    try {
      if (supports === null) {
        await this.pool.query(
          'delete from model_vision_overrides where user_id = $1 and model = $2',
          [userId, key],
        );
        return;
      }
      await this.pool.query(
        `insert into model_vision_overrides (user_id, model, supports_images, updated_at)
         values ($1, $2, $3, now())
         on conflict (user_id, model) do update
         set supports_images = excluded.supports_images, updated_at = now()`,
        [userId, key, supports],
      );
    } catch (error) {
      throw new Error(`provider: set vision override: ${errorMessage(error)}`, { cause: error });
    }
  }

  private async credentialsInfo(
    userId: string,
    providerId: string,
  ): Promise<{ baseUrl: string; model: string; hasKey: boolean }> {
    const info = lookupProvider(providerId);
    if (!info) throw new ProviderError('unknown_provider');

    let row: Record<string, unknown> | undefined;
    try {
      const result = await this.pool.query(
        `select base_url, model, coalesce(length(api_key_enc), 0)::int as key_len
         from provider_credentials
         where user_id = $1 and provider = $2`,
        [userId, providerId],
      );
      row = result.rows[0] as Record<string, unknown> | undefined;
    } catch (error) {
      throw new Error(`provider: credentials: ${errorMessage(error)}`, { cause: error });
    }

    const storedBase = typeof row?.['base_url'] === 'string' ? row['base_url'] : null;
    const baseUrl =
      storedBase !== null && storedBase !== ''
        ? storedBase
        : providerBaseUrl(providerId, this.relayUrl);
    const model = typeof row?.['model'] === 'string' ? row['model'] : '';
    const keyLength = typeof row?.['key_len'] === 'number' ? row['key_len'] : 0;
    return { baseUrl, model, hasKey: keyLength > 0 };
  }

  private async configuredSet(userId: string): Promise<Set<string>> {
    let result;
    try {
      result = await this.pool.query(
        'select provider from provider_credentials where user_id = $1',
        [userId],
      );
    } catch (error) {
      throw new Error(`provider: configured: ${errorMessage(error)}`, { cause: error });
    }
    const set = new Set<string>();
    for (const row of result.rows) {
      const provider = row['provider'];
      if (typeof provider === 'string') set.add(provider);
    }
    return set;
  }
}
