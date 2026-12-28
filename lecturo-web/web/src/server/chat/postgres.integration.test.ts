// @vitest-environment node
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import pg from 'pg';
import type { Pool } from 'pg';
import { MemoryBlobStore } from '../blob';
import { loadConfig } from '../config';
import type { IdentityService } from '../identity/service';
import { migrate } from '../migrate';
import { Secretbox } from '../secretbox';
import { handleApi } from '../api/index';
import type { ServerContext } from '../api/types';
import { routes as providerRoutes } from '../api/provider';
import { routes as conversationRoutes } from '../api/conversations';
import { parseSseText } from '../llm';

const databaseUrl = process.env.TEST_DATABASE_URL;
const suite = databaseUrl ? describe : describe.skip;

const SESSION_TOKEN = 'session-token';
const CSRF_TOKEN = 'csrf-token';

interface TestUser {
  readonly id: string;
  readonly email: string;
  readonly createdAt: string;
}

function identityFor(user: TestUser): IdentityService {
  return {
    async session(token: string) {
      return token === SESSION_TOKEN
        ? {
            userId: user.id,
            csrfToken: CSRF_TOKEN,
            expiresAt: new Date(Date.now() + 3_600_000),
          }
        : null;
    },
    async user(id: string) {
      return id === user.id ? user : null;
    },
  } as unknown as IdentityService;
}

interface RequestOptions {
  readonly method?: string;
  readonly body?: unknown;
  readonly stream?: boolean;
}

function request(path: string, options: RequestOptions = {}): Request {
  const method = options.method ?? 'GET';
  const headers: Record<string, string> = {
    cookie: `lecturo_session=${SESSION_TOKEN}`,
  };
  let body: string | undefined;
  if (options.body !== undefined) {
    headers['content-type'] = 'application/json';
    body = JSON.stringify(options.body);
  }
  if (method !== 'GET' && method !== 'HEAD') {
    headers['x-csrf-token'] = CSRF_TOKEN;
  }
  return new Request(`http://localhost${path}`, {
    method,
    headers,
    ...(body === undefined ? {} : { body }),
  });
}

interface UpstreamRequest {
  readonly method: string;
  readonly path: string;
  readonly headers: Record<string, string | string[] | undefined>;
  readonly body: string;
}

