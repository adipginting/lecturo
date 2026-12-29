import { describe, expect, it } from 'vitest';
import { ApiClient, ApiError, type MessageDto, type UserDto } from './api';

const user: UserDto = {
  id: 'u1',
  email: 'reader@example.com',
  createdAt: '2026-12-28T00:00:00Z',
};

const message: MessageDto = {
  id: 'm2',
  conversationId: 'c1',
  role: 'assistant',
  content: 'Hello there',
  isSummary: false,
  superseded: false,
  createdAt: '2026-12-28T00:00:01Z',
};

interface FetchCall {
  url: string;
  init: RequestInit;
}

function recordingFetch(
  responder: (url: string, init: RequestInit) => Response | Promise<Response>,
) {
  const calls: FetchCall[] = [];
  const fetchMock = async (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
    const url =
      typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
    calls.push({ url, init: init ?? {} });
    return responder(url, init ?? {});
  };
  return { fetch: fetchMock as typeof fetch, calls };
}

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

function streamResponse(chunks: string[]): Response {
  const encoder = new TextEncoder();
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      for (const chunk of chunks) controller.enqueue(encoder.encode(chunk));
      controller.close();
    },
  });
  return new Response(stream, { status: 200, headers: { 'Content-Type': 'text/event-stream' } });
}

function headersOf(call: FetchCall): Record<string, string> {
  return call.init.headers as Record<string, string>;
}

