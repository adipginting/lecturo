// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import type { Pool } from 'pg';
import {
  ChatEngine,
  ChatService,
  SUMMARISE_SYSTEM,
  type ChatEngineDeps,
  type Conversation,
  type Message,
} from '../chat';
import { MemoryChatRepository } from '../chat/test-support';
import type { IdentityService } from '../identity/service';
import { parseSseText, type LlmClient, type LlmRequest, type OnDelta, type Usage } from '../llm';
import { ProviderError, lookupProvider } from '../provider';
import { loadConfig } from '../config';
import { handleApi } from './index';
import { createConversationRoutes, routes } from './conversations';
import type { ServerContext } from './types';

const USER = {
  id: '01900000-0000-7000-8000-000000000001',
  email: 'reader@example.com',
  createdAt: '2026-01-01T00:00:00.000Z',
};
const OTHER_USER_ID = '01900000-0000-7000-8000-000000000002';
const BASE = 'http://localhost';
const ZERO_USAGE: Usage = { promptTokens: 0, completionTokens: 0 };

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
    config: loadConfig({ LECTURO_COOKIE_SECURE: 'false' }),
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

class RouteProviderAccess {
  selected = 'openai';
  getError: Error | null = null;
  readonly configured = new Map<string, { baseUrl?: string; model?: string; apiKey?: string }>();
  readonly overrides = new Map<string, boolean>();

  configure(
    providerId: string,
    values: { baseUrl?: string; model?: string; apiKey?: string },
  ): void {
    this.configured.set(providerId, values);
  }

  async get(): Promise<{
    provider: string;
    baseUrl: string;
    model: string;
    hasKey: boolean;
    modelSupportsImages: boolean;
    destination: string;
    providers: never[];
  }> {
    if (this.getError) throw this.getError;
    return {
      provider: this.selected,
      baseUrl: '',
      model: '',
      hasKey: false,
      modelSupportsImages: false,
      destination: '',
      providers: [],
    };
  }

  async credentials(
    _userId: string,
    providerId: string,
  ): Promise<{ baseUrl: string; model: string; apiKey: string }> {
    const info = lookupProvider(providerId);
    if (!info) throw new ProviderError('unknown_provider');
    const stored = this.configured.get(providerId);
    const apiKey = stored?.apiKey ?? '';
    if (info.requiresKey && apiKey === '') throw new ProviderError('no_key');
    return {
      baseUrl: stored?.baseUrl ?? info.defaultBaseUrl ?? '',
      model: stored?.model ?? '',
      apiKey,
    };
  }

  async visionOverride(_userId: string, key: string): Promise<boolean | null> {
    const value = this.overrides.get(key);
    return value === undefined ? null : value;
  }
}

class RouteLlm implements LlmClient {
  readonly requests: LlmRequest[] = [];

  constructor(
    public handler: (
      request: LlmRequest,
      onDelta: OnDelta,
    ) => Usage | Promise<Usage> = defaultLlmHandler,
  ) {}

  async stream(request: LlmRequest, onDelta: OnDelta): Promise<Usage> {
    this.requests.push({
      ...request,
      ...(request.messages
        ? { messages: request.messages.map((message) => ({ ...message })) }
        : {}),
    });
    return this.handler(request, onDelta);
  }
}

async function defaultLlmHandler(request: LlmRequest, onDelta: OnDelta): Promise<Usage> {
  if (request.system === SUMMARISE_SYSTEM) {
    await onDelta('SUMMARY');
    return ZERO_USAGE;
  }
  for (const piece of ['Hello', ', ', 'world']) await onDelta(piece);
  return ZERO_USAGE;
}

interface SetupOptions {
  readonly handler?: (request: LlmRequest, onDelta: OnDelta) => Usage | Promise<Usage>;
  readonly selected?: string;
  readonly extras?: Partial<ChatEngineDeps>;
}

