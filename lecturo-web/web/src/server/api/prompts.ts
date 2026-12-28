import { PromptCapReachedError, PromptNotFoundError } from '../prompts/errors';
import { createPromptRepository, type PromptRecord } from '../prompts/repository';
import { PromptService } from '../prompts/service';
import { decodeJson, errorCodes, HttpError, jsonResponse, requirePool } from './http';
import type { ApiRoute, RequestContext } from './types';

interface PromptResponse {
  readonly id: string;
  readonly title: string;
  readonly body: string;
}

function toPromptResponse(prompt: PromptRecord): PromptResponse {
  return { id: prompt.id, title: prompt.title, body: prompt.body };
}

function requireUserId(rc: RequestContext): string {
  if (!rc.user) throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  return rc.user.id;
}

function promptService(rc: RequestContext): PromptService {
  return new PromptService(createPromptRepository(requirePool(rc.ctx)));
}

function invalidJson(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

type JsonObject = Readonly<Record<string, unknown>>;

/** Decodes an object body: JSON null is empty, arrays/scalars fail. */
function asJsonObject(value: unknown): JsonObject {
  if (value === null) return {};
  if (typeof value !== 'object' || Array.isArray(value)) throw invalidJson();
  return value as JsonObject;
}

/** A string field: missing/null is empty, any other type is a decode error. */
function stringField(record: JsonObject, name: string): string {
  const value = record[name];
  if (value === undefined || value === null) return '';
  if (typeof value !== 'string') throw invalidJson();
  return value;
}

/** A nullable string field: missing/null leaves the value unchanged. */
function optionalStringField(record: JsonObject, name: string): string | null {
  const value = record[name];
  if (value === undefined || value === null) return null;
  if (typeof value !== 'string') throw invalidJson();
  return value;
}

async function listPrompts(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = promptService(rc);
  try {
    const items = await service.list(userId);
    return jsonResponse({ items: items.map(toPromptResponse) }, 200);
  } catch (error) {
    console.error('listPrompts:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not load saved prompts.');
  }
}

async function createPrompt(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = promptService(rc);
  const body = asJsonObject(await decodeJson(rc.request));
  const title = stringField(body, 'title');
  const promptBody = stringField(body, 'body');

  if (title === '' || promptBody === '') {
    throw new HttpError(422, errorCodes.invalidPayload, 'A saved prompt needs a title and a body.');
  }

  try {
    const prompt = await service.create(userId, title, promptBody);
    return jsonResponse(toPromptResponse(prompt), 201);
  } catch (error) {
    if (error instanceof PromptCapReachedError) {
      throw new HttpError(
        409,
        errorCodes.promptCapReached,
        'You can keep at most twelve saved prompts.',
      );
    }
    console.error('createPrompt:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not save the prompt.');
  }
}

async function updatePrompt(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = promptService(rc);
  const body = asJsonObject(await decodeJson(rc.request));
  const title = optionalStringField(body, 'title');
  const promptBody = optionalStringField(body, 'body');

  try {
    const prompt = await service.update(userId, rc.params['id'] ?? '', title, promptBody);
    return jsonResponse(toPromptResponse(prompt), 200);
  } catch (error) {
    if (error instanceof PromptNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That prompt does not exist.');
    }
    console.error('updatePrompt:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not update the prompt.');
  }
}

async function deletePrompt(rc: RequestContext): Promise<Response> {
  const userId = requireUserId(rc);
  const service = promptService(rc);
  try {
    await service.delete(userId, rc.params['id'] ?? '');
    return new Response(null, { status: 204 });
  } catch (error) {
    if (error instanceof PromptNotFoundError) {
      throw new HttpError(404, errorCodes.notFound, 'That prompt does not exist.');
    }
    console.error('deletePrompt:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not delete the prompt.');
  }
}

/**
 * Saved prompt routes:
 * - GET    /api/v1/prompts
 * - POST   /api/v1/prompts       (title + body required, twelve-prompt cap)
 * - PUT    /api/v1/prompts/:id   (partial update)
 * - DELETE /api/v1/prompts/:id
 */
export const routes: ApiRoute[] = [
  { method: 'GET', pattern: '/api/v1/prompts', auth: 'user', handler: listPrompts },
  { method: 'POST', pattern: '/api/v1/prompts', auth: 'csrf', handler: createPrompt },
  { method: 'PUT', pattern: '/api/v1/prompts/:id', auth: 'csrf', handler: updatePrompt },
  { method: 'DELETE', pattern: '/api/v1/prompts/:id', auth: 'csrf', handler: deletePrompt },
];
