import { contextBudget } from '../../domain/context-budget';
import { findProvider } from '../../domain/providers';
import { clientFor as defaultClientFor } from '../llm';
import { timeoutSignal } from '../llm/abort';
import type { LlmClient, LlmMessage, LlmRequest, OnDelta } from '../llm/types';
import { resolveVision, visionOverrideKey } from '../provider/catalog';
import { ProviderError } from '../provider/errors';
import type { ProviderRepository } from '../provider/store';
import {
  ChatNotFoundError,
  ChatPersistenceError,
  EmptyExcerptError,
  NothingToCompactError,
  ProviderSettingsLoadError,
  VisionUnsupportedError,
} from './errors';
import type { DocumentTraceSource, ImageSource, PromptSource } from './resources';
import { buildExcerpt, estimateTokens, excerptIsEmpty, isDraft } from './rules';
import type { ChatService } from './service';
import type { Conversation, Message } from './types';

export const CHAT_TIMEOUT_MS = 120_000;
export const DEFAULT_MAX_TOKENS = 1024;

export const SUMMARISE_SYSTEM =
  'You compress conversations. Preserve decisions, facts and open questions; drop pleasantries.';
export const SUMMARISE_INSTRUCTION = 'Summarise the conversation so far in one compact paragraph.';
export const HELP_SYSTEM_PROMPT =
  'You are helping a reader understand what they were reading. Answer their questions about it; quote the passage when it helps.';
export const MATH_SYSTEM_PROMPT =
  'Write mathematics as TeX: \\( … \\) inline and \\[ … \\] for display.';
export const IMAGE_EXCERPT_PROMPT =
  'The reader attached a screenshot of the page rather than a text selection.';

export interface ChatEngineDeps {
  readonly chat: ChatService;
  readonly provider: Pick<ProviderRepository, 'get' | 'credentials' | 'visionOverride'>;
  readonly documents?: DocumentTraceSource;
  readonly prompts?: PromptSource;
  readonly images?: ImageSource;
  readonly llmClientFor?: (providerId: string) => LlmClient;
  readonly logger?: { error(...args: unknown[]): void };
}

/** Everything needed to reach the provider for one conversation. */
export interface PreparedCall {
  readonly client: LlmClient;
  request: LlmRequest;
  readonly system: string;
  messages: LlmMessage[];
}

export interface MessageTurn {
  readonly userId: string;
  readonly conversationId: string;
  readonly conversation: Conversation;
  readonly call: PreparedCall;
  readonly firstMessage: string;
}

export interface CompleteTurnOptions {
  readonly onDelta?: OnDelta;
  readonly signal?: AbortSignal;
}

export interface StartDraftInput {
  readonly userId: string;
  readonly provider: string;
  readonly excerpt: string;
  readonly imageId?: string | null;
  readonly documentId?: string | null;
  readonly locator?: string | null;
  readonly promptId?: string | null;
  /** Accepted for parity with the API body; the service ignores it. */
  readonly model?: string | null;
}

/**
 * Conversation use cases that reach a provider: preparing a call, automatic
 * compaction, completion (JSON or streaming) and explicit compaction.
 */
export class ChatEngine {
  readonly chat: ChatService;
  private readonly provider: ChatEngineDeps['provider'];
  private readonly documents: DocumentTraceSource | undefined;
  private readonly prompts: PromptSource | undefined;
  private readonly images: ImageSource | undefined;
  private readonly llmClientFor: (providerId: string) => LlmClient;
  private readonly logger: { error(...args: unknown[]): void };

  constructor(deps: ChatEngineDeps) {
    this.chat = deps.chat;
    this.provider = deps.provider;
    this.documents = deps.documents;
    this.prompts = deps.prompts;
    this.images = deps.images;
    this.llmClientFor = deps.llmClientFor ?? defaultClientFor;
    this.logger = deps.logger ?? console;
  }