function setup(options: SetupOptions = {}) {
  const repo = new MemoryChatRepository();
  const provider = new RouteProviderAccess();
  provider.selected = options.selected ?? 'openai';
  provider.configure('openai', {
    baseUrl: 'http://upstream.test',
    model: 'test-model',
    apiKey: 'sk-test',
  });
  const llm = new RouteLlm(options.handler);
  const engine = new ChatEngine({
    chat: new ChatService(repo),
    provider,
    llmClientFor: () => llm,
    logger: { error: () => undefined },
    ...options.extras,
  });
  const routesUnderTest = createConversationRoutes({ engine: () => engine });
  const call = async (path: string, opts: RequestOptions = {}): Promise<Response> =>
    handleApi(request(path, opts), context(), routesUnderTest);
  return { repo, provider, llm, engine, call };
}

async function draft(
  repo: MemoryChatRepository,
  options: {
    userId?: string;
    provider?: string;
    excerpt?: { text: string | null; imageId: string | null };
    documentId?: string | null;
    documentTitle?: string | null;
    documentLocator?: string | null;
  } = {},
): Promise<Conversation> {
  return repo.createDraft({
    userId: options.userId ?? USER.id,
    provider: options.provider ?? 'openai',
    excerpt: options.excerpt ?? { text: 'A passage.', imageId: null },
    documentId: options.documentId ?? null,
    documentTitle: options.documentTitle ?? null,
    documentLocator: options.documentLocator ?? null,
    promptId: null,
  });
}

async function jsonOf(response: Response): Promise<Record<string, any>> {
  return (await response.json()) as Record<string, any>;
}

function errorOf(body: Record<string, any>): { code: string; message: string } {
  return body['error'] as { code: string; message: string };
}

function sseEvents(text: string): { event: string; data: any }[] {
  return parseSseText(text).map((event) => ({
    event: event.event,
    data: JSON.parse(event.data) as unknown,
  }));
}

