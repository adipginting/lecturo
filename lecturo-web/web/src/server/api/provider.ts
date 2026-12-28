import { decodeJson, errorCodes, HttpError, jsonResponse, requirePool } from './http';
import {
  lookupProvider,
  PostgresProviderRepository,
  ProviderError,
  ProviderService,
} from '../provider';
import type { ProviderSettings } from '../provider';
import type { ApiRoute, RequestContext } from './types';

function invalidPayload(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

/** A top-level JSON null is read as an empty object (all fields default). */
function asRecord(value: unknown): Record<string, unknown> {
  if (value === null) return {};
  if (typeof value !== 'object' || Array.isArray(value)) throw invalidPayload();
  return value as Record<string, unknown>;
}

function stringField(record: Record<string, unknown>, name: string): string {
  const value = record[name];
  if (value === undefined || value === null) return '';
  if (typeof value !== 'string') throw invalidPayload();
  return value;
}

/** A nullable string field: absent or null leaves the stored value unchanged. */
function optionalStringField(record: Record<string, unknown>, name: string): string | undefined {
  if (!(name in record)) return undefined;
  const value = record[name];
  if (value === null) return undefined;
  if (typeof value !== 'string') throw invalidPayload();
  return value;
}

/**
 * A nullable boolean field for visionOverride. Absent leaves the override unchanged;
 * null restores the model-family default; true/false stores an override.
 */
function optionalVisionOverride(record: Record<string, unknown>): boolean | null | undefined {
  if (!('visionOverride' in record)) return undefined;
  const value = record['visionOverride'];
  if (value === null) return null;
  if (typeof value !== 'boolean') throw invalidPayload();
  return value;
}

interface ParsedProviderUpdate {
  readonly provider: string;
  readonly baseUrl?: string;
  readonly model?: string;
  readonly apiKey?: string;
  readonly visionOverride?: boolean | null;
}

function parseProviderUpdate(value: unknown): ParsedProviderUpdate {
  const record = asRecord(value);
  const provider = stringField(record, 'provider');
  const baseUrl = optionalStringField(record, 'baseUrl');
  const model = optionalStringField(record, 'model');
  const apiKey = optionalStringField(record, 'apiKey');
  const visionOverride = optionalVisionOverride(record);
  return {
    provider,
    ...(baseUrl === undefined ? {} : { baseUrl }),
    ...(model === undefined ? {} : { model }),
    ...(apiKey === undefined ? {} : { apiKey }),
    ...(visionOverride === undefined ? {} : { visionOverride }),
  };
}

function emptyToNil(value: string): string | null {
  return value === '' ? null : value;
}

export interface ProviderSettingsJson {
  readonly provider: string;
  readonly baseUrl: string | null;
  readonly model: string | null;
  readonly hasKey: boolean;
  readonly modelSupportsImages: boolean;
  readonly destination: string;
  readonly providers: ProviderSettings['providers'];
}

function toSettingsResponse(settings: ProviderSettings): ProviderSettingsJson {
  return {
    provider: settings.provider,
    baseUrl: emptyToNil(settings.baseUrl),
    model: emptyToNil(settings.model),
    hasKey: settings.hasKey,
    modelSupportsImages: settings.modelSupportsImages,
    destination: settings.destination,
    providers: settings.providers,
  };
}

export interface ProviderRouteDeps {
  /** Tests may inject a service; production builds it from the request context. */
  readonly service?: (rc: RequestContext) => ProviderService;
}

function defaultService(rc: RequestContext): ProviderService {
  const pool = requirePool(rc.ctx);
  return new ProviderService(
    new PostgresProviderRepository(pool, rc.ctx.secretbox, rc.ctx.config.relayUrl),
  );
}

function logError(scope: string, error: unknown): void {
  console.error(`${scope}:`, error);
}

/**
 * Provider routes:
 * - GET /api/v1/provider (selected provider, catalogue, no secrets);
 * - PUT /api/v1/provider (partial update; "" clears, selecting a provider);
 * - GET /api/v1/provider/models (server-side model listing).
 */
export function createProviderRoutes(deps: ProviderRouteDeps = {}): ApiRoute[] {
  const serviceFor = deps.service ?? defaultService;

  async function getProviderSettings(rc: RequestContext): Promise<Response> {
    const service = serviceFor(rc);
    const userId = rc.user!.id;
    let settings: ProviderSettings;
    try {
      settings = await service.get(userId);
    } catch (error) {
      logError('getProviderSettings', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not load provider settings.');
    }
    return jsonResponse(toSettingsResponse(settings), 200);
  }

  async function updateProviderSettings(rc: RequestContext): Promise<Response> {
    const service = serviceFor(rc);
    const userId = rc.user!.id;
    const body = parseProviderUpdate(await decodeJson<unknown>(rc.request));
    if (body.provider === '') {
      throw new HttpError(422, errorCodes.invalidPayload, 'Choose a provider.');
    }

    let settings: ProviderSettings;
    try {
      settings = await service.save(userId, body);
    } catch (error) {
      if (error instanceof ProviderError) {
        switch (error.code) {
          case 'unknown_provider':
            throw new HttpError(422, errorCodes.invalidPayload, 'Unknown provider.');
          case 'unsupported_provider':
            throw new HttpError(
              422,
              errorCodes.invalidPayload,
              'That provider is not supported yet.',
            );
          case 'encryption_unavailable':
            throw new HttpError(
              503,
              errorCodes.encryptionUnavailable,
              'The server has no encryption key configured, so keys cannot be stored.',
            );
          default:
            break;
        }
      }
      logError('updateProviderSettings', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not save provider settings.');
    }
    return jsonResponse(toSettingsResponse(settings), 200);
  }

  async function listProviderModels(rc: RequestContext): Promise<Response> {
    const service = serviceFor(rc);
    const userId = rc.user!.id;

    let settings: ProviderSettings;
    try {
      settings = await service.get(userId);
    } catch (error) {
      logError('listProviderModels: settings', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not load provider settings.');
    }

    let credentials;
    try {
      credentials = await service.credentials(userId, settings.provider);
    } catch (error) {
      if (error instanceof ProviderError && error.code === 'no_key') {
        const info = lookupProvider(settings.provider);
        throw new HttpError(
          422,
          errorCodes.providerUnconfigured,
          `No API key configured for ${info?.label ?? ''}.`,
        );
      }
      logError('listProviderModels: credentials', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not read provider credentials.');
    }

    let models: string[];
    try {
      models = await service.models(
        settings.provider,
        credentials.baseUrl,
        credentials.apiKey,
        rc.request.signal,
      );
    } catch (error) {
      logError('listProviderModels: fetch', error);
      throw new HttpError(
        502,
        errorCodes.upstreamFailed,
        'The provider did not return a model list.',
      );
    }
    return jsonResponse({ items: models }, 200);
  }

  return [
    {
      method: 'GET',
      pattern: '/api/v1/provider',
      auth: 'user',
      handler: getProviderSettings,
    },
    {
      method: 'PUT',
      pattern: '/api/v1/provider',
      auth: 'csrf',
      handler: updateProviderSettings,
    },
    {
      method: 'GET',
      pattern: '/api/v1/provider/models',
      auth: 'user',
      handler: listProviderModels,
    },
  ];
}

export const routes: ApiRoute[] = createProviderRoutes();
