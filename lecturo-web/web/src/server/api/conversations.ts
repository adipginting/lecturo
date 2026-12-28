import {
  ChatEngine,
  ChatNotFoundError,
  ChatPersistenceError,
  ChatService,
  EmptyExcerptError,
  NothingToCompactError,
  PostgresChatRepository,
  PostgresDocumentTraceSource,
  PostgresImageSource,
  PostgresPromptSource,
  ProviderSettingsLoadError,
  VisionUnsupportedError,
  type Conversation,
  type Message,
} from '../chat';
import { combineSignals, encodeSseEvent, LlmUnsupportedProviderError } from '../llm';
import {
  lookupProvider,
  PostgresProviderRepository,
  ProviderError,
  ProviderService,
} from '../provider';
import { decodeJson, errorCodes, HttpError, jsonResponse, requirePool } from './http';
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

/** A nullable string field: absent or null means null. */
function optionalStringField(record: Record<string, unknown>, name: string): string | undefined {
  if (!(name in record)) return undefined;
  const value = record[name];
  if (value === null) return undefined;
  if (typeof value !== 'string') throw invalidPayload();
  return value;
}

function asOptional(name: string, value: string | undefined): { readonly [key: string]: string } {
  return value === undefined ? {} : { [name]: value };
}

interface CreateConversationBody {
  readonly documentId?: string;
  readonly excerpt: string;
  readonly locator?: string;
  readonly promptId?: string;
  readonly imageId?: string;
  readonly provider: string;
  readonly model?: string;
}

function parseCreateConversation(value: unknown): CreateConversationBody {
  const record = asRecord(value);
  const documentId = optionalStringField(record, 'documentId');
  const excerpt = stringField(record, 'excerpt');
  const locator = optionalStringField(record, 'locator');
  const promptId = optionalStringField(record, 'promptId');
  const imageId = optionalStringField(record, 'imageId');
  const provider = stringField(record, 'provider');
  const model = optionalStringField(record, 'model');
  return {
    ...asOptional('documentId', documentId),
    excerpt,
    ...asOptional('locator', locator),
    ...asOptional('promptId', promptId),
    ...asOptional('imageId', imageId),
    provider,
    ...asOptional('model', model),
  };
}

interface UpdateConversationBody {
  readonly title?: string;
  readonly provider?: string;
  readonly model?: string;
}

function parseUpdateConversation(value: unknown): UpdateConversationBody {
  const record = asRecord(value);
  const title = optionalStringField(record, 'title');
  const provider = optionalStringField(record, 'provider');
  const model = optionalStringField(record, 'model');
  return {
    ...asOptional('title', title),
    ...asOptional('provider', provider),
    ...asOptional('model', model),
  };
}

interface CreateMessageBody {
  readonly content: string;
  readonly imageId?: string;
}

function parseCreateMessage(value: unknown): CreateMessageBody {
  const record = asRecord(value);
  const content = stringField(record, 'content');
  const imageId = optionalStringField(record, 'imageId');
  return { content, ...asOptional('imageId', imageId) };
}

function messageResponse(message: Message): Record<string, unknown> {
  return {
    id: message.id,
    conversationId: message.conversationId,
    role: message.role,
    content: message.content,
    isSummary: message.isSummary,
    superseded: message.superseded,
    createdAt: message.createdAt.toISOString(),
  };
}

function conversationResponse(conversation: Conversation): Record<string, unknown> {
  return {
    id: conversation.id,
    documentId: conversation.documentId,
    documentTitle: conversation.documentTitle,
    title: conversation.title,
    excerpt: conversation.excerpt.text ?? '',
    locator: conversation.documentLocator,
    promptId: conversation.promptId,
    contextImageId: conversation.excerpt.imageId,
    provider: conversation.provider,
    isDraft: conversation.sentAt === null,
    sentAt: conversation.sentAt === null ? null : conversation.sentAt.toISOString(),
    createdAt: conversation.createdAt.toISOString(),
    updatedAt: conversation.updatedAt.toISOString(),
  };
}

function logError(scope: string, error: unknown): void {
  console.error(`${scope}:`, error);
}

