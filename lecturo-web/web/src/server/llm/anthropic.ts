import { postSseRequest } from './http';
import { lastUserIndex } from './openai';
import { readSse } from './sse';
import type { LlmClient, LlmMessage, LlmRequest, OnDelta, Usage } from './types';

/**
 * The Anthropic native Messages API client: `/v1/messages`, `x-api-key`,
 * `anthropic-version: 2023-06-01`, and content blocks for images.
 */

export type AnthropicContentBlock =
  | { readonly type: 'text'; readonly text: string }
  | {
      readonly type: 'image';
      readonly source: {
        readonly type: 'base64';
        readonly media_type: string;
        readonly data: string;
      };
    };

export interface AnthropicMessage {
  readonly role: string;
  readonly content: string | readonly AnthropicContentBlock[];
}

interface AnthropicRequest {
  readonly model: string;
  readonly max_tokens: number;
  readonly system?: string;
  readonly messages: readonly AnthropicMessage[];
  readonly stream: true;
}

/** Maps turns to Anthropic's shape: user/assistant only, summaries as assistant. */
export function buildAnthropicMessages(request: LlmRequest): AnthropicMessage[] {
  const messages = request.messages ?? [];
  const images = request.images ?? [];
  const out: AnthropicMessage[] = [];
  const attachAt = lastUserIndex(messages);

  for (let index = 0; index < messages.length; index += 1) {
    const message = messages[index] as LlmMessage;
    let role: string;
    switch (message.role) {
      case 'user':
      case 'assistant':
        role = message.role;
        break;
      case 'summary':
      case 'system':
        role = 'assistant';
        break;
      default:
        role = 'user';
        break;
    }

    if (index === attachAt && images.length > 0) {
      const blocks: AnthropicContentBlock[] = [{ type: 'text', text: message.content }];
      for (const image of images) {
        blocks.push({
          type: 'image',
          source: {
            type: 'base64',
            media_type: image.mediaType,
            data: Buffer.from(image.data).toString('base64'),
          },
        });
      }
      out.push({ role, content: blocks });
      continue;
    }
    out.push({ role, content: message.content });
  }
  return out;
}

/** Anthropic's endpoint: base ending in /v1 gets /messages, else /v1/messages. */
export function anthropicEndpoint(baseUrl: string): string {
  const base = baseUrl.replace(/\/+$/, '');
  if (base.endsWith('/v1')) return `${base}/messages`;
  return `${base}/v1/messages`;
}

interface AnthropicEnvelope {
  readonly type?: unknown;
  readonly message?: {
    readonly usage?: { readonly input_tokens?: unknown };
  } | null;
  readonly delta?: { readonly text?: unknown; readonly stop_reason?: unknown } | null;
  readonly usage?: { readonly output_tokens?: unknown } | null;
  readonly error?: { readonly message?: unknown } | null;
}

function numberOrZero(value: unknown): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : 0;
}

export class AnthropicClient implements LlmClient {
  async stream(request: LlmRequest, onDelta: OnDelta): Promise<Usage> {
    const endpoint = anthropicEndpoint(request.baseUrl);
    const maxTokens = request.maxTokens && request.maxTokens > 0 ? request.maxTokens : 1024;
    const body: AnthropicRequest = {
      model: request.model,
      max_tokens: maxTokens,
      ...((request.system ?? '') === '' ? {} : { system: request.system as string }),
      messages: buildAnthropicMessages(request),
      stream: true,
    };
    const headers: Record<string, string> = {
      'Content-Type': 'application/json',
      Accept: 'text/event-stream',
      'anthropic-version': '2023-06-01',
      'x-api-key': request.apiKey,
    };

    const response = await postSseRequest({
      url: endpoint,
      headers,
      body: JSON.stringify(body),
      ...(request.signal === undefined ? {} : { signal: request.signal }),
    });

    const usage: Usage = { promptTokens: 0, completionTokens: 0 };
    await readSse(response.body, async (event) => {
      if (event.data === '') return;
      let envelope: AnthropicEnvelope;
      try {
        envelope = JSON.parse(event.data) as AnthropicEnvelope;
      } catch {
        return;
      }
      if (envelope === null || typeof envelope !== 'object') return;

      switch (envelope.type) {
        case 'message_start':
          if (envelope.message !== null && typeof envelope.message === 'object') {
            usage.promptTokens = numberOrZero(envelope.message.usage?.input_tokens);
          }
          break;
        case 'content_block_delta': {
          const text = envelope.delta?.text;
          if (typeof text === 'string' && text !== '') await onDelta(text);
          break;
        }
        case 'message_delta':
          usage.completionTokens = numberOrZero(envelope.usage?.output_tokens);
          break;
        case 'error':
          if (envelope.error !== null && typeof envelope.error === 'object') {
            const message =
              typeof envelope.error.message === 'string' ? envelope.error.message : '';
            throw new Error(`llm: ${message}`);
          }
          break;
        default:
          break;
      }
    });
    return usage;
  }
}