describe('conversation routes', () => {
  it('exposes the expected methods, patterns and auth levels', () => {
    expect(routes.map((route) => `${route.method} ${route.pattern} ${route.auth}`)).toEqual([
      'GET /api/v1/conversations user',
      'POST /api/v1/conversations csrf',
      'GET /api/v1/conversations/:id user',
      'PATCH /api/v1/conversations/:id csrf',
      'DELETE /api/v1/conversations/:id csrf',
      'GET /api/v1/conversations/:id/messages user',
      'POST /api/v1/conversations/:id/messages csrf',
      'POST /api/v1/conversations/:id/compact csrf',
    ]);
  });

  it('creates a draft from an excerpt, copying the document trace and letting locator win', async () => {
    const trace = vi.fn(async () => ({ title: 'Meditations', locator: '12' }));
    const { call, repo } = setup({ extras: { documents: { getTrace: trace } } });
    const response = await call('/api/v1/conversations', {
      method: 'POST',
      body: {
        documentId: 'doc-1',
        excerpt: '  Throw away thy books.  ',
        locator: '99',
        promptId: 'prompt-1',
        provider: 'openai',
        model: 'ignored',
      },
    });
    expect(response.status).toBe(201);
    const body = await jsonOf(response);
    expect(body).toMatchObject({
      provider: 'openai',
      title: 'New conversation',
      excerpt: 'Throw away thy books.',
      isDraft: true,
      sentAt: null,
      documentId: 'doc-1',
      documentTitle: 'Meditations',
      locator: '99',
      promptId: null,
      contextImageId: null,
    });
    expect(typeof body['id']).toBe('string');
    expect(typeof body['createdAt']).toBe('string');
    expect(typeof body['updatedAt']).toBe('string');
    expect(trace).toHaveBeenCalledWith(USER.id, 'doc-1');
    const stored = await repo.get(USER.id, body['id']);
    expect(stored.conversation.documentLocator).toBe('99');
    expect(stored.conversation.documentTitle).toBe('Meditations');
  });

  it('allows a crop-only draft and defaults the provider from settings', async () => {
    const { call } = setup({ selected: 'anthropic' });
    const response = await call('/api/v1/conversations', {
      method: 'POST',
      body: { imageId: 'img-1' },
    });
    expect(response.status).toBe(201);
    expect(await jsonOf(response)).toMatchObject({
      provider: 'anthropic',
      excerpt: '',
      contextImageId: 'img-1',
      title: 'New conversation',
      isDraft: true,
    });
  });

  it('ignores a document lookup failure when creating a draft', async () => {
    const { call } = setup({
      extras: {
        documents: {
          getTrace: vi.fn(async () => {
            throw new Error('missing');
          }),
        },
      },
    });
    const response = await call('/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'A passage.', documentId: 'doc-missing', provider: 'openai' },
    });
    expect(response.status).toBe(201);
    expect((await jsonOf(response))['documentTitle']).toBeNull();
  });

  it('validates create bodies and maps failures to API errors', async () => {
    const { call, repo, provider } = setup();
    for (const body of [{}, { excerpt: '   ', imageId: null }, null]) {
      const response = await call('/api/v1/conversations', { method: 'POST', body });
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: { code: 'invalid_payload', message: 'An excerpt or a crop is needed.' },
      });
    }
    const unknown = await call('/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'hi', provider: 'nope' },
    });
    expect(unknown.status).toBe(422);
    expect(await unknown.json()).toEqual({
      error: { code: 'invalid_payload', message: 'Unknown provider.' },
    });
    for (const body of [
      { excerpt: 5 },
      { excerpt: 'hi', provider: 5 },
      { excerpt: 'hi', imageId: 5 },
      { excerpt: 'hi', locator: [] },
      [],
    ]) {
      const response = await call('/api/v1/conversations', { method: 'POST', body });
      expect(response.status).toBe(400);
      expect(errorOf(await jsonOf(response)).code).toBe('invalid_payload');
    }
    const badJson = await call('/api/v1/conversations', {
      method: 'POST',
      rawBody: '{',
    });
    expect(badJson.status).toBe(400);
    expect(errorOf(await jsonOf(badJson))).toEqual({
      code: 'invalid_payload',
      message: 'The request body is not valid JSON.',
    });
    const noCsrf = await call('/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'hi' },
      csrf: false,
    });
    expect(noCsrf.status).toBe(403);
    expect(errorOf(await jsonOf(noCsrf)).code).toBe('csrf_failed');
    const noSession = await call('/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'hi' },
      cookie: false,
    });
    expect(noSession.status).toBe(401);

    provider.getError = new Error('db down');
    const settingsFailure = await call('/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'hi' },
    });
    expect(settingsFailure.status).toBe(500);
    expect(await settingsFailure.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not load provider settings.' },
    });
    provider.getError = null;

    vi.spyOn(repo, 'createDraft').mockRejectedValue(new Error('insert failed'));
    const storeFailure = await call('/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'hi', provider: 'openai' },
    });
    expect(storeFailure.status).toBe(500);
    expect(await storeFailure.json()).toEqual({
      error: { code: 'internal_error', message: 'Could not start the draft.' },
    });
  });

  it('lists only the signed-in user conversations with status and document filters', async () => {
    const { repo, call } = setup();
    const draftOne = await draft(repo, { documentId: 'doc-1' });
    const sentOne = await draft(repo, { documentId: 'doc-1' });
    await repo.markSent(USER.id, sentOne.id, 'first');
    const draftTwo = await draft(repo, { documentId: 'doc-2' });
    const other = await draft(repo, { userId: OTHER_USER_ID, documentId: 'doc-1' });

    const all = await call('/api/v1/conversations');
    expect(all.status).toBe(200);
    const allBody = await jsonOf(all);
    const allIds = allBody['items'].map((item: { id: string }) => item.id);
    expect(allIds).toContain(draftOne.id);
    expect(allIds).toContain(sentOne.id);
    expect(allIds).toContain(draftTwo.id);
    expect(allIds).not.toContain(other.id);
    // The later draft was created after the first one was sent, so it sorts first.
    expect(allIds[0]).toBe(draftTwo.id);
    const sentItem = allBody['items'].find((item: { id: string }) => item.id === sentOne.id);
    expect(sentItem).toMatchObject({
      id: sentOne.id,
      isDraft: false,
      title: 'first',
      excerpt: 'A passage.',
      provider: 'openai',
    });
    expect(sentItem['sentAt']).toEqual(expect.any(String));

    const drafts = await jsonOf(await call('/api/v1/conversations?status=draft'));
    expect(drafts['items'].map((item: { id: string }) => item.id).sort()).toEqual(
      [draftOne.id, draftTwo.id].sort(),
    );
    const sent = await jsonOf(await call('/api/v1/conversations?status=sent'));
    expect(sent['items'].map((item: { id: string }) => item.id)).toEqual([sentOne.id]);
    const byDocument = await jsonOf(await call('/api/v1/conversations?documentId=doc-1'));
    expect(byDocument['items'].map((item: { id: string }) => item.id).sort()).toEqual(
      [draftOne.id, sentOne.id].sort(),
    );
    const bogus = await jsonOf(await call('/api/v1/conversations?status=bogus'));
    expect(bogus['items']).toEqual([]);
  });

  it('gets a conversation with its messages and hides other users conversations', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo, {
      documentTitle: 'Meditations',
      documentLocator: '12',
    });
    await repo.appendMessage(USER.id, conversation.id, 'user', 'q');
    await repo.appendMessage(USER.id, conversation.id, 'assistant', 'a');

    const response = await call(`/api/v1/conversations/${conversation.id}`);
    expect(response.status).toBe(200);
    const body = await jsonOf(response);
    expect(body).toMatchObject({
      id: conversation.id,
      title: 'New conversation',
      excerpt: 'A passage.',
      documentTitle: 'Meditations',
      locator: '12',
      provider: 'openai',
      isDraft: true,
      sentAt: null,
    });
    expect(body['messages']).toHaveLength(2);
    expect(body['messages'][0]).toMatchObject({
      conversationId: conversation.id,
      role: 'user',
      content: 'q',
      isSummary: false,
      superseded: false,
    });
    expect(body['messages'][0]['createdAt']).toEqual(expect.any(String));
    expect(body['messages'][0]).not.toHaveProperty('imageId');

    const other = await draft(repo, { userId: OTHER_USER_ID });
    const hidden = await call(`/api/v1/conversations/${other.id}`);
    expect(hidden.status).toBe(404);
    expect(await hidden.json()).toEqual({
      error: { code: 'not_found', message: 'That conversation does not exist.' },
    });
    const missing = await call('/api/v1/conversations/conv-missing');
    expect(missing.status).toBe(404);
  });

  it('renames, switches provider/model and validates PATCH', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo);
    const renamed = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: { title: '  New   Name  ' },
    });
    expect(renamed.status).toBe(200);
    expect((await jsonOf(renamed))['title']).toBe('New Name');
    expect((await repo.get(USER.id, conversation.id)).conversation.title).toBe('New Name');

    const blank = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: { title: '   ' },
    });
    expect((await jsonOf(blank))['title']).toBe('New Name');

    const switched = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: { provider: 'anthropic', model: 'claude-x', title: 'Switched' },
    });
    expect(switched.status).toBe(200);
    expect(await jsonOf(switched)).toMatchObject({
      title: 'Switched',
      provider: 'anthropic',
    });
    expect((await repo.get(USER.id, conversation.id)).conversation.provider).toBe('anthropic');

    const nullBody = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: null,
    });
    expect(nullBody.status).toBe(200);
    expect((await jsonOf(nullBody))['title']).toBe('Switched');

    const unknown = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: { provider: 'nope', title: 'Should not apply' },
    });
    expect(unknown.status).toBe(422);
    expect(await unknown.json()).toEqual({
      error: { code: 'invalid_payload', message: 'Unknown provider.' },
    });
    expect((await repo.get(USER.id, conversation.id)).conversation.title).toBe('Switched');
    const emptyProvider = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: { provider: '' },
    });
    expect(emptyProvider.status).toBe(422);
    const badType = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'PATCH',
      body: { title: 5 },
    });
    expect(badType.status).toBe(400);

    const other = await draft(repo, { userId: OTHER_USER_ID });
    const hidden = await call(`/api/v1/conversations/${other.id}`, {
      method: 'PATCH',
      body: { title: 'x' },
    });
    expect(hidden.status).toBe(404);
  });

  it('deletes a conversation with the expected status codes', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo);
    const response = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'DELETE',
    });
    expect(response.status).toBe(204);
    expect(await response.text()).toBe('');
    expect((await call(`/api/v1/conversations/${conversation.id}`)).status).toBe(404);
    const again = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'DELETE',
    });
    expect(again.status).toBe(404);
    expect(await again.json()).toEqual({
      error: { code: 'not_found', message: 'That conversation does not exist.' },
    });
    const other = await draft(repo, { userId: OTHER_USER_ID });
    const hidden = await call(`/api/v1/conversations/${other.id}`, {
      method: 'DELETE',
    });
    expect(hidden.status).toBe(404);
    const noCsrf = await call(`/api/v1/conversations/${conversation.id}`, {
      method: 'DELETE',
      csrf: false,
    });
    expect(noCsrf.status).toBe(403);
  });

  it('lists messages oldest first and only for the owner', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo);
    await repo.appendMessage(USER.id, conversation.id, 'user', 'q1');
    await repo.appendMessage(USER.id, conversation.id, 'assistant', 'a1');
    const response = await call(`/api/v1/conversations/${conversation.id}/messages`);
    expect(response.status).toBe(200);
    const body = await jsonOf(response);
    expect(body['items'].map((item: { content: string }) => item.content)).toEqual(['q1', 'a1']);
    const other = await draft(repo, { userId: OTHER_USER_ID });
    const hidden = await call(`/api/v1/conversations/${other.id}/messages`);
    expect(hidden.status).toBe(404);
    const missing = await call('/api/v1/conversations/conv-missing/messages');
    expect(missing.status).toBe(404);
  });

  it('sends a non-streaming message, persists both turns and marks the draft sent', async () => {
    const { repo, llm, call } = setup();
    const conversation = await draft(repo);
    const response = await call(`/api/v1/conversations/${conversation.id}/messages?stream=false`, {
      method: 'POST',
      body: { content: 'Why?' },
    });
    expect(response.status).toBe(200);
    const body = await jsonOf(response);
    expect(body).toMatchObject({
      conversationId: conversation.id,
      role: 'assistant',
      content: 'Hello, world',
      isSummary: false,
      superseded: false,
    });
    expect(typeof body['id']).toBe('string');
    expect(typeof body['createdAt']).toBe('string');

    const detail = await repo.get(USER.id, conversation.id);
    expect(detail.conversation.title).toBe('Why?');
    expect(detail.conversation.sentAt).not.toBeNull();
    expect(detail.messages.map((message) => `${message.role}:${message.content}`)).toEqual([
      'user:Why?',
      'assistant:Hello, world',
    ]);
    expect(llm.requests[0]?.messages).toEqual([{ role: 'user', content: 'Why?' }]);
    expect(llm.requests[0]?.system).toContain('Passage:\nA passage.');
  });

  it('validates the message body before touching the conversation', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo);
    for (const body of [{}, { content: '   ' }, { content: null }, null]) {
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body },
      );
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: { code: 'invalid_payload', message: 'The message is empty.' },
      });
    }
    for (const body of [{ content: 5 }, { content: 'hi', imageId: 5 }, []]) {
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body },
      );
      expect(response.status).toBe(400);
      expect(errorOf(await jsonOf(response)).code).toBe('invalid_payload');
    }
    const missing = await call('/api/v1/conversations/conv-missing/messages?stream=false', {
      method: 'POST',
      body: { content: 'hi' },
    });
    expect(missing.status).toBe(404);
    expect(await missing.json()).toEqual({
      error: { code: 'not_found', message: 'That conversation does not exist.' },
    });
    const noCsrf = await call(`/api/v1/conversations/${conversation.id}/messages?stream=false`, {
      method: 'POST',
      body: { content: 'hi' },
      csrf: false,
    });
    expect(noCsrf.status).toBe(403);
  });

  it('maps provider, vision and persistence failures for non-streaming messages', async () => {
    {
      const { repo, call } = setup();
      const conversation = await draft(repo, { provider: 'anthropic' });
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body: { content: 'hi' } },
      );
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: {
          code: 'provider_unconfigured',
          message: 'No API key is configured for this provider.',
        },
      });
      expect(await repo.messages(USER.id, conversation.id)).toEqual([]);
    }
    {
      const { repo, call } = setup({
        extras: { llmClientFor: undefined as unknown as ChatEngineDeps['llmClientFor'] },
      });
      const conversation = await draft(repo, { provider: 'copilot' });
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body: { content: 'hi' } },
      );
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: { code: 'invalid_payload', message: 'That provider is not supported.' },
      });
    }
    {
      const { repo, call } = setup();
      const conversation = await draft(repo, {
        provider: 'openai',
        excerpt: { text: null, imageId: 'img-1' },
      });
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body: { content: 'hi' } },
      );
      expect(response.status).toBe(422);
      expect(await response.json()).toEqual({
        error: {
          code: 'vision_unsupported',
          message: 'This model cannot read images. Choose a vision-capable provider in Settings.',
        },
      });
    }
    {
      const { repo, call } = setup({
        handler: async () => {
          throw new Error('llm: provider error: 500 Internal Server Error: boom');
        },
      });
      const conversation = await draft(repo);
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body: { content: 'hi' } },
      );
      expect(response.status).toBe(502);
      expect(await response.json()).toEqual({
        error: { code: 'upstream_failed', message: 'The model could not be reached.' },
      });
      // The user turn was persisted before the failing call.
      expect((await repo.messages(USER.id, conversation.id)).map((m) => m.role)).toEqual(['user']);
    }
    {
      const { repo, call } = setup();
      const conversation = await draft(repo);
      vi.spyOn(repo, 'appendMessage').mockRejectedValue(new Error('insert failed'));
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body: { content: 'hi' } },
      );
      expect(response.status).toBe(500);
      expect(await response.json()).toEqual({
        error: { code: 'internal_error', message: 'Could not save the message.' },
      });
    }
    {
      const { repo, call } = setup();
      const conversation = await draft(repo);
      const original = repo.appendMessage.bind(repo);
      vi.spyOn(repo, 'appendMessage').mockImplementation(async (...args) => {
        if (args[2] === 'assistant') throw new Error('insert failed');
        return original(...args);
      });
      const response = await call(
        `/api/v1/conversations/${conversation.id}/messages?stream=false`,
        { method: 'POST', body: { content: 'hi' } },
      );
      expect(response.status).toBe(500);
      expect(await response.json()).toEqual({
        error: { code: 'internal_error', message: 'Could not save the reply.' },
      });
    }
  });

  it('streams named SSE events by default and persists the reply with done', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo);
    const response = await call(`/api/v1/conversations/${conversation.id}/messages`, {
      method: 'POST',
      body: { content: 'Tell me' },
    });
    expect(response.status).toBe(200);
    expect(response.headers.get('content-type')).toBe('text/event-stream');
    expect(response.headers.get('cache-control')).toBe('no-cache');
    expect(response.headers.get('connection')).toBe('keep-alive');
    expect(response.headers.get('x-accel-buffering')).toBe('no');

    const events = sseEvents(await response.text());
    expect(events.map((event) => event.event)).toEqual(['delta', 'delta', 'delta', 'done']);
    expect(events.slice(0, 3).map((event) => event.data)).toEqual([
      { text: 'Hello' },
      { text: ', ' },
      { text: 'world' },
    ]);
    const done = events[3]?.data as { message: Message };
    expect(done.message).toMatchObject({
      conversationId: conversation.id,
      role: 'assistant',
      content: 'Hello, world',
      isSummary: false,
      superseded: false,
    });
    expect(typeof done.message.createdAt).toBe('string');

    const detail = await repo.get(USER.id, conversation.id);
    expect(detail.conversation.title).toBe('Tell me');
    expect(detail.conversation.sentAt).not.toBeNull();
    expect(detail.messages.map((message) => `${message.role}:${message.content}`)).toEqual([
      'user:Tell me',
      'assistant:Hello, world',
    ]);
  });

  it('streams an upstream error (including quota detail) without persisting a reply', async () => {
    const quotaMessage =
      'llm: provider error: 429 Too Many Requests: {"error":{"code":"quota_exceeded","message":"Daily free limit reached (20 requests). It resets at midnight UTC."}}';
    const { repo, call } = setup({
      handler: async (_request, onDelta) => {
        await onDelta('partial');
        throw new Error(quotaMessage);
      },
    });
    const conversation = await draft(repo);
    const response = await call(`/api/v1/conversations/${conversation.id}/messages`, {
      method: 'POST',
      body: { content: 'Tell me' },
    });
    expect(response.status).toBe(200);
    const events = sseEvents(await response.text());
    expect(events.map((event) => event.event)).toEqual(['delta', 'error']);
    expect(events[0]?.data).toEqual({ text: 'partial' });
    expect(events[1]?.data).toEqual({
      error: { code: 'upstream_failed', message: quotaMessage },
    });
    expect((await repo.messages(USER.id, conversation.id)).map((m) => m.role)).toEqual(['user']);
    const detail = await repo.get(USER.id, conversation.id);
    expect(detail.conversation.sentAt).toBeNull();
    expect(detail.conversation.title).toBe('New conversation');
  });

  it('streams an internal error event when the reply cannot be saved', async () => {
    const { repo, call } = setup();
    const conversation = await draft(repo);
    const original = repo.appendMessage.bind(repo);
    vi.spyOn(repo, 'appendMessage').mockImplementation(async (...args) => {
      if (args[2] === 'assistant') throw new Error('insert failed');
      return original(...args);
    });
    const response = await call(`/api/v1/conversations/${conversation.id}/messages`, {
      method: 'POST',
      body: { content: 'Tell me' },
    });
    const events = sseEvents(await response.text());
    expect(events.map((event) => event.event)).toEqual(['delta', 'delta', 'delta', 'error']);
    expect(events[3]?.data).toEqual({
      error: { code: 'internal_error', message: 'The reply could not be saved.' },
    });
    expect((await repo.messages(USER.id, conversation.id)).map((m) => m.role)).toEqual(['user']);
  });

  it('compacts active exchanges and refuses when there is nothing to compact', async () => {
    const { repo, llm, call } = setup();
    const conversation = await draft(repo);
    let response = await call(`/api/v1/conversations/${conversation.id}/compact`, {
      method: 'POST',
    });
    expect(response.status).toBe(422);
    expect(await response.json()).toEqual({
      error: { code: 'nothing_to_compact', message: 'Nothing to compact yet.' },
    });
    await repo.appendMessage(USER.id, conversation.id, 'user', 'q');
    response = await call(`/api/v1/conversations/${conversation.id}/compact`, {
      method: 'POST',
    });
    expect(response.status).toBe(422);
    await repo.appendMessage(USER.id, conversation.id, 'assistant', 'a');
    response = await call(`/api/v1/conversations/${conversation.id}/compact`, {
      method: 'POST',
    });
    expect(response.status).toBe(200);
    const body = await jsonOf(response);
    expect(body).toMatchObject({
      role: 'assistant',
      content: 'SUMMARY',
      isSummary: true,
      superseded: false,
      conversationId: conversation.id,
    });
    expect(llm.requests[0]).toMatchObject({
      system: SUMMARISE_SYSTEM,
      messages: [
        { role: 'user', content: 'q' },
        { role: 'assistant', content: 'a' },
        { role: 'user', content: 'Summarise the conversation so far in one compact paragraph.' },
      ],
    });
    const all = await repo.messages(USER.id, conversation.id);
    expect(all.filter((m) => m.superseded)).toHaveLength(2);
    expect(all.filter((m) => m.isSummary)).toHaveLength(1);

    // With only the active summary left, there is nothing more to compact.
    const again = await call(`/api/v1/conversations/${conversation.id}/compact`, {
      method: 'POST',
    });
    expect(again.status).toBe(422);
  });

  it('maps compact failures to API errors', async () => {
    {
      const { call } = setup();
      const missing = await call('/api/v1/conversations/conv-missing/compact', {
        method: 'POST',
      });
      expect(missing.status).toBe(404);
      expect(await missing.json()).toEqual({
        error: { code: 'not_found', message: 'That conversation does not exist.' },
      });
    }
    {
      const { repo, call } = setup();
      const conversation = await draft(repo, { provider: 'anthropic' });
      await repo.appendMessage(USER.id, conversation.id, 'user', 'q');
      await repo.appendMessage(USER.id, conversation.id, 'assistant', 'a');
      const response = await call(`/api/v1/conversations/${conversation.id}/compact`, {
        method: 'POST',
      });
      expect(response.status).toBe(422);
      expect(errorOf(await jsonOf(response)).code).toBe('provider_unconfigured');
    }
    {
      const { repo, call } = setup({
        handler: async () => {
          throw new Error('summary failed');
        },
      });
      const conversation = await draft(repo);
      await repo.appendMessage(USER.id, conversation.id, 'user', 'q');
      await repo.appendMessage(USER.id, conversation.id, 'assistant', 'a');
      const response = await call(`/api/v1/conversations/${conversation.id}/compact`, {
        method: 'POST',
      });
      expect(response.status).toBe(502);
      expect(await response.json()).toEqual({
        error: { code: 'upstream_failed', message: 'The model could not be reached.' },
      });
    }
    {
      const { repo, call } = setup();
      const conversation = await draft(repo);
      await repo.appendMessage(USER.id, conversation.id, 'user', 'q');
      await repo.appendMessage(USER.id, conversation.id, 'assistant', 'a');
      vi.spyOn(repo, 'summarise').mockRejectedValue(new Error('store failed'));
      const response = await call(`/api/v1/conversations/${conversation.id}/compact`, {
        method: 'POST',
      });
      expect(response.status).toBe(500);
      expect(await response.json()).toEqual({
        error: { code: 'internal_error', message: 'Could not compact the conversation.' },
      });
    }
  });

  it('scopes every conversation operation to the signed-in user', async () => {
    const { repo, call } = setup();
    const other = await draft(repo, { userId: OTHER_USER_ID });
    await repo.appendMessage(OTHER_USER_ID, other.id, 'user', 'secret');
    await repo.appendMessage(OTHER_USER_ID, other.id, 'assistant', 'secret answer');

    const get = await call(`/api/v1/conversations/${other.id}`);
    expect(get.status).toBe(404);
    const patch = await call(`/api/v1/conversations/${other.id}`, {
      method: 'PATCH',
      body: { title: 'x' },
    });
    expect(patch.status).toBe(404);
    const remove = await call(`/api/v1/conversations/${other.id}`, {
      method: 'DELETE',
    });
    expect(remove.status).toBe(404);
    const messages = await call(`/api/v1/conversations/${other.id}/messages`);
    expect(messages.status).toBe(404);
    const send = await call(`/api/v1/conversations/${other.id}/messages?stream=false`, {
      method: 'POST',
      body: { content: 'hello' },
    });
    expect(send.status).toBe(404);
    const compact = await call(`/api/v1/conversations/${other.id}/compact`, {
      method: 'POST',
    });
    expect(compact.status).toBe(404);
    const list = await jsonOf(await call('/api/v1/conversations'));
    expect(list['items'].map((item: { id: string }) => item.id)).not.toContain(other.id);
  });

  it('requires authentication on reads', async () => {
    const { call } = setup();
    const response = await call('/api/v1/conversations', { cookie: false });
    expect(response.status).toBe(401);
    expect(await response.json()).toEqual({
      error: { code: 'unauthorized', message: 'You are not signed in.' },
    });
  });
});