  /** Starts a draft from an excerpt and/or crop. */
  async startDraft(input: StartDraftInput): Promise<Conversation> {
    const excerpt = buildExcerpt(input.excerpt, input.imageId);
    if (excerptIsEmpty(excerpt)) throw new EmptyExcerptError();

    let providerId = input.provider;
    if (providerId === '') {
      try {
        providerId = (await this.provider.get(input.userId)).provider;
      } catch (error) {
        throw new ProviderSettingsLoadError(error);
      }
    }
    if (!findProvider(providerId)) throw new ProviderError('unknown_provider');

    // The excerpt keeps its trace, copied so it survives the document.
    let documentTitle: string | null = null;
    let documentLocator: string | null = null;
    if (input.documentId != null && this.documents) {
      try {
        const trace = await this.documents.getTrace(input.userId, input.documentId);
        if (trace) {
          documentTitle = trace.title;
          documentLocator = trace.locator;
        }
      } catch {
        /* a missing/unreadable document leaves the trace empty */
      }
    }
    if (input.locator != null) documentLocator = input.locator;

    try {
      return await this.chat.startDraft({
        userId: input.userId,
        provider: providerId,
        excerpt,
        documentId: input.documentId ?? null,
        documentTitle,
        documentLocator,
        promptId: input.promptId ?? null,
      });
    } catch (error) {
      throw new ChatPersistenceError('start_draft', error);
    }
  }

  /**
   * Loads the conversation, prepares the provider call, compacts if the next
   * turn would cross the model's budget, persists the user turn and appends it
   * to the provider message list. Errors before streaming are JSON-mappable.
   */
  async beginMessage(
    userId: string,
    conversationId: string,
    content: string,
    imageId: string | null = null,
    signal?: AbortSignal,
  ): Promise<MessageTurn> {
    let conversation: Conversation;
    try {
      ({ conversation } = await this.chat.get(userId, conversationId));
    } catch (error) {
      if (error instanceof ChatNotFoundError) throw error;
      throw new ChatPersistenceError('load_conversation', error);
    }

    let call = await this.prepareCall(userId, conversation);
    call = await this.maybeAutoCompact(userId, conversation, call, content, signal);

    if (imageId !== null) {
      const part = await this.imagePart(userId, conversation.provider, call.request.model, imageId);
      try {
        await this.chat.appendImageMessage(userId, conversationId, content, imageId);
      } catch (error) {
        throw new ChatPersistenceError('save_message', error);
      }
      // The image rides the turn being sent — the latest user message.
      call.request = { ...call.request, images: [part] };
    } else {
      try {
        await this.chat.appendMessage(userId, conversationId, 'user', content);
      } catch (error) {
        throw new ChatPersistenceError('save_message', error);
      }
    }

    call.messages.push({ role: 'user', content });
    return {
      userId,
      conversationId,
      conversation,
      call,
      firstMessage: content,
    };
  }

  /**
   * Runs the provider call for a prepared turn, then persists the assistant
   * reply and marks a draft sent. `onDelta` receives streamed text fragments.
   */
  async completeTurn(turn: MessageTurn, options: CompleteTurnOptions = {}): Promise<Message> {
    const scope = timeoutSignal(CHAT_TIMEOUT_MS, options.signal);
    let reply = '';
    try {
      const request: LlmRequest = {
        ...turn.call.request,
        system: turn.call.system,
        messages: turn.call.messages,
        signal: scope.signal,
      };
      await turn.call.client.stream(request, async (text) => {
        reply += text;
        if (options.onDelta) await options.onDelta(text);
      });
    } finally {
      scope.dispose();
    }

    let assistant: Message;
    try {
      assistant = await this.chat.appendMessage(
        turn.userId,
        turn.conversationId,
        'assistant',
        reply,
      );
    } catch (error) {
      throw new ChatPersistenceError('save_reply', error);
    }

    // Only now, with the reply in hand, does a draft become a conversation.
    if (isDraft(turn.conversation)) {
      try {
        await this.chat.markSent(turn.userId, turn.conversationId, turn.firstMessage);
      } catch (error) {
        this.log('createMessage: mark sent', error);
      }
    }
    return assistant;
  }

  /** Summarises the active history via the conversation's own model. */
  async compact(userId: string, conversationId: string, signal?: AbortSignal): Promise<Message> {
    let conversation: Conversation;
    try {
      ({ conversation } = await this.chat.get(userId, conversationId));
    } catch (error) {
      if (error instanceof ChatNotFoundError) throw error;
      throw new ChatPersistenceError('load_conversation', error);
    }

    let active: Message[];
    try {
      active = await this.chat.activeMessages(userId, conversationId);
    } catch (error) {
      throw new ChatPersistenceError('load_messages', error);
    }
    const exchanges = active.filter(
      (message) => message.role === 'user' || message.role === 'assistant',
    ).length;
    if (exchanges < 2) throw new NothingToCompactError();

    const call = await this.prepareCall(userId, conversation);
    call.messages = active.map((message) => ({
      role: message.role,
      content: message.content,
    }));

    const summary = await this.summarise(call, signal);
    try {
      return await this.chat.compact(userId, conversationId, summary);
    } catch (error) {
      throw new ChatPersistenceError('compact', error);
    }
  }

