import { parseErrorEnvelope } from '../domain/error-envelope';
import type { components, operations } from './api-schema';
import { parseSseEvent } from './sse';

type Schemas = components['schemas'];

export type UserDto = Schemas['User'];
export type DocumentDto = Schemas['Document'];
export type DocumentFormat = Schemas['DocumentFormat'];
export type SavedPromptDto = Schemas['SavedPrompt'];
export type ConversationDto = Schemas['Conversation'];
export type ConversationWithMessagesDto = Schemas['ConversationWithMessages'];
export type MessageDto = Schemas['Message'];
export type ProviderId = Schemas['ProviderId'];
export type ProviderSettingsDto = Schemas['ProviderSettings'];
export type ProviderStatusDto = ProviderSettingsDto['providers'][number];
export type ServerSettingsDto = Schemas['ServerSettings'];
export type RemotePageDto = Schemas['RemotePage'];
export type RemoteItemDto = Schemas['RemoteItem'];
export type ImageDto = Schemas['Image'];
export type SkillDto = Schemas['Skill'];
export type RemoteSkillDto = Schemas['RemoteSkill'];
export type SkillRunDto = Schemas['SkillRun'];

export type CreateConversationInput = NonNullable<
  operations['createConversation']['requestBody']
>['content']['application/json'];
export type UpdateConversationInput = NonNullable<
  operations['updateConversation']['requestBody']
>['content']['application/json'];
export type UpdateProviderInput = NonNullable<
  operations['updateProviderSettings']['requestBody']
>['content']['application/json'];
export type UpdateServersInput = NonNullable<
  operations['updateServerSettings']['requestBody']
>['content']['application/json'];

/** An API failure carrying the server's stable error code. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;

  constructor(status: number, code: string, message: string) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
  }
}

export const API_BASE = '/api/v1';

export interface ApiClientOptions {
  readonly fetch?: typeof globalThis.fetch;
  readonly baseUrl?: string;
  readonly readCookie?: (name: string) => string | undefined;
}

/** Reads a readable cookie (with URL-decoding) in the browser. */
export function readDocumentCookie(name: string): string | undefined {
  if (typeof document === 'undefined') return undefined;
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = document.cookie.match(new RegExp(`(?:^|;\\s*)${escaped}=([^;]+)`));
  if (!match) return undefined;
  try {
    return decodeURIComponent(match[1]);
  } catch {
    return match[1];
  }
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : null;
}

function isMessageDto(value: unknown): value is MessageDto {
  const message = asRecord(value);
  return (
    message !== null &&
    typeof message['id'] === 'string' &&
    typeof message['conversationId'] === 'string' &&
    (message['role'] === 'user' || message['role'] === 'assistant') &&
    typeof message['content'] === 'string' &&
    typeof message['createdAt'] === 'string'
  );
}

type HttpMethod = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD';

/**
 * Typed client for `api/openapi.yaml`: same-origin cookies, a double-submit
 * CSRF header on writes, and the canonical JSON error envelope.
 */
export class ApiClient {
  private readonly fetchImpl: typeof globalThis.fetch;
  private readonly baseUrl: string;
  private readonly readCookie: (name: string) => string | undefined;

  constructor(options: ApiClientOptions = {}) {
    this.fetchImpl = options.fetch ?? ((input, init) => globalThis.fetch(input, init));
    this.baseUrl = options.baseUrl ?? API_BASE;
    this.readCookie = options.readCookie ?? readDocumentCookie;
  }

  // ---- auth ----
  register(email: string, password: string): Promise<UserDto> {
    return this.request('POST', '/auth/register', { email, password });
  }

  login(email: string, password: string): Promise<UserDto> {
    return this.request('POST', '/auth/login', { email, password });
  }

  async logout(): Promise<void> {
    await this.request<void>('POST', '/auth/logout');
  }

  me(): Promise<UserDto> {
    return this.request('GET', '/auth/me');
  }

  // ---- documents ----
  async listDocuments(): Promise<DocumentDto[]> {
    const page = await this.request<{ items: DocumentDto[] }>('GET', '/documents');
    return page.items;
  }

  getDocument(id: string): Promise<DocumentDto> {
    return this.request('GET', `/documents/${encodeURIComponent(id)}`);
  }

  uploadDocument(file: File): Promise<DocumentDto> {
    const form = new FormData();
    form.append('file', file);
    return this.send<DocumentDto>('POST', '/documents', form, true);
  }

  importDocument(url: string): Promise<DocumentDto> {
    return this.request('POST', '/documents/import-url', { url });
  }

  deleteDocument(id: string): Promise<void> {
    return this.request('DELETE', `/documents/${encodeURIComponent(id)}`);
  }

  savePosition(id: string, locator: string): Promise<void> {
    return this.request('PUT', `/documents/${encodeURIComponent(id)}/position`, { locator });
  }

