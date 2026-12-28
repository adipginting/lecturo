import type { Pool } from 'pg';
import {
  EncryptionUnavailableError,
  createServerSettingsService,
  type ServerSettings,
} from '../servers/service';
import { decodeJson, errorCodes, HttpError, jsonResponse, requirePool } from './http';
import type { ApiRoute, RequestContext } from './types';

interface ServerSettingsResponse {
  readonly calibreUrl: string | null;
  readonly calibreUser: string | null;
  readonly calibreHasPassword: boolean;
  readonly zoteroUserId: string | null;
  readonly zoteroHasKey: boolean;
}

function emptyToNil(value: string): string | null {
  return value === '' ? null : value;
}

function toResponse(settings: ServerSettings): ServerSettingsResponse {
  return {
    calibreUrl: emptyToNil(settings.calibreUrl),
    calibreUser: emptyToNil(settings.calibreUser),
    calibreHasPassword: settings.hasCalibrePassword,
    zoteroUserId: emptyToNil(settings.zoteroUserId),
    zoteroHasKey: settings.hasZoteroKey,
  };
}

function invalidPayload(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * The body is an object of nullable string fields: a missing or null field
 * leaves the value unchanged, a string is the value, and any other shape is a
 * decode failure (400 invalid_payload). A top-level `null` is an empty object.
 */
function optionalStringField(record: Record<string, unknown>, name: string): string | undefined {
  const raw = record[name];
  if (raw === undefined || raw === null) return undefined;
  if (typeof raw !== 'string') throw invalidPayload();
  return raw;
}

function parseBody(value: unknown): Record<string, unknown> {
  if (value === null) return {};
  if (!isObject(value)) throw invalidPayload();
  return value;
}

function serviceFor(pool: Pool, rc: RequestContext) {
  return createServerSettingsService(pool, rc.ctx.secretbox);
}

async function getServerSettings(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  try {
    const settings = await serviceFor(pool, rc).get(user.id);
    return jsonResponse(toResponse(settings), 200);
  } catch (error) {
    console.error('getServerSettings:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not load server settings.');
  }
}

async function updateServerSettings(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');

  const body = parseBody(await decodeJson(rc.request));
  const update = {
    calibreUrl: optionalStringField(body, 'calibreUrl'),
    calibreUser: optionalStringField(body, 'calibreUser'),
    calibrePassword: optionalStringField(body, 'calibrePassword'),
    zoteroUserId: optionalStringField(body, 'zoteroUserId'),
    zoteroApiKey: optionalStringField(body, 'zoteroApiKey'),
  };

  try {
    const settings = await serviceFor(pool, rc).save(user.id, update);
    return jsonResponse(toResponse(settings), 200);
  } catch (error) {
    if (error instanceof EncryptionUnavailableError) {
      throw new HttpError(
        503,
        errorCodes.encryptionUnavailable,
        'The server has no encryption key configured, so passwords cannot be stored.',
      );
    }
    console.error('updateServerSettings:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not save server settings.');
  }
}

/**
 * Server settings routes:
 * - GET /api/v1/servers -> non-secret settings view;
 * - PUT /api/v1/servers -> partial update (omitted fields unchanged, `""`
 *   clears), secrets sealed with the configured encryption key.
 */
export const routes: ApiRoute[] = [
  {
    method: 'GET',
    pattern: '/api/v1/servers',
    auth: 'user',
    handler: getServerSettings,
  },
  {
    method: 'PUT',
    pattern: '/api/v1/servers',
    auth: 'csrf',
    handler: updateServerSettings,
  },
];