describe('ApiClient', () => {
  it('sends JSON writes with cookies and the CSRF token', async () => {
    const { fetch, calls } = recordingFetch(() => jsonResponse(user));
    const client = new ApiClient({
      fetch,
      readCookie: (name) => (name === 'lecturo_csrf' ? 'csrf-1' : undefined),
    });

    await expect(client.login('reader@example.com', 'long-enough-password')).resolves.toEqual(user);

    expect(calls).toHaveLength(1);
    const call = calls[0]!;
    expect(call.url).toBe('/api/v1/auth/login');
    expect(call.init.method).toBe('POST');
    expect(call.init.credentials).toBe('include');
    expect(headersOf(call)).toEqual({
      'Content-Type': 'application/json',
      'X-CSRF-Token': 'csrf-1',
    });
    expect(JSON.parse(String(call.init.body))).toEqual({
      email: 'reader@example.com',
      password: 'long-enough-password',
    });
  });

  it('uses GET without a CSRF header and unwraps list pages', async () => {
    const documents = [
      {
        id: 'd1',
        title: 'Meditations',
        format: 'epub',
        createdAt: '2026-12-28T00:00:00Z',
        updatedAt: '2026-12-28T00:00:00Z',
      },
    ];
    const { fetch, calls } = recordingFetch(() => jsonResponse({ items: documents }));
    const client = new ApiClient({ fetch, readCookie: () => 'unused' });

    await expect(client.listDocuments()).resolves.toEqual(documents);

    const call = calls[0]!;
    expect(call.url).toBe('/api/v1/documents');
    expect(call.init.method).toBe('GET');
    expect(call.init.body).toBeUndefined();
    expect(headersOf(call)).toEqual({});
  });

  it('parses the canonical JSON error envelope', async () => {
    const { fetch } = recordingFetch(() =>
      jsonResponse({ error: { code: 'unauthorized', message: 'Sign in to continue.' } }, 401),
    );
    const client = new ApiClient({ fetch });

    await expect(client.me()).rejects.toSatisfy(
      (error: unknown) =>
        error instanceof ApiError &&
        error.name === 'ApiError' &&
        error.status === 401 &&
        error.code === 'unauthorized' &&
        error.message === 'Sign in to continue.',
    );
  });

  it('falls back to a stable error when the body is not an envelope', async () => {
    const { fetch } = recordingFetch(() => new Response('not json', { status: 500 }));
    const client = new ApiClient({ fetch });

    await expect(client.me()).rejects.toSatisfy(
      (error: unknown) =>
        error instanceof ApiError &&
        error.status === 500 &&
        error.code === 'internal_error' &&
        error.message === 'Request failed (500).',
    );
  });

  it('reads the CSRF token from the readable lecturo_csrf cookie', async () => {
    document.cookie = 'lecturo_csrf=abc%20def; path=/';
    const { fetch, calls } = recordingFetch(() => jsonResponse({ ok: true }));
    const client = new ApiClient({ fetch });

    await client.createPrompt('Title', 'Body');

    expect(headersOf(calls[0]!)['X-CSRF-Token']).toBe('abc def');
  });

  it('uploads multipart form data without a JSON content type', async () => {
    const document = {
      id: 'd1',
      title: 'sample',
      format: 'pdf',
      createdAt: '2026-12-28T00:00:00Z',
      updatedAt: '2026-12-28T00:00:00Z',
    };
    const { fetch, calls } = recordingFetch(() => jsonResponse(document, 201));
    const client = new ApiClient({ fetch, readCookie: () => 'csrf-2' });

    await client.uploadDocument(new File(['%PDF-1.7'], 'sample.pdf', { type: 'application/pdf' }));

    const call = calls[0]!;
    expect(call.url).toBe('/api/v1/documents');
    expect(headersOf(call)).toEqual({ 'X-CSRF-Token': 'csrf-2' });
    expect(call.init.body).toBeInstanceOf(FormData);
    const form = call.init.body as FormData;
    expect((form.get('file') as File).name).toBe('sample.pdf');
  });

  it('sends an image crop on a non-streaming message', async () => {
    const { fetch, calls } = recordingFetch(() => jsonResponse(message));
    const client = new ApiClient({ fetch, readCookie: () => 'csrf-3' });

    await client.sendMessage('c1', '', 'img1');

    const call = calls[0]!;
    expect(call.url).toBe('/api/v1/conversations/c1/messages?stream=false');
    expect(JSON.parse(String(call.init.body))).toEqual({ content: '', imageId: 'img1' });
  });

  it('builds same-origin URLs for files and images', () => {
    const client = new ApiClient({ baseUrl: '/api/v1' });
    expect(client.documentFileUrl('a b')).toBe('/api/v1/documents/a%20b/file');
    expect(client.imageUrl('img-1')).toBe('/api/v1/images/img-1');
  });

  it('streams deltas across chunk boundaries and resolves the final message', async () => {
    const donePayload = JSON.stringify({ message });
    const text = `event: delta\ndata: {"text":"Hel"}\n\nevent: delta\ndata: {"text":"lo"}\n\nevent: done\ndata: ${donePayload}\n\n`;
    // Split in the middle of a JSON line to prove the buffer re-joins events.
    const splitAt = text.indexOf('"lo"') + 2;
    const { fetch, calls } = recordingFetch(() =>
      streamResponse([text.slice(0, splitAt), text.slice(splitAt)]),
    );
    const client = new ApiClient({ fetch, readCookie: () => 'csrf-4' });
    const deltas: string[] = [];

    await expect(client.streamMessage('c1', 'Hi', (delta) => deltas.push(delta))).resolves.toEqual(
      message,
    );

    expect(deltas).toEqual(['Hel', 'lo']);
    const call = calls[0]!;
    expect(call.url).toBe('/api/v1/conversations/c1/messages');
    expect(headersOf(call)).toEqual({
      'Content-Type': 'application/json',
      'X-CSRF-Token': 'csrf-4',
    });
    expect(JSON.parse(String(call.init.body))).toEqual({ content: 'Hi' });
  });

  it('passes an abort signal through to the streaming request', async () => {
    const { fetch, calls } = recordingFetch(() =>
      streamResponse([`event: done\ndata: ${JSON.stringify({ message })}\n\n`]),
    );
    const client = new ApiClient({ fetch });
    const controller = new AbortController();

    await client.streamMessage('c1', 'Hi', () => {}, controller.signal);

    expect(calls[0]!.init.signal).toBe(controller.signal);
  });

  it('streams a screenshot turn with its imageId', async () => {
    const { fetch, calls } = recordingFetch(() =>
      streamResponse([`event: done\ndata: ${JSON.stringify({ message })}\n\n`]),
    );
    const client = new ApiClient({ fetch });

    await client.streamMessage('c1', '', () => {}, undefined, 'img-1');

    expect(JSON.parse(String(calls[0]!.init.body))).toEqual({ content: '', imageId: 'img-1' });
  });

  it('surfaces an SSE error event as an ApiError', async () => {
    const payload = {
      event: 'error',
      data: { error: { code: 'quota_exceeded', message: 'Daily free limit reached.' } },
    };
    const { fetch } = recordingFetch(() =>
      streamResponse([`event: error\ndata: ${JSON.stringify(payload.data)}\n\n`]),
    );
    const client = new ApiClient({ fetch });

    await expect(client.streamMessage('c1', 'Hi', () => {})).rejects.toSatisfy(
      (error: unknown) =>
        error instanceof ApiError &&
        error.status === 502 &&
        error.code === 'quota_exceeded' &&
        error.message === 'Daily free limit reached.',
    );
  });

  it('rejects a stream that ends without a done event', async () => {
    const { fetch } = recordingFetch(() =>
      streamResponse(['event: delta\ndata: {"text":"Hi"}\n\n']),
    );
    const client = new ApiClient({ fetch });

    await expect(client.streamMessage('c1', 'Hi', () => {})).rejects.toSatisfy(
      (error: unknown) =>
        error instanceof ApiError &&
        error.status === 502 &&
        error.code === 'upstream_failed' &&
        error.message === 'The reply ended unexpectedly.',
    );
  });

  it('serializes conversation filters as query parameters', async () => {
    const { fetch, calls } = recordingFetch(() => jsonResponse({ items: [] }));
    const client = new ApiClient({ fetch });

    await client.listConversations({ documentId: 'd 1', status: 'draft' });

    expect(calls[0]!.url).toBe('/api/v1/conversations?documentId=d+1&status=draft');
  });
});