  /** Streaming URL for the in-browser reader (cookies accompany same-origin requests). */
  documentFileUrl(id: string): string {
    return `${this.baseUrl}/documents/${encodeURIComponent(id)}/file`;
  }

  // ---- images (screenshot crops) ----
  uploadImage(blob: Blob): Promise<ImageDto> {
    const form = new FormData();
    form.append('file', blob, 'crop.png');
    return this.send<ImageDto>('POST', '/images', form, true);
  }

  /** Same-origin URL for an image (cookies accompany the request). */
  imageUrl(id: string): string {
    return `${this.baseUrl}/images/${encodeURIComponent(id)}`;
  }

  // ---- prompts ----
  async listPrompts(): Promise<SavedPromptDto[]> {
    const page = await this.request<{ items: SavedPromptDto[] }>('GET', '/prompts');
    return page.items;
  }

  createPrompt(title: string, body: string): Promise<SavedPromptDto> {
    return this.request('POST', '/prompts', { title, body });
  }

  updatePrompt(id: string, patch: { title?: string; body?: string }): Promise<SavedPromptDto> {
    return this.request('PUT', `/prompts/${encodeURIComponent(id)}`, patch);
  }

  deletePrompt(id: string): Promise<void> {
    return this.request('DELETE', `/prompts/${encodeURIComponent(id)}`);
  }

  // ---- skills ----
  async listSkills(): Promise<SkillDto[]> {
    const page = await this.request<{ items: SkillDto[] }>('GET', '/skills');
    return page.items;
  }

  async browseSkills(url: string): Promise<RemoteSkillDto[]> {
    const page = await this.request<{ items: RemoteSkillDto[] }>('POST', '/skills/browse', { url });
    return page.items;
  }

  installSkill(skill: RemoteSkillDto): Promise<void> {
    return this.request('POST', '/skills', skill);
  }

  uninstallSkill(skillId: string): Promise<void> {
    return this.request('DELETE', `/skills/${encodeURIComponent(skillId)}`);
  }

  setSkillEnabled(skillId: string, enabled: boolean): Promise<void> {
    return this.request('PATCH', `/skills/${encodeURIComponent(skillId)}`, { enabled });
  }

  async listSkillRuns(documentId?: string): Promise<SkillRunDto[]> {
    const query = documentId ? `?documentId=${encodeURIComponent(documentId)}` : '';
    const page = await this.request<{ items: SkillRunDto[] }>('GET', `/skills/runs${query}`);
    return page.items;
  }

  // ---- provider ----
  getProvider(): Promise<ProviderSettingsDto> {
    return this.request('GET', '/provider');
  }

  updateProvider(patch: UpdateProviderInput): Promise<ProviderSettingsDto> {
    return this.request('PUT', '/provider', patch);
  }

  async listModels(): Promise<string[]> {
    const page = await this.request<{ items: string[] }>('GET', '/provider/models');
    return page.items;
  }

  // ---- conversations ----
  async listConversations(
    options: { documentId?: string; status?: 'draft' | 'sent' } = {},
  ): Promise<ConversationDto[]> {
    const params = new URLSearchParams();
    if (options.documentId) params.set('documentId', options.documentId);
    if (options.status) params.set('status', options.status);
    const query = params.toString();
    const page = await this.request<{ items: ConversationDto[] }>(
      'GET',
      `/conversations${query ? `?${query}` : ''}`,
    );
    return page.items;
  }

  createConversation(input: CreateConversationInput): Promise<ConversationDto> {
    return this.request('POST', '/conversations', { ...input, excerpt: input.excerpt ?? '' });
  }

  getConversation(id: string): Promise<ConversationWithMessagesDto> {
    return this.request('GET', `/conversations/${encodeURIComponent(id)}`);
  }

  updateConversation(id: string, patch: UpdateConversationInput): Promise<ConversationDto> {
    return this.request('PATCH', `/conversations/${encodeURIComponent(id)}`, patch);
  }

  deleteConversation(id: string): Promise<void> {
    return this.request('DELETE', `/conversations/${encodeURIComponent(id)}`);
  }

  sendMessage(conversationId: string, content: string, imageId?: string): Promise<MessageDto> {
    const body = imageId ? { content, imageId } : { content };
    return this.request(
      'POST',
      `/conversations/${encodeURIComponent(conversationId)}/messages?stream=false`,
      body,
    );
  }

  compactConversation(conversationId: string): Promise<MessageDto> {
    return this.request('POST', `/conversations/${encodeURIComponent(conversationId)}/compact`);
  }