  private async prepareCall(userId: string, conversation: Conversation): Promise<PreparedCall> {
    const credentials = await this.provider.credentials(userId, conversation.provider);
    const model =
      credentials.model !== ''
        ? credentials.model
        : (findProvider(conversation.provider)?.defaultModel ?? '');
    const client = this.llmClientFor(conversation.provider);
    const system = await this.systemPrompt(userId, conversation);

    const active = await this.chat.activeMessages(userId, conversation.id);
    const messages: LlmMessage[] = active.map((message) => ({
      role: message.role,
      content: message.content,
    }));

    let request: LlmRequest = {
      provider: conversation.provider,
      baseUrl: credentials.baseUrl,
      apiKey: credentials.apiKey,
      model,
      maxTokens: DEFAULT_MAX_TOKENS,
    };

    if (conversation.excerpt.imageId !== null) {
      const part = await this.imagePart(
        userId,
        conversation.provider,
        model,
        conversation.excerpt.imageId,
      );
      request = { ...request, images: [part] };
    }
    return { client, request, system, messages };
  }

  /** Loads a stored screenshot and checks that the model can read images. */
  private async imagePart(
    userId: string,
    provider: string,
    model: string,
    imageId: string,
  ): Promise<{ mediaType: string; data: Uint8Array }> {
    const override = await this.provider.visionOverride(userId, visionOverrideKey(provider, model));
    if (!resolveVision(provider, model, override)) {
      throw new VisionUnsupportedError();
    }
    if (!this.images) throw new Error('image storage is not configured');
    return this.images.load(userId, imageId);
  }

  private async systemPrompt(userId: string, conversation: Conversation): Promise<string> {
    const parts: string[] = [];
    if (conversation.promptId !== null && this.prompts) {
      try {
        const body = await this.prompts.getBody(userId, conversation.promptId);
        if (body !== null && body.trim() !== '') parts.push(body.trim());
      } catch {
        /* a missing prompt contributes nothing */
      }
    }
    parts.push(HELP_SYSTEM_PROMPT);
    parts.push(MATH_SYSTEM_PROMPT);
    const excerptText = conversation.excerpt.text;
    if (excerptText !== null && excerptText.trim() !== '') {
      parts.push(`Passage:\n${excerptText}`);
    } else {
      parts.push(IMAGE_EXCERPT_PROMPT);
    }
    return parts.join('\n\n');
  }

  /** Asks the conversation's own model to fold its history into one summary. */
  private async summarise(call: PreparedCall, signal?: AbortSignal): Promise<string> {
    const scope = timeoutSignal(CHAT_TIMEOUT_MS, signal);
    try {
      const history: LlmMessage[] = [
        ...call.messages,
        { role: 'user', content: SUMMARISE_INSTRUCTION },
      ];
      const request: LlmRequest = {
        ...call.request,
        system: SUMMARISE_SYSTEM,
        messages: history,
        signal: scope.signal,
      };
      let summary = '';
      await call.client.stream(request, (text) => {
        summary += text;
      });
      return summary;
    } finally {
      scope.dispose();
    }
  }

  /**
   * Compacts before a turn that would cross the model's budget. A failed
   * compaction is swallowed: the message goes anyway, because losing a turn to
   * save tokens is a bad trade.
   */
  private async maybeAutoCompact(
    userId: string,
    conversation: Conversation,
    call: PreparedCall,
    incoming: string,
    signal?: AbortSignal,
  ): Promise<PreparedCall> {
    const budget = contextBudget(call.request.model, null);
    let estimate = estimateTokens(call.system) + estimateTokens(incoming);
    if (conversation.excerpt.text !== null) {
      estimate += estimateTokens(conversation.excerpt.text);
    }
    for (const message of call.messages) {
      estimate += estimateTokens(message.content);
    }
    if (estimate <= budget) return call;

    let summary: string;
    try {
      summary = await this.summarise(call, signal);
    } catch (error) {
      this.log('maybeAutoCompact: summarise', error);
      return call;
    }
    try {
      await this.chat.compact(userId, conversation.id, summary);
    } catch (error) {
      this.log('maybeAutoCompact: store', error);
      return call;
    }
    let active: Message[];
    try {
      active = await this.chat.activeMessages(userId, conversation.id);
    } catch {
      return call;
    }
    call.messages = active.map((message) => ({
      role: message.role,
      content: message.content,
    }));
    return call;
  }

  private log(scope: string, error: unknown): void {
    this.logger.error(`${scope}:`, error);
  }
}
