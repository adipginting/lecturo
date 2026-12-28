// @vitest-environment node
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { describe, expect, it } from 'vitest';
import {
  AnthropicClient,
  LlmProviderError,
  LlmUnsupportedProviderError,
  OpenAIClient,
  SseParser,
  anthropicEndpoint,
  buildAnthropicMessages,
  buildOpenAIMessages,
  clientFor,
  encodeSseEvent,
  parseSseText,
  readSse,
} from './index';
import type { LlmRequest } from './types';

interface Captured {
  readonly method: string;
  readonly url: string;
  readonly headers: Record<string, string | string[] | undefined>;
  readonly body: string;
}

async function startUpstream(
  handler: (
    request: Captured,
    respond: (status: number, headers: Record<string, string>, body: string) => void,
  ) => void,
): Promise<{ url: string; close: () => Promise<void> }> {
  const server = createServer((req, res) => {
    const chunks: Buffer[] = [];
    req.on('data', (chunk: Buffer) => chunks.push(chunk));
    req.on('end', () => {
      const captured: Captured = {
        method: req.method ?? 'GET',
        url: req.url ?? '/',
        headers: req.headers,
        body: Buffer.concat(chunks).toString('utf8'),
      };
      handler(captured, (status, headers, body) => {
        res.writeHead(status, headers);
        res.end(body);
      });
    });
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address() as AddressInfo;
  return {
    url: `http://127.0.0.1:${address.port}`,
    close: () =>
      new Promise<void>((resolve, reject) => {
        server.close((error) => (error ? reject(error) : resolve()));
      }),
  };
}

describe('SSE parsing and encoding', () => {
  it('parses events incrementally with comments, multi-line data, CRLF and trailing flush', () => {
    const parser = new SseParser();
    const first = parser.push(': keepalive\r\n\r\nevent: delta\r\ndata: {"a":1}\r\n\r\nda');
    expect(first).toEqual([{ event: 'delta', data: '{"a":1}' }]);
    const rest = [...parser.push('ta: one\ndata: two'), ...parser.finish()];
    expect(rest).toEqual([{ event: '', data: 'one\ntwo' }]);
  });

  it('keeps the event name across lines and ignores unknown fields', () => {
    const events = parseSseText(
      'event: error\nid: 7\nretry: 100\ndata: {"message":"x"}\n\n' +
        'data: [DONE]\n\n' +
        'data:\n\n',
    );
    expect(events).toEqual([
      { event: 'error', data: '{"message":"x"}' },
      { event: '', data: '[DONE]' },
      { event: '', data: '' },
    ]);
  });

  it('encodes named events', () => {
    expect(encodeSseEvent('delta', { text: 'Hel' })).toBe('event: delta\ndata: {"text":"Hel"}\n\n');
  });

  it('reads a stream split across chunks and multi-byte characters', async () => {
    const encoder = new TextEncoder();
    const full = encodeSseEvent('delta', { text: 'héllo 😀' });
    const bytes = encoder.encode(full);
    const stream = new ReadableStream<Uint8Array>({
      start(controller) {
        for (let index = 0; index < bytes.length; index += 3) {
          controller.enqueue(bytes.slice(index, index + 3));
        }
        controller.close();
      },
    });
    const events: { event: string; data: string }[] = [];
    await readSse(stream, (event) => {
      events.push(event);
    });
    expect(events).toEqual([{ event: 'delta', data: JSON.stringify({ text: 'héllo 😀' }) }]);
  });
});

describe('OpenAI-compatible client', () => {
  it('streams deltas, extracts usage and sends the expected request', async () => {
    let captured: Captured | undefined;
    const upstream = await startUpstream((request, respond) => {
      captured = request;
      const sse = [
        'data: {"choices":[{"delta":{"content":"Hel"}}]}\n\n',
        ': keepalive\n\n',
        'data: not json\n\n',
        'data: {"choices":[{"delta":{"content":"lo, "}}]}\n\n',
        'data: {"choices":[{"message":{"content":"world"}}]}\n\n',
        'data: {"choices":[],"usage":{"prompt_tokens":11,"completion_tokens":3}}\n\n',
        'data: [DONE]\n\n',
      ].join('');
      respond(200, { 'Content-Type': 'text/event-stream' }, sse);
    });
    try {
      const client = new OpenAIClient();
      let out = '';
      const usage = await client.stream(
        {
          provider: 'openai',
          baseUrl: `${upstream.url}/`,
          apiKey: 'sk-test',
          model: 'test-model',
          system: 'be terse',
          messages: [{ role: 'user', content: 'hi' }],
          maxTokens: 1024,
        },
        (text) => {
          out += text;
        },
      );
      expect(out).toBe('Hello, world');
      expect(usage).toEqual({ promptTokens: 11, completionTokens: 3 });
      expect(captured?.method).toBe('POST');
      expect(captured?.url).toBe('/chat/completions');
      expect(captured?.headers['authorization']).toBe('Bearer sk-test');
      expect(captured?.headers['accept']).toBe('text/event-stream');
      expect(captured?.headers['content-type']).toBe('application/json');
      const body = JSON.parse(captured?.body ?? '{}') as Record<string, unknown>;
      expect(body['model']).toBe('test-model');
      expect(body['stream']).toBe(true);
      expect(body['max_tokens']).toBe(1024);
      expect(body['messages']).toEqual([
        { role: 'system', content: 'be terse' },
        { role: 'user', content: 'hi' },
      ]);
    } finally {
      await upstream.close();
    }
  });

  it('omits Authorization when no key is stored and max_tokens when zero', async () => {
    let captured: Captured | undefined;
    const upstream = await startUpstream((request, respond) => {
      captured = request;
      respond(200, { 'Content-Type': 'text/event-stream' }, 'data: [DONE]\n\n');
    });
    try {
      await new OpenAIClient().stream(
        {
          provider: 'lecturo',
          baseUrl: upstream.url,
          apiKey: '',
          model: 'lecturo-cloud',
          messages: [{ role: 'user', content: 'hi' }],
        },
        () => undefined,
      );
      expect(captured?.headers['authorization']).toBeUndefined();
      const body = JSON.parse(captured?.body ?? '{}') as Record<string, unknown>;
      expect(body['max_tokens']).toBeUndefined();
    } finally {
      await upstream.close();
    }
  });

  it('reports provider errors with status and upstream detail', async () => {
    const upstream = await startUpstream((_request, respond) => {
      respond(401, { 'Content-Type': 'application/json' }, '{"error":{"message":"bad key"}}');
    });
    try {
      const client = new OpenAIClient();
      await expect(
        client.stream(
          {
            provider: 'openai',
            baseUrl: upstream.url,
            apiKey: 'sk',
            model: 'm',
            messages: [{ role: 'user', content: 'x' }],
          },
          () => undefined,
        ),
      ).rejects.toMatchObject({
        name: 'LlmProviderError',
        status: 401,
        statusText: 'Unauthorized',
        detail: '{"error":{"message":"bad key"}}',
        message: 'llm: provider error: 401 Unauthorized: {"error":{"message":"bad key"}}',
      });
    } finally {
      await upstream.close();
    }
  });

  it('bounds provider error detail to 500 bytes', async () => {
    const long = 'x'.repeat(1200);
    const upstream = await startUpstream((_request, respond) => {
      respond(500, { 'Content-Type': 'text/plain' }, long);
    });
    try {
      const client = new OpenAIClient();
      const failure = await client
        .stream(
          {
            provider: 'openai',
            baseUrl: upstream.url,
            apiKey: '',
            model: 'm',
            messages: [{ role: 'user', content: 'x' }],
          },
          () => undefined,
        )
        .catch((error: unknown) => error);
      expect(failure).toBeInstanceOf(LlmProviderError);
      expect((failure as LlmProviderError).detail).toHaveLength(500);
    } finally {
      await upstream.close();
    }
  });

  it('attaches images to the latest user turn and maps summary to assistant', () => {
    const request: LlmRequest = {
      provider: 'openai',
      baseUrl: 'https://example.test',
      apiKey: '',
      model: 'm',
      messages: [
        { role: 'user', content: 'first question' },
        { role: 'assistant', content: 'first answer' },
        { role: 'user', content: 'what is this?' },
      ],
      images: [{ mediaType: 'image/png', data: Buffer.from('PNGDATA') }],
    };
    const messages = buildOpenAIMessages(request);
    expect(messages).toHaveLength(3);
    expect(typeof messages[0]?.content).toBe('string');
    expect(messages[2]?.content).toEqual([
      { type: 'text', text: 'what is this?' },
      {
        type: 'image_url',
        image_url: { url: 'data:image/png;base64,UE5HREFUQQ==' },
      },
    ]);

    const summary = buildOpenAIMessages({
      ...request,
      messages: [
        { role: 'summary', content: 'earlier' },
        { role: 'user', content: 'now' },
      ],
      images: [],
    });
    expect(summary[0]?.role).toBe('assistant');
    expect(summary[1]?.role).toBe('user');
  });
});

describe('Anthropic native client', () => {
  it('streams content blocks, extracts usage and sends native headers', async () => {
    let captured: Captured | undefined;
    const upstream = await startUpstream((request, respond) => {
      captured = request;
      const sse = [
        'event: message_start\n',
        'data: {"type":"message_start","message":{"usage":{"input_tokens":7}}}\n\n',
        'event: content_block_delta\n',
        'data: {"type":"content_block_delta","delta":{"text":"Hi "}}\n\n',
        'event: content_block_delta\n',
        'data: {"type":"content_block_delta","delta":{"text":"there"}}\n\n',
        'event: message_delta\n',
        'data: {"type":"message_delta","usage":{"output_tokens":2}}\n\n',
      ].join('');
      respond(200, { 'Content-Type': 'text/event-stream' }, sse);
    });
    try {
      const client = new AnthropicClient();
      let out = '';
      const usage = await client.stream(
        {
          provider: 'anthropic',
          baseUrl: upstream.url,
          apiKey: 'ak-test',
          model: 'claude',
          system: 'sys',
          messages: [{ role: 'user', content: 'hi' }],
        },
        (text) => {
          out += text;
        },
      );
      expect(out).toBe('Hi there');
      expect(usage).toEqual({ promptTokens: 7, completionTokens: 2 });
      expect(captured?.url).toBe('/v1/messages');
      expect(captured?.headers['x-api-key']).toBe('ak-test');
      expect(captured?.headers['anthropic-version']).toBe('2023-06-01');
      const body = JSON.parse(captured?.body ?? '{}') as Record<string, unknown>;
      expect(body['max_tokens']).toBe(1024);
      expect(body['system']).toBe('sys');
      expect(body['stream']).toBe(true);
      expect(body['messages']).toEqual([{ role: 'user', content: 'hi' }]);
    } finally {
      await upstream.close();
    }
  });

  it('attaches base64 image blocks to the latest user turn and maps roles', () => {
    const request: LlmRequest = {
      provider: 'anthropic',
      baseUrl: 'https://api.anthropic.com',
      apiKey: '',
      model: 'claude',
      messages: [
        { role: 'summary', content: 'earlier' },
        { role: 'user', content: 'first' },
        { role: 'assistant', content: 'answer' },
        { role: 'user', content: 'now' },
      ],
      images: [{ mediaType: 'image/png', data: Buffer.from('PNGDATA') }],
    };
    const messages = buildAnthropicMessages(request);
    expect(messages[0]?.role).toBe('assistant');
    expect(messages[1]?.role).toBe('user');
    expect(typeof messages[1]?.content).toBe('string');
    expect(messages[3]?.content).toEqual([
      { type: 'text', text: 'now' },
      {
        type: 'image',
        source: {
          type: 'base64',
          media_type: 'image/png',
          data: 'UE5HREFUQQ==',
        },
      },
    ]);
  });

  it('uses the /v1/messages endpoint with or without a /v1 base', () => {
    expect(anthropicEndpoint('https://api.anthropic.com')).toBe(
      'https://api.anthropic.com/v1/messages',
    );
    expect(anthropicEndpoint('https://api.anthropic.com/v1/')).toBe(
      'https://api.anthropic.com/v1/messages',
    );
  });

  it('turns a streamed error event into an error', async () => {
    const upstream = await startUpstream((_request, respond) => {
      respond(
        200,
        { 'Content-Type': 'text/event-stream' },
        'event: error\ndata: {"type":"error","error":{"message":"overloaded"}}\n\n',
      );
    });
    try {
      await expect(
        new AnthropicClient().stream(
          {
            provider: 'anthropic',
            baseUrl: upstream.url,
            apiKey: 'ak',
            model: 'claude',
            messages: [{ role: 'user', content: 'hi' }],
          },
          () => undefined,
        ),
      ).rejects.toThrow('llm: overloaded');
    } finally {
      await upstream.close();
    }
  });
});

describe('clientFor', () => {
  it('selects the OpenAI-compatible or Anthropic client', () => {
    for (const provider of ['openai', 'kimi', 'openrouter', 'deepseek', 'lecturo']) {
      expect(clientFor(provider)).toBeInstanceOf(OpenAIClient);
    }
    expect(clientFor('anthropic')).toBeInstanceOf(AnthropicClient);
    expect(() => clientFor('copilot')).toThrow(LlmUnsupportedProviderError);
    expect(() => clientFor('other')).toThrow('llm: unsupported provider: other');
  });
});