function callHttpError(error: unknown): HttpError {
  if (error instanceof ProviderError) {
    switch (error.code) {
      case 'no_key':
        return new HttpError(
          422,
          errorCodes.providerUnconfigured,
          'No API key is configured for this provider.',
        );
      case 'encryption_unavailable':
        return new HttpError(
          503,
          errorCodes.encryptionUnavailable,
          'The server has no encryption key configured.',
        );
      default:
        break;
    }
  }
  if (error instanceof LlmUnsupportedProviderError) {
    return new HttpError(422, errorCodes.invalidPayload, 'That provider is not supported.');
  }
  if (error instanceof VisionUnsupportedError) {
    return new HttpError(
      422,
      errorCodes.visionUnsupported,
      'This model cannot read images. Choose a vision-capable provider in Settings.',
    );
  }
  logError('provider call', error);
  return new HttpError(502, errorCodes.upstreamFailed, 'The model could not be reached.');
}

function defaultEngine(rc: RequestContext): ChatEngine {
  const pool = requirePool(rc.ctx);
  const repo = new PostgresChatRepository(pool);
  const provider = new ProviderService(
    new PostgresProviderRepository(pool, rc.ctx.secretbox, rc.ctx.config.relayUrl),
  );
  return new ChatEngine({
    chat: new ChatService(repo),
    provider,
    documents: new PostgresDocumentTraceSource(pool),
    prompts: new PostgresPromptSource(pool),
    images: new PostgresImageSource(pool, rc.ctx.blob),
  });
}

function streamCompletionResponse(
  engine: ChatEngine,
  rc: RequestContext,
  turn: Awaited<ReturnType<ChatEngine['beginMessage']>>,
): Response {
  const encoder = new TextEncoder();
  const cancel = new AbortController();
  const signal = combineSignals(rc.request.signal, cancel.signal);
  let closed = false;

  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      const write = (event: string, payload: unknown): void => {
        if (closed) return;
        try {
          controller.enqueue(encoder.encode(encodeSseEvent(event, payload)));
        } catch {
          closed = true;
        }
      };

      void (async () => {
        try {
          const message = await engine.completeTurn(turn, {
            signal,
            onDelta: (text) => {
              write('delta', { text });
            },
          });
          write('done', { message: messageResponse(message) });
        } catch (error) {
          if (error instanceof ChatPersistenceError && error.operation === 'save_reply') {
            write('error', {
              error: {
                code: errorCodes.internalError,
                message: 'The reply could not be saved.',
              },
            });
          } else {
            write('error', {
              error: {
                code: errorCodes.upstreamFailed,
                message: error instanceof Error ? error.message : String(error),
              },
            });
          }
        } finally {
          closed = true;
          try {
            controller.close();
          } catch {
            /* the client may have cancelled the stream */
          }
        }
      })();
    },
    cancel() {
      closed = true;
      cancel.abort();
    },
  });

  return new Response(stream, {
    status: 200,
    headers: {
      'Content-Type': 'text/event-stream',
      'Cache-Control': 'no-cache',
      Connection: 'keep-alive',
      'X-Accel-Buffering': 'no',
    },
  });
}

export interface ConversationRouteDeps {
  /** Tests may inject an engine; production builds it from the request context. */
  readonly engine?: (rc: RequestContext) => ChatEngine;
}

/**
 * Conversation routes. Tenant isolation comes from every
 * repository query filtering on `rc.user!.id`.
 */