suite('provider and conversations against Postgres', () => {
  let adminPool: Pool;
  let pool: Pool;
  let schema = '';
  let user: TestUser;
  let otherUser: TestUser;
  let context: ServerContext;
  let otherContext: ServerContext;
  let upstreamUrl = '';
  let closeUpstream: (() => Promise<void>) | undefined;
  const upstreamRequests: UpstreamRequest[] = [];
  const blob = new MemoryBlobStore();
  const box = new Secretbox(Buffer.alloc(32, 9));
  const config = loadConfig({
    DATABASE_URL: databaseUrl,
    LECTURO_COOKIE_SECURE: 'false',
    LECTURO_RELAY_URL: 'https://relay.example/',
  });

  async function seedUser(email: string): Promise<TestUser> {
    const result = await pool.query(
      `insert into users (email, password_hash) values ($1, 'x')
       returning id::text, email, created_at`,
      [email],
    );
    const row = result.rows[0] as {
      id: string;
      email: string;
      created_at: Date;
    };
    return { id: row.id, email: row.email, createdAt: row.created_at.toISOString() };
  }

  function requestContext(forUser: TestUser): ServerContext {
    return {
      config,
      pool,
      blob,
      secretbox: box,
      identity: identityFor(forUser),
    };
  }

  async function call(
    ctx: ServerContext,
    path: string,
    options: RequestOptions = {},
  ): Promise<Response> {
    return handleApi(request(path, options), ctx, [...providerRoutes, ...conversationRoutes]);
  }

  beforeAll(async () => {
    schema = `stage2c_chat_${process.pid}_${Date.now()}`;
    adminPool = new pg.Pool({ connectionString: databaseUrl });
    await adminPool.query(`create schema ${schema}`);
    pool = new pg.Pool({
      connectionString: databaseUrl,
      options: `-c search_path=${schema}`,
    });
    await migrate(pool);
    user = await seedUser('chat-integration@example.com');
    otherUser = await seedUser('chat-integration-other@example.com');
    context = requestContext(user);
    otherContext = requestContext(otherUser);

    const server = createServer((req, res) => {
      const chunks: Buffer[] = [];
      req.on('data', (chunk: Buffer) => chunks.push(chunk));
      req.on('end', () => {
        const body = Buffer.concat(chunks).toString('utf8');
        const captured: UpstreamRequest = {
          method: req.method ?? 'GET',
          path: req.url ?? '/',
          headers: req.headers,
          body,
        };
        upstreamRequests.push(captured);

        if (captured.method === 'GET' && captured.path === '/models') {
          res.writeHead(200, { 'Content-Type': 'application/json' });
          res.end(JSON.stringify({ data: [{ id: 'test-model' }, { id: 'm2' }, { id: '' }] }));
          return;
        }
        if (captured.method === 'POST' && captured.path === '/chat/completions') {
          res.writeHead(200, { 'Content-Type': 'text/event-stream' });
          const payload = JSON.parse(body) as {
            messages?: { role?: string; content?: unknown }[];
          };
          const system = payload.messages?.find((message) => message.role === 'system')?.content;
          const isSummary =
            typeof system === 'string' && system.startsWith('You compress conversations.');
          const pieces = isSummary ? ['SUMMARY'] : ['Hel', 'lo, ', 'world'];
          for (const piece of pieces) {
            res.write(`data: ${JSON.stringify({ choices: [{ delta: { content: piece } }] })}\n\n`);
          }
          res.write(
            `data: ${JSON.stringify({
              choices: [],
              usage: { prompt_tokens: 11, completion_tokens: 3 },
            })}\n\n`,
          );
          res.end('data: [DONE]\n\n');
          return;
        }
        res.writeHead(404);
        res.end('not found');
      });
    });
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    const address = server.address() as AddressInfo;
    upstreamUrl = `http://127.0.0.1:${address.port}`;
    closeUpstream = () =>
      new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()));
      });
  });

  afterAll(async () => {
    await closeUpstream?.();
    await pool?.end();
    if (schema !== '') {
      await adminPool?.query(`drop schema if exists ${schema} cascade`);
    }
    await adminPool?.end();
  });

  it('stores provider settings, sealed keys, vision overrides and lists models', async () => {
    let response = await call(context, '/api/v1/provider');
    expect(response.status).toBe(200);
    let body = (await response.json()) as Record<string, any>;
    expect(body).toMatchObject({
      provider: 'deepseek',
      baseUrl: 'https://api.deepseek.com',
      model: null,
      hasKey: false,
      modelSupportsImages: false,
      destination: 'Your key',
    });
    expect(body['providers']).toHaveLength(7);
    expect(body['providers'].every((p: { configured: boolean }) => !p.configured)).toBe(true);

    // Lecturo Cloud resolves through LECTURO_RELAY_URL and needs no key.
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'lecturo' },
    });
    expect(response.status).toBe(200);
    body = await response.json();
    expect(body).toMatchObject({
      provider: 'lecturo',
      baseUrl: 'https://relay.example',
      hasKey: false,
      modelSupportsImages: true,
      destination: 'Lecturo relay',
    });

    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: {
        provider: 'openai',
        baseUrl: upstreamUrl,
        model: 'test-model',
        apiKey: 'sk-test-123',
        visionOverride: true,
      },
    });
    expect(response.status).toBe(200);
    const savedText = await response.text();
    expect(savedText).not.toContain('sk-test-123');
    body = JSON.parse(savedText);
    expect(body).toMatchObject({
      provider: 'openai',
      baseUrl: upstreamUrl,
      model: 'test-model',
      hasKey: true,
      modelSupportsImages: true,
      destination: 'Your key',
    });
    const storedKey = await pool.query(
      `select api_key_enc from provider_credentials
       where user_id = $1 and provider = 'openai'`,
      [user.id],
    );
    const sealed = storedKey.rows[0]?.api_key_enc as Buffer;
    expect(Buffer.isBuffer(sealed)).toBe(true);
    expect(sealed.toString('utf8')).not.toContain('sk-test-123');
    expect(box.open(sealed).toString('utf8')).toBe('sk-test-123');
    const overrideRow = await pool.query(
      `select supports_images from model_vision_overrides
       where user_id = $1 and model = 'openai/test-model'`,
      [user.id],
    );
    expect(overrideRow.rows[0]?.supports_images).toBe(true);
    const selected = await pool.query('select provider from provider_settings where user_id = $1', [
      user.id,
    ]);
    expect(selected.rows[0]?.provider).toBe('openai');

    // Partial update: omitted fields stay, the old override does not leak to
    // another model, and switching back sees the per-model override again.
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', model: 'other-model' },
    });
    body = await response.json();
    expect(body).toMatchObject({
      baseUrl: upstreamUrl,
      model: 'other-model',
      hasKey: true,
      modelSupportsImages: false,
    });
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', model: 'test-model' },
    });
    expect((await response.json()).modelSupportsImages).toBe(true);

    // visionOverride: null restores the family default and deletes the row.
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', visionOverride: null },
    });
    expect(response.status).toBe(200);
    expect((await response.json()).modelSupportsImages).toBe(false);
    const deleted = await pool.query(
      `select 1 from model_vision_overrides
       where user_id = $1 and model = 'openai/test-model'`,
      [user.id],
    );
    expect(deleted.rows).toEqual([]);

    // Model listing uses the stored key server-side.
    const beforeModels = upstreamRequests.length;
    response = await call(context, '/api/v1/provider/models');
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({ items: ['test-model', 'm2'] });
    const modelsRequest = upstreamRequests[beforeModels];
    expect(modelsRequest?.method).toBe('GET');
    expect(modelsRequest?.path).toBe('/models');
    expect(modelsRequest?.headers['authorization']).toBe('Bearer sk-test-123');

    // Clearing the key makes the model listing refuse with provider_unconfigured.
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', apiKey: '' },
    });
    expect((await response.json()).hasKey).toBe(false);
    response = await call(context, '/api/v1/provider/models');
    expect(response.status).toBe(422);
    expect(await response.json()).toEqual({
      error: { code: 'provider_unconfigured', message: 'No API key configured for OpenAI.' },
    });

    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'copilot' },
    });
    expect(response.status).toBe(422);
    expect((await response.json()).error.message).toBe('That provider is not supported yet.');
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'nope' },
    });
    expect(response.status).toBe(422);
    expect((await response.json()).error.message).toBe('Unknown provider.');

    // Leave the provider configured for the conversation tests.
    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: {
        provider: 'openai',
        baseUrl: upstreamUrl,
        model: 'test-model',
        apiKey: 'sk-test',
      },
    });
    expect(response.status).toBe(200);
  });

  it('creates conversations, sends messages both ways, compacts and scopes by user', async () => {
    const document = await pool.query(
      `insert into documents (user_id, title, format, locator, blob_key)
       values ($1, 'Meditations', 'epub', '12', 'documents/test.epub')
       returning id::text`,
      [user.id],
    );
    const documentId = document.rows[0]?.id as string;

    let response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: {
        documentId,
        excerpt: '  Throw away thy books.  ',
        locator: null,
        provider: 'openai',
      },
    });
    expect(response.status).toBe(201);
    let conversation = (await response.json()) as Record<string, any>;
    expect(conversation).toMatchObject({
      title: 'New conversation',
      excerpt: 'Throw away thy books.',
      provider: 'openai',
      isDraft: true,
      sentAt: null,
      documentId,
      documentTitle: 'Meditations',
      locator: '12',
    });
    const conversationId = conversation['id'] as string;
    const stored = await pool.query('select user_id, prompt_id from conversations where id = $1', [
      conversationId,
    ]);
    expect(stored.rows[0]?.user_id).toBe(user.id);
    expect(stored.rows[0]?.prompt_id).toBeNull();

    response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'A passage.', locator: '99', provider: 'openai' },
    });
    expect(response.status).toBe(201);
    expect((await response.json()) as Record<string, any>).toMatchObject({
      locator: '99',
      documentTitle: null,
    });

    // Non-streaming reply.
    const beforeMessage = upstreamRequests.length;
    response = await call(
      context,
      `/api/v1/conversations/${conversationId}/messages?stream=false`,
      { method: 'POST', body: { content: 'Why throw away the books?' } },
    );
    expect(response.status).toBe(200);
    const assistant = (await response.json()) as Record<string, any>;
    expect(assistant).toMatchObject({
      conversationId,
      role: 'assistant',
      content: 'Hello, world',
      isSummary: false,
      superseded: false,
    });
    const chatRequest = upstreamRequests[beforeMessage];
    expect(chatRequest?.path).toBe('/chat/completions');
    expect(chatRequest?.headers['authorization']).toBe('Bearer sk-test');
    const chatBody = JSON.parse(chatRequest?.body ?? '{}') as {
      model: string;
      stream: boolean;
      max_tokens: number;
      messages: { role: string; content: string }[];
    };
    expect(chatBody.model).toBe('test-model');
    expect(chatBody.stream).toBe(true);
    expect(chatBody.max_tokens).toBe(1024);
    expect(chatBody.messages[0]).toMatchObject({ role: 'system' });
    expect(chatBody.messages[0]?.content).toContain('Passage:\nThrow away thy books.');
    expect(chatBody.messages[1]).toEqual({
      role: 'user',
      content: 'Why throw away the books?',
    });

    response = await call(context, `/api/v1/conversations/${conversationId}`);
    let detail = (await response.json()) as Record<string, any>;
    expect(detail).toMatchObject({
      title: 'Why throw away the books?',
      isDraft: false,
    });
    expect(detail['sentAt']).toEqual(expect.any(String));
    expect(detail['messages']).toHaveLength(2);
    expect(detail['messages'].map((message: { role: string }) => message.role)).toEqual([
      'user',
      'assistant',
    ]);

    response = await call(
      context,
      `/api/v1/conversations/${conversationId}/messages?stream=false`,
      { method: 'POST', body: { content: 'How do I practise it?' } },
    );
    expect(response.status).toBe(200);
    expect(
      (
        (await (await call(context, `/api/v1/conversations/${conversationId}`)).json()) as Record<
          string,
          any
        >
      )['messages'],
    ).toHaveLength(4);

    // Compact the four active messages into one summary.
    response = await call(context, `/api/v1/conversations/${conversationId}/compact`, {
      method: 'POST',
    });
    expect(response.status).toBe(200);
    expect(await response.json()).toMatchObject({
      role: 'assistant',
      content: 'SUMMARY',
      isSummary: true,
      superseded: false,
    });
    detail = (await (
      await call(context, `/api/v1/conversations/${conversationId}`)
    ).json()) as Record<string, any>;
    expect(
      detail['messages'].filter((message: { superseded: boolean }) => message.superseded),
    ).toHaveLength(4);
    expect(
      detail['messages'].filter((message: { isSummary: boolean }) => message.isSummary),
    ).toHaveLength(1);

    // Streaming path.
    response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'A streaming passage.', provider: 'openai' },
    });
    const streamingId = ((await response.json()) as Record<string, any>)['id'] as string;
    response = await call(context, `/api/v1/conversations/${streamingId}/messages`, {
      method: 'POST',
      body: { content: 'Tell me' },
    });
    expect(response.status).toBe(200);
    expect(response.headers.get('content-type')).toBe('text/event-stream');
    const events = parseSseText(await response.text()).map((event) => ({
      event: event.event,
      data: JSON.parse(event.data) as Record<string, any>,
    }));
    expect(events.map((event) => event.event)).toEqual(['delta', 'delta', 'delta', 'done']);
    expect(events[3]?.data['message']).toMatchObject({
      role: 'assistant',
      content: 'Hello, world',
      conversationId: streamingId,
    });
    const streamingDetail = (await (
      await call(context, `/api/v1/conversations/${streamingId}`)
    ).json()) as Record<string, any>;
    expect(streamingDetail).toMatchObject({ title: 'Tell me', isDraft: false });
    expect(streamingDetail['messages']).toHaveLength(2);

    // Another account cannot read, write, compact or delete the conversation.
    for (const options of [
      {},
      { method: 'DELETE' },
      { method: 'PATCH', body: { title: 'stolen' } },
    ]) {
      const hidden = await call(otherContext, `/api/v1/conversations/${streamingId}`, options);
      expect(hidden.status).toBe(404);
    }
    const hiddenMessage = await call(
      otherContext,
      `/api/v1/conversations/${streamingId}/messages?stream=false`,
      { method: 'POST', body: { content: 'hello' } },
    );
    expect(hiddenMessage.status).toBe(404);
    const hiddenCompact = await call(otherContext, `/api/v1/conversations/${streamingId}/compact`, {
      method: 'POST',
    });
    expect(hiddenCompact.status).toBe(404);
    const otherList = (await (await call(otherContext, '/api/v1/conversations')).json()) as Record<
      string,
      any
    >;
    expect(otherList['items']).toEqual([]);

    const emptyMessage = await call(
      context,
      `/api/v1/conversations/${streamingId}/messages?stream=false`,
      { method: 'POST', body: { content: '   ' } },
    );
    expect(emptyMessage.status).toBe(422);
    expect(await emptyMessage.json()).toEqual({
      error: { code: 'invalid_payload', message: 'The message is empty.' },
    });
  });

  it('attaches stored crops for a vision model and refuses a false override', async () => {
    const bytes = Buffer.from('PNGDATA');
    await blob.put('images/integration/crop.png', bytes, 'image/png');
    const inserted = await pool.query(
      `insert into images (user_id, content_type, byte_size, blob_key)
       values ($1, 'image/png', $2, 'images/integration/crop.png')
       returning id::text`,
      [user.id, bytes.length],
    );
    const imageId = inserted.rows[0]?.id as string;

    let response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', model: 'gpt-4o', visionOverride: null },
    });
    expect(response.status).toBe(200);
    expect((await response.json()).modelSupportsImages).toBe(true);

    response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'A passage.', provider: 'openai', imageId },
    });
    expect(response.status).toBe(201);
    const conversation = (await response.json()) as Record<string, any>;
    expect(conversation['contextImageId']).toBe(imageId);
    const conversationId = conversation['id'] as string;

    const before = upstreamRequests.length;
    response = await call(
      context,
      `/api/v1/conversations/${conversationId}/messages?stream=false`,
      { method: 'POST', body: { content: 'What is this?' } },
    );
    expect(response.status).toBe(200);
    const chatBody = JSON.parse(upstreamRequests[before]?.body ?? '{}') as {
      messages: { role: string; content: unknown }[];
    };
    const latest = chatBody.messages.at(-1);
    expect(latest?.role).toBe('user');
    expect(Array.isArray(latest?.content)).toBe(true);
    const parts = latest?.content as { type: string; image_url?: { url: string } }[];
    expect(parts[0]).toEqual({ type: 'text', text: 'What is this?' });
    expect(parts[1]?.type).toBe('image_url');
    expect(parts[1]?.image_url?.url).toBe(`data:image/png;base64,${bytes.toString('base64')}`);
    // The conversation now carries the group image; subsequent turns still
    // include it (latest user turn attachment).
    const chatMessages = chatBody.messages;
    expect(chatMessages.length).toBe(2);

    response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', model: 'gpt-4o', visionOverride: false },
    });
    expect((await response.json()).modelSupportsImages).toBe(false);
    response = await call(
      context,
      `/api/v1/conversations/${conversationId}/messages?stream=false`,
      { method: 'POST', body: { content: 'And now?' } },
    );
    expect(response.status).toBe(422);
    expect((await response.json()).error.code).toBe('vision_unsupported');

    // Clean the override so later tests start from the family defaults.
    await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', visionOverride: null },
    });
  });

  it('auto-compacts before a turn that would cross the model budget', async () => {
    let response = await call(context, '/api/v1/provider', {
      method: 'PUT',
      body: { provider: 'openai', model: 'moonshot-v1-8k' },
    });
    expect(response.status).toBe(200);
    response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'A passage.', provider: 'openai' },
    });
    const conversationId = ((await response.json()) as Record<string, any>)['id'] as string;

    const before = upstreamRequests.length;
    const big = 'word '.repeat(8000);
    response = await call(
      context,
      `/api/v1/conversations/${conversationId}/messages?stream=false`,
      { method: 'POST', body: { content: big } },
    );
    expect(response.status).toBe(200);
    expect(upstreamRequests.length - before).toBe(2);
    const summaryRequest = JSON.parse(upstreamRequests[before]?.body ?? '{}') as {
      messages: { role: string; content: string }[];
    };
    expect(summaryRequest.messages[0]?.content).toContain('You compress conversations.');
    expect(summaryRequest.messages.at(-1)?.content).toBe(
      'Summarise the conversation so far in one compact paragraph.',
    );
    const detail = (await (
      await call(context, `/api/v1/conversations/${conversationId}`)
    ).json()) as Record<string, any>;
    expect(
      detail['messages'].filter((message: { isSummary: boolean }) => message.isSummary),
    ).toHaveLength(1);
    expect(detail['messages'].at(-1)?.role).toBe('assistant');
    expect(detail['messages'].at(-1)?.content).toBe('Hello, world');
  });

  it('lists with status and document filters, patches and deletes conversations', async () => {
    const document = await pool.query(
      `insert into documents (user_id, title, format, locator, blob_key)
       values ($1, 'Filter Book', 'pdf', '1', 'documents/filter.pdf')
       returning id::text`,
      [user.id],
    );
    const documentId = document.rows[0]?.id as string;

    let response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'A draft.', provider: 'openai', documentId },
    });
    expect(response.status).toBe(201);
    const draft = (await response.json()) as Record<string, any>;
    response = await call(context, '/api/v1/conversations', {
      method: 'POST',
      body: { excerpt: 'To be sent.', provider: 'openai', documentId },
    });
    expect(response.status).toBe(201);
    const sent = (await response.json()) as Record<string, any>;

    response = await call(context, `/api/v1/conversations/${sent['id']}/messages?stream=false`, {
      method: 'POST',
      body: { content: 'Make this sent' },
    });
    expect(response.status).toBe(200);

    const assertIds = async (query: string, expected: string[]): Promise<void> => {
      const listed = (await (
        await call(context, `/api/v1/conversations${query}`)
      ).json()) as Record<string, any>;
      const ids = listed['items'].map((item: { id: string }) => item.id);
      for (const id of expected) expect(ids).toContain(id);
      if (query === '?status=draft') expect(ids).not.toContain(sent['id']);
      if (query === '?status=sent') expect(ids).not.toContain(draft['id']);
      if (query === '?documentId=00000000-0000-7000-8000-000000000000') {
        expect(ids).toEqual([]);
      }
      if (query === '?status=bogus') expect(ids).toEqual([]);
    };
    await assertIds('', [draft['id'], sent['id']]);
    await assertIds('?status=draft', [draft['id']]);
    await assertIds('?status=sent', [sent['id']]);
    await assertIds(`?documentId=${documentId}`, [draft['id'], sent['id']]);
    await assertIds('?documentId=00000000-0000-7000-8000-000000000000', []);
    await assertIds('?status=bogus', []);

    response = await call(context, `/api/v1/conversations/${draft['id']}`, {
      method: 'PATCH',
      body: { title: '  Renamed   Chat  ', provider: 'anthropic', model: 'claude-x' },
    });
    expect(response.status).toBe(200);
    expect(await response.json()).toMatchObject({
      title: 'Renamed Chat',
      provider: 'anthropic',
      isDraft: true,
    });
    const patched = await pool.query(
      'select provider, model, title from conversations where id = $1',
      [draft['id']],
    );
    expect(patched.rows[0]).toMatchObject({
      provider: 'anthropic',
      model: 'claude-x',
      title: 'Renamed Chat',
    });
    response = await call(context, `/api/v1/conversations/${draft['id']}`, {
      method: 'PATCH',
      body: { title: '   ' },
    });
    expect(((await response.json()) as Record<string, any>)['title']).toBe('Renamed Chat');

    // The patched conversation was updated last, so it sorts first.
    const listed = (await (await call(context, '/api/v1/conversations')).json()) as Record<
      string,
      any
    >;
    expect(listed['items'][0]?.id).toBe(draft['id']);

    response = await call(context, `/api/v1/conversations/${sent['id']}`, {
      method: 'DELETE',
    });
    expect(response.status).toBe(204);
    const gone = await call(context, `/api/v1/conversations/${sent['id']}`);
    expect(gone.status).toBe(404);
    const rows = await pool.query(
      'select (select count(*)::int from messages where conversation_id = $1) as messages',
      [sent['id']],
    );
    expect(rows.rows[0]?.messages).toBe(0);
  });
});