  /**
   * Streams a reply. Calls onDelta for each chunk and resolves with the final
   * message. Uses fetch (not EventSource) so the CSRF header can be sent.
   */
  async streamMessage(
    conversationId: string,
    content: string,
    onDelta: (text: string) => void,
    signal?: AbortSignal,
    imageId?: string,
  ): Promise<MessageDto> {
    const response = await this.fetchImpl(
      `${this.baseUrl}/conversations/${encodeURIComponent(conversationId)}/messages`,
      {
        method: 'POST',
        credentials: 'include',
        headers: {
          'Content-Type': 'application/json',
          'X-CSRF-Token': this.csrfToken(),
        },
        body: JSON.stringify(imageId ? { content, imageId } : { content }),
        signal: signal ?? null,
      },
    );
    if (!response.ok || !response.body) {
      throw await this.toError(response);
    }

    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';
    let done: MessageDto | null = null;
    let failure: ApiError | null = null;

    const handleEvent = (raw: string): void => {
      const parsed = parseSseEvent(raw);
      if (!parsed) return;
      if (parsed.event === 'delta') {
        const text = asRecord(parsed.data)?.['text'];
        if (typeof text === 'string') onDelta(text);
      } else if (parsed.event === 'done') {
        const message = asRecord(parsed.data)?.['message'];
        if (isMessageDto(message)) done = message;
      } else if (parsed.event === 'error') {
        const error = asRecord(asRecord(parsed.data)?.['error']);
        const code = typeof error?.['code'] === 'string' ? error['code'] : 'upstream_failed';
        const message =
          typeof error?.['message'] === 'string'
            ? error['message']
            : 'The model could not be reached.';
        failure = new ApiError(502, code, message);
      }
    };

    for (;;) {
      const { value, done: streamDone } = await reader.read();
      if (streamDone) break;
      buffer += decoder.decode(value, { stream: true });

      let boundary = buffer.indexOf('\n\n');
      while (boundary >= 0) {
        const raw = buffer.slice(0, boundary);
        buffer = buffer.slice(boundary + 2);
        handleEvent(raw);
        boundary = buffer.indexOf('\n\n');
      }
    }
    buffer += decoder.decode();
    if (buffer.trim().length > 0) handleEvent(buffer);

    if (signal?.aborted) {
      throw new DOMException('The reply was stopped.', 'AbortError');
    }
    if (failure) throw failure;
    if (!done) throw new ApiError(502, 'upstream_failed', 'The reply ended unexpectedly.');
    return done;
  }

  // ---- servers ----
  getServers(): Promise<ServerSettingsDto> {
    return this.request('GET', '/servers');
  }

  updateServers(patch: UpdateServersInput): Promise<ServerSettingsDto> {
    return this.request('PUT', '/servers', patch);
  }

  // ---- remote libraries ----
  browseRemote(source: string, path?: string): Promise<RemotePageDto> {
    const query = path ? `?path=${encodeURIComponent(path)}` : '';
    return this.request('GET', `/remote/${encodeURIComponent(source)}/browse${query}`);
  }

  searchRemote(source: string, q: string): Promise<RemotePageDto> {
    return this.request(
      'GET',
      `/remote/${encodeURIComponent(source)}/search?q=${encodeURIComponent(q)}`,
    );
  }

  downloadRemote(source: string, item: RemoteItemDto): Promise<DocumentDto> {
    return this.request('POST', `/remote/${encodeURIComponent(source)}/download`, {
      remoteId: item.remoteId,
      url: item.url ?? '',
      title: item.title,
    });
  }

  // ---- plumbing ----
  private request<T>(method: HttpMethod, path: string, body?: unknown): Promise<T> {
    const isForm = typeof FormData !== 'undefined' && body instanceof FormData;
    return this.send<T>(method, path, body, isForm);
  }

  private async send<T>(
    method: HttpMethod,
    path: string,
    body: unknown,
    isForm: boolean,
  ): Promise<T> {
    const headers: Record<string, string> = {};
    if (body !== undefined && !isForm) headers['Content-Type'] = 'application/json';
    if (method !== 'GET' && method !== 'HEAD') headers['X-CSRF-Token'] = this.csrfToken();

    const response = await this.fetchImpl(`${this.baseUrl}${path}`, {
      method,
      credentials: 'include',
      headers,
      body: body === undefined ? undefined : isForm ? (body as FormData) : JSON.stringify(body),
    });

    if (!response.ok) throw await this.toError(response);
    if (response.status === 204) return undefined as T;

    const text = await response.text();
    return (text ? JSON.parse(text) : undefined) as T;
  }

  private async toError(response: Response): Promise<ApiError> {
    let code = 'internal_error';
    let message = `Request failed (${response.status}).`;
    try {
      const payload: unknown = await response.json();
      const envelope = parseErrorEnvelope(payload);
      if (envelope) {
        code = envelope.error.code;
        message = envelope.error.message;
      }
    } catch {
      /* keep the defaults */
    }
    return new ApiError(response.status, code, message);
  }

  private csrfToken(): string {
    return this.readCookie('lecturo_csrf') ?? '';
  }
}

export const api = new ApiClient();