export function createConversationRoutes(deps: ConversationRouteDeps = {}): ApiRoute[] {
  const engineFor = deps.engine ?? defaultEngine;

  async function listConversations(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    const rawDocumentId = rc.url.searchParams.get('documentId') ?? '';
    const documentId = rawDocumentId !== '' ? rawDocumentId : null;
    const status = rc.url.searchParams.get('status') ?? '';

    let items: Conversation[];
    try {
      items = await engine.chat.list(userId, status, documentId);
    } catch (error) {
      logError('listConversations', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not load conversations.');
    }
    return jsonResponse({ items: items.map(conversationResponse) }, 200);
  }

  async function createConversation(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    const body = parseCreateConversation(await decodeJson<unknown>(rc.request));

    let draft: Conversation;
    try {
      draft = await engine.startDraft({
        userId,
        provider: body.provider,
        excerpt: body.excerpt,
        imageId: body.imageId ?? null,
        documentId: body.documentId ?? null,
        locator: body.locator ?? null,
        promptId: body.promptId ?? null,
        model: body.model ?? null,
      });
    } catch (error) {
      if (error instanceof EmptyExcerptError) {
        throw new HttpError(422, errorCodes.invalidPayload, 'An excerpt or a crop is needed.');
      }
      if (error instanceof ProviderError && error.code === 'unknown_provider') {
        throw new HttpError(422, errorCodes.invalidPayload, 'Unknown provider.');
      }
      if (error instanceof ProviderSettingsLoadError) {
        logError('createConversation: settings', error);
        throw new HttpError(500, errorCodes.internalError, 'Could not load provider settings.');
      }
      if (error instanceof ChatPersistenceError) {
        logError('createConversation', error);
        throw new HttpError(500, errorCodes.internalError, 'Could not start the draft.');
      }
      logError('createConversation', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not start the draft.');
    }
    return jsonResponse(conversationResponse(draft), 201);
  }

  async function getConversation(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    try {
      const { conversation, messages } = await engine.chat.get(userId, rc.params['id'] as string);
      return jsonResponse(
        {
          ...conversationResponse(conversation),
          messages: messages.map(messageResponse),
        },
        200,
      );
    } catch (error) {
      if (error instanceof ChatNotFoundError) {
        throw new HttpError(404, errorCodes.notFound, 'That conversation does not exist.');
      }
      logError('getConversation', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not load the conversation.');
    }
  }

  async function updateConversation(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    const body = parseUpdateConversation(await decodeJson<unknown>(rc.request));
    if (body.provider !== undefined && !lookupProvider(body.provider)) {
      throw new HttpError(422, errorCodes.invalidPayload, 'Unknown provider.');
    }

    const id = rc.params['id'] as string;
    let conversation: Conversation;
    try {
      ({ conversation } = await engine.chat.get(userId, id));
    } catch (error) {
      if (error instanceof ChatNotFoundError) {
        throw new HttpError(404, errorCodes.notFound, 'That conversation does not exist.');
      }
      logError('updateConversation', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not update the conversation.');
    }

    if (body.title !== undefined) {
      try {
        conversation = await engine.chat.rename(userId, id, body.title);
      } catch (error) {
        logError('updateConversation: rename', error);
        throw new HttpError(500, errorCodes.internalError, 'Could not rename the conversation.');
      }
    }
    if (body.provider !== undefined || body.model !== undefined) {
      try {
        conversation = await engine.chat.switchProvider(
          userId,
          id,
          body.provider ?? null,
          body.model ?? null,
        );
      } catch (error) {
        logError('updateConversation: provider', error);
        throw new HttpError(500, errorCodes.internalError, 'Could not switch provider.');
      }
    }
    return jsonResponse(conversationResponse(conversation), 200);
  }

  async function deleteConversation(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    try {
      await engine.chat.delete(userId, rc.params['id'] as string);
    } catch (error) {
      if (error instanceof ChatNotFoundError) {
        throw new HttpError(404, errorCodes.notFound, 'That conversation does not exist.');
      }
      logError('deleteConversation', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not delete the conversation.');
    }
    return new Response(null, { status: 204 });
  }

  async function listMessages(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    const id = rc.params['id'] as string;

    // Confirm the conversation belongs to the user before listing.
    try {
      await engine.chat.get(userId, id);
    } catch (error) {
      if (error instanceof ChatNotFoundError) {
        throw new HttpError(404, errorCodes.notFound, 'That conversation does not exist.');
      }
      logError('listMessages', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not load messages.');
    }

    let messages: Message[];
    try {
      messages = await engine.chat.messages(userId, id);
    } catch (error) {
      logError('listMessages', error);
      throw new HttpError(500, errorCodes.internalError, 'Could not load messages.');
    }
    return jsonResponse({ items: messages.map(messageResponse) }, 200);
  }

  async function createMessage(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    const conversationId = rc.params['id'] as string;
    const body = parseCreateMessage(await decodeJson<unknown>(rc.request));
    if (body.content.trim() === '' && body.imageId === undefined) {
      throw new HttpError(422, errorCodes.invalidPayload, 'The message is empty.');
    }

    let turn: Awaited<ReturnType<ChatEngine['beginMessage']>>;
    try {
      turn = await engine.beginMessage(
        userId,
        conversationId,
        body.content,
        body.imageId ?? null,
        rc.request.signal,
      );
    } catch (error) {
      if (error instanceof ChatNotFoundError) {
        throw new HttpError(404, errorCodes.notFound, 'That conversation does not exist.');
      }
      if (error instanceof ChatPersistenceError) {
        if (error.operation === 'load_conversation') {
          logError('createMessage: get', error);
          throw new HttpError(500, errorCodes.internalError, 'Could not load the conversation.');
        }
        if (error.operation === 'save_message') {
          logError('createMessage: append', error);
          throw new HttpError(500, errorCodes.internalError, 'Could not save the message.');
        }
      }
      throw callHttpError(error);
    }

    const stream = rc.url.searchParams.get('stream') !== 'false';
    if (!stream) {
      let assistant: Message;
      try {
        assistant = await engine.completeTurn(turn, { signal: rc.request.signal });
      } catch (error) {
        if (error instanceof ChatPersistenceError && error.operation === 'save_reply') {
          logError('createMessage: append assistant', error);
          throw new HttpError(500, errorCodes.internalError, 'Could not save the reply.');
        }
        throw callHttpError(error);
      }
      return jsonResponse(messageResponse(assistant), 200);
    }

    return streamCompletionResponse(engine, rc, turn);
  }

  async function compactConversation(rc: RequestContext): Promise<Response> {
    const engine = engineFor(rc);
    const userId = rc.user!.id;
    const conversationId = rc.params['id'] as string;

    let message: Message;
    try {
      message = await engine.compact(userId, conversationId, rc.request.signal);
    } catch (error) {
      if (error instanceof ChatNotFoundError) {
        throw new HttpError(404, errorCodes.notFound, 'That conversation does not exist.');
      }
      if (error instanceof ChatPersistenceError) {
        if (error.operation === 'load_conversation') {
          logError('compact: get', error);
          throw new HttpError(500, errorCodes.internalError, 'Could not load the conversation.');
        }
        if (error.operation === 'load_messages') {
          logError('compact: active', error);
          throw new HttpError(500, errorCodes.internalError, 'Could not load messages.');
        }
        if (error.operation === 'compact') {
          logError('compact: summarise', error);
          throw new HttpError(500, errorCodes.internalError, 'Could not compact the conversation.');
        }
      }
      if (error instanceof NothingToCompactError) {
        throw new HttpError(422, errorCodes.nothingToCompact, 'Nothing to compact yet.');
      }
      throw callHttpError(error);
    }
    return jsonResponse(messageResponse(message), 200);
  }

  return [
    {
      method: 'GET',
      pattern: '/api/v1/conversations',
      auth: 'user',
      handler: listConversations,
    },
    {
      method: 'POST',
      pattern: '/api/v1/conversations',
      auth: 'csrf',
      handler: createConversation,
    },
    {
      method: 'GET',
      pattern: '/api/v1/conversations/:id',
      auth: 'user',
      handler: getConversation,
    },
    {
      method: 'PATCH',
      pattern: '/api/v1/conversations/:id',
      auth: 'csrf',
      handler: updateConversation,
    },
    {
      method: 'DELETE',
      pattern: '/api/v1/conversations/:id',
      auth: 'csrf',
      handler: deleteConversation,
    },
    {
      method: 'GET',
      pattern: '/api/v1/conversations/:id/messages',
      auth: 'user',
      handler: listMessages,
    },
    {
      method: 'POST',
      pattern: '/api/v1/conversations/:id/messages',
      auth: 'csrf',
      handler: createMessage,
    },
    {
      method: 'POST',
      pattern: '/api/v1/conversations/:id/compact',
      auth: 'csrf',
      handler: compactConversation,
    },
  ];
}

export const routes: ApiRoute[] = createConversationRoutes();
