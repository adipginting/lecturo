import { dataUrl, postSseRequest } from './http';
import { readSse } from './sse';
import type { LlmClient, LlmMessage, LlmRequest, OnDelta, Usage } from './types';

/**
 * The OpenAI chat-completions client. OpenAI, Kimi, OpenRouter, DeepSeek and
 * the Lecturo relay all speak this shape.
 */

export type OpenAIContentPart =
  | { readonly type: 'text'; readonly text: string }
  | { readonly type: 'image_url'; readonly image_url: { readonly url: string } };

export interface OpenAIMessage {
  readonly role: string;
  readonly content: string | readonly OpenAIContentPart[];
}

interface OpenAIRequest {
  readonly model: string;
  readonly messages: readonly OpenAIMessage[];
  readonly stream: true;
  readonly max_tokens?: number;
}

/** Finds the latest user turn; images ride on it. -1 when there is none. */
export function lastUserIndex(messages: readonly LlmMessage[]): number {
  for (let index = messages.length - 1; index >= 0; index -= 1) {
    if (messages[index]?.role === 'user') return index;
  }
  return -1;
}

/** Builds the OpenAI message list, mapping a summary role to assistant. */
export function buildOpenAIMessages(request: LlmRequest): OpenAIMessage[] {
  const messages = request.messages ?? [];
  const images = request.images ?? [];
  const out: OpenAIMessage[] = [];
  if ((request.system ?? '') !== '') {
    out.push({ role: 'system', content: request.system as string });
  }

  const attachAt = lastUserIndex(messages);
  for (let index = 0; index < messages.length; index += 1) {
    const message = messages[index] as LlmMessage;
    const role = message.role === 'summary' ? 'assistant' : message.role;
    if (index === attachAt && images.length > 0) {
      const parts: OpenAIContentPart[] = [{ type: 'text', text: message.content }];
      for (const image of images) {
        parts.push({ type: 'image_url', image_url: { url: dataUrl(image) } });
      }
      out.push({ role, content: parts });
      continue;
    }
    out.push({ role, content: message.content });
  }
  return out;
}

interface OpenAIChunk {
  readonly choices?: ReadonlyArray<{
    readonly delta?: { readonly content?: unknown };
    readonly message?: { readonly content?: unknown };
  }>;
  readonly usage?: {
    readonly prompt_tokens?: unknown;
    readonly completion_tokens?: unknown;
  } | null;
}

function stringOrEmpty(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function numberOrZero(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0;
}

export class OpenAIClient implements LlmClient {
  async stream(request: LlmRequest, onDelta: OnDelta): Promise<Usage> {
    const endpoint = `${request.baseUrl.replace(/\/+$/, '')}/chat/completions`;
    const body: OpenAIRequest = {
      model: request.model,
      messages: buildOpenAIMessages(request),
      stream: true,
      ...(request.maxTokens ? { max_tokens: request.maxTokens } : {}),
    };
    const headers: Record<string, string> = {
      'Content-Type': 'application/json',
      Accept: 'text/event-stream',
    };
    if (request.apiKey !== '') headers.Authorization = `Bearer ${request.apiKey}`;

    const response = await postSseRequest({
      url: endpoint,
      headers,
      body: JSON.stringify(body),
      ...(request.signal === undefined ? {} : { signal: request.signal }),
    });

    const usage: Usage = { promptTokens: 0, completionTokens: 0 };
    await readSse(response.body, async (event) => {
      if (event.data === '' || event.data === '[DONE]') return;
      let chunk: OpenAIChunk;
      try {
        chunk = JSON.parse(event.data) as OpenAIChunk;
      } catch {
        return; // ignore keep-alives and non-JSON
      }
      if (chunk === null || typeof chunk !== 'object') return;
      if (chunk.usage !== null && typeof chunk.usage === 'object') {
        usage.promptTokens = numberOrZero(chunk.usage.prompt_tokens);
        usage.completionTokens = numberOrZero(chunk.usage.completion_tokens);
      }
      if (!Array.isArray(chunk.choices)) return;
      for (const choice of chunk.choices) {
        if (choice === null || typeof choice !== 'object') continue;
        let text = stringOrEmpty(choice.delta?.content);
        if (text === '') text = stringOrEmpty(choice.message?.content);
        if (text !== '') await onDelta(text);
      }
    });
    return usage;
  }
}
