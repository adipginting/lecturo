import type { Pool } from 'pg';
import { createSkillsService } from '../skills/service';
import type { RemoteSkill, Skill, SkillRun } from '../skills/types';
import { decodeJson, errorCodes, HttpError, jsonResponse, queryParam, requirePool } from './http';
import type { ApiRoute, RequestContext } from './types';

interface SkillResponse {
  readonly id: string;
  readonly skillId: string;
  readonly name: string;
  readonly description: string;
  readonly author: string;
  readonly version: string;
  readonly scope: string;
  readonly trigger: string;
  readonly prompt: string;
  readonly price: string;
  readonly enabled: boolean;
}

interface RemoteSkillResponse {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  readonly author: string;
  readonly version: string;
  readonly scope: string;
  readonly trigger: string;
  readonly prompt: string;
  readonly price: string;
  readonly paid: boolean;
}

interface SkillRunResponse {
  readonly id: string;
  readonly skillId: string;
  readonly skillName: string;
  readonly documentId: string | null;
  readonly status: string;
  readonly result: string;
  readonly error: string;
  readonly createdAt: string;
}

function toSkillResponse(skill: Skill): SkillResponse {
  return {
    id: skill.id,
    skillId: skill.skillId,
    name: skill.name,
    description: skill.description,
    author: skill.author,
    version: skill.version,
    scope: skill.scope,
    trigger: skill.trigger,
    prompt: skill.prompt,
    price: skill.price,
    enabled: skill.enabled,
  };
}

function toRemoteSkillResponse(skill: RemoteSkill): RemoteSkillResponse {
  return {
    id: skill.skillId,
    name: skill.name,
    description: skill.description,
    author: skill.author,
    version: skill.version,
    scope: skill.scope,
    trigger: skill.trigger,
    prompt: skill.prompt,
    price: skill.price,
    paid: skill.price !== '' && skill.price !== 'free',
  };
}

function toSkillRunResponse(run: SkillRun): SkillRunResponse {
  return {
    id: run.id,
    skillId: run.skillId,
    skillName: run.skillName,
    documentId: run.documentId,
    status: run.status,
    result: run.result,
    error: run.error,
    createdAt: run.createdAt,
  };
}

function invalidPayload(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function parseBody(value: unknown): Record<string, unknown> {
  if (value === null) return {};
  if (!isObject(value)) throw invalidPayload();
  return value;
}

/** String fields: missing/null is `""`, any non-string is invalid JSON. */
function stringField(record: Record<string, unknown>, name: string): string {
  const raw = record[name];
  if (raw === undefined || raw === null) return '';
  if (typeof raw !== 'string') throw invalidPayload();
  return raw;
}

/** Boolean field: missing/null is false, any non-bool is invalid JSON. */
function boolField(record: Record<string, unknown>, name: string): boolean {
  const raw = record[name];
  if (raw === undefined || raw === null) return false;
  if (typeof raw !== 'boolean') throw invalidPayload();
  return raw;
}

function serviceFor(pool: Pool) {
  return createSkillsService(pool);
}

async function listSkills(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  try {
    const installed = await serviceFor(pool).list(user.id);
    return jsonResponse({ items: installed.map(toSkillResponse) }, 200);
  } catch (error) {
    console.error('listSkills:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not load skills.');
  }
}

async function browseSkills(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const body = parseBody(await decodeJson(rc.request));
  const url = stringField(body, 'url');

  try {
    const catalog = await serviceFor(pool).browse(url);
    return jsonResponse({ items: catalog.map(toRemoteSkillResponse) }, 200);
  } catch (error) {
    console.error('browseSkills:', error);
    throw new HttpError(502, errorCodes.upstreamFailed, 'Could not reach the marketplace.');
  }
}

async function installSkill(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const body = parseBody(await decodeJson(rc.request));

  const id = stringField(body, 'id');
  const skill: RemoteSkill = {
    skillId: id,
    name: stringField(body, 'name'),
    description: stringField(body, 'description'),
    author: stringField(body, 'author'),
    version: stringField(body, 'version'),
    scope: stringField(body, 'scope'),
    trigger: stringField(body, 'trigger'),
    prompt: stringField(body, 'prompt'),
    price: stringField(body, 'price'),
  };
  boolField(body, 'paid');
  if (id === '') {
    throw new HttpError(422, errorCodes.invalidPayload, 'A skill needs an id.');
  }

  try {
    await serviceFor(pool).install(user.id, skill);
    return new Response(null, { status: 204 });
  } catch (error) {
    console.error('installSkill:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not install the skill.');
  }
}

async function setSkillEnabled(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const body = parseBody(await decodeJson(rc.request));
  const enabled = boolField(body, 'enabled');
  const skillId = rc.params['id'] ?? '';

  try {
    await serviceFor(pool).setEnabled(user.id, skillId, enabled);
    return new Response(null, { status: 204 });
  } catch (error) {
    console.error('setSkillEnabled:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not update the skill.');
  }
}

async function deleteSkill(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const skillId = rc.params['id'] ?? '';

  try {
    await serviceFor(pool).uninstall(user.id, skillId);
    return new Response(null, { status: 204 });
  } catch (error) {
    console.error('deleteSkill:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not remove the skill.');
  }
}

async function listSkillRuns(rc: RequestContext): Promise<Response> {
  const pool = requirePool(rc.ctx);
  const user = rc.user;
  if (!user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  const raw = queryParam(rc, 'documentId');
  const documentId = raw === null || raw === '' ? null : raw;

  try {
    const runs = await serviceFor(pool).runs(user.id, documentId);
    return jsonResponse({ items: runs.map(toSkillRunResponse) }, 200);
  } catch (error) {
    console.error('listSkillRuns:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not load skill runs.');
  }
}

/**
 * Skills routes:
 * - GET /api/v1/skills -> installed skills;
 * - GET /api/v1/skills/runs?documentId= -> recent runs;
 * - POST /api/v1/skills/browse -> fetch a marketplace JSON URL server-side;
 * - POST /api/v1/skills -> install a catalog entry (204);
 * - PATCH /api/v1/skills/:id -> `{enabled}` (204);
 * - DELETE /api/v1/skills/:id -> uninstall (204).
 */
export const routes: ApiRoute[] = [
  { method: 'GET', pattern: '/api/v1/skills', auth: 'user', handler: listSkills },
  { method: 'GET', pattern: '/api/v1/skills/runs', auth: 'user', handler: listSkillRuns },
  { method: 'POST', pattern: '/api/v1/skills/browse', auth: 'csrf', handler: browseSkills },
  { method: 'POST', pattern: '/api/v1/skills', auth: 'csrf', handler: installSkill },
  { method: 'PATCH', pattern: '/api/v1/skills/:id', auth: 'csrf', handler: setSkillEnabled },
  { method: 'DELETE', pattern: '/api/v1/skills/:id', auth: 'csrf', handler: deleteSkill },
];
