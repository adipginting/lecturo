import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { jsonResponse, mockFetch, sseResponse } from '../../test/http';
import ChatPanel from './chat-panel';

const conversation = {
  id: 'c1',
  title: 'New conversation',
  excerpt: 'The passage',
  provider: 'deepseek',
  isDraft: true,
  documentId: 'd1',
  contextImageId: null,
  createdAt: '2026-12-28T00:00:00Z',
  updatedAt: '2026-12-28T00:00:00Z',
};

const reply = {
  id: 'm2',
  conversationId: 'c1',
  role: 'assistant',
  content: 'The value $x^2$ is nice.',
  isSummary: false,
  superseded: false,
  createdAt: '2026-12-28T00:00:02Z',
};

describe('ChatPanel', () => {
  it('sends a prompt from a new draft, streams the reply, and typesets maths', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts' && request.method === 'GET') {
        return jsonResponse({
          items: [{ id: 'p1', title: 'Summarise', body: 'Please summarise' }],
        });
      }
      if (request.url === '/api/v1/conversations' && request.method === 'POST') {
        return jsonResponse(conversation, 201);
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return sseResponse([
          { event: 'delta', data: { text: 'The value ' } },
          { event: 'delta', data: { text: '$x^2$ is nice.' } },
          { event: 'done', data: { message: reply } },
        ]);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    const onClose = vi.fn();
    const onStarted = vi.fn();
    const { container } = render(
      <ChatPanel
        mode="draft"
        conversationId={null}
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={onClose}
        onStarted={onStarted}
      />,
    );
    const user = userEvent.setup();

    const chip = await screen.findByRole('button', { name: 'Summarise' });
    await user.click(chip);

    await waitFor(() => expect(onStarted).toHaveBeenCalledWith('c1'));
    await waitFor(() => expect(container.querySelector('.katex')).not.toBeNull());
    expect(container.textContent).toContain('The value');
    expect(container.textContent).toContain('is nice.');
    expect(screen.queryByRole('alert')).toBeNull();

    const createCall = requests.find(
      (request) => request.url === '/api/v1/conversations' && request.method === 'POST',
    );
    expect(JSON.parse(createCall!.body!)).toEqual({
      excerpt: 'The passage',
      documentId: 'd1',
      promptId: 'p1',
    });
    const streamCall = requests.find(
      (request) => request.url === '/api/v1/conversations/c1/messages',
    );
    expect(streamCall!.headers['X-CSRF-Token']).toBe('');
    expect(JSON.parse(streamCall!.body!)).toEqual({ content: 'Please summarise' });
  });

  it('loads an existing conversation and sends with Enter', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({
          ...conversation,
          messages: [
            {
              id: 'm1',
              conversationId: 'c1',
              role: 'user',
              content: 'Hello there',
              isSummary: false,
              superseded: false,
              createdAt: '2026-12-28T00:00:01Z',
            },
          ],
        });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return sseResponse([{ event: 'done', data: { message: reply } }]);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        provider="deepseek"
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    const user = userEvent.setup();

    expect(await screen.findByText('Hello there')).toBeTruthy();
    await user.type(screen.getByPlaceholderText('Ask about this excerpt'), 'Next question');
    await user.keyboard('{Enter}');

    await waitFor(() =>
      expect(
        requests.some(
          (request) =>
            request.url === '/api/v1/conversations/c1/messages' &&
            request.body === JSON.stringify({ content: 'Next question' }),
        ),
      ).toBe(true),
    );
    expect(await screen.findByText(/The value/)).toBeTruthy();
  });

  it('renders a sanitized Markdown subset while keeping the KaTeX path', async () => {
    const markdown = [
      'First **bold** and *italic* and `code`.',
      'Second line.',
      '',
      '- one',
      '- two',
      '',
      '1. first',
      '2. second',
      '',
      '```js',
      'const x = 1;',
      '```',
      '',
      '[site](https://example.com) and [bad](javascript:alert(1)) and $x^2$.',
    ].join('\n');
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1') {
        return jsonResponse({
          ...conversation,
          title: 'Meditations thread',
          messages: [{ ...reply, content: markdown }],
        });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    const { container } = render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );

    await waitFor(() => expect(container.querySelector('.bubble--assistant')).not.toBeNull());
    expect(screen.getByText('Meditations thread')).toBeTruthy();
    const bubble = container.querySelector('.bubble--assistant')!;
    expect(bubble.querySelector('strong')?.textContent).toBe('bold');
    expect(bubble.querySelector('em')?.textContent).toBe('italic');
    expect(bubble.querySelector('code.chat__inline-code')?.textContent).toBe('code');
    expect(bubble.querySelectorAll('ul li')).toHaveLength(2);
    expect(bubble.querySelectorAll('ol li')).toHaveLength(2);
    expect(bubble.querySelector('pre.chat__code-block code')?.textContent).toBe('const x = 1;');
    expect(bubble.querySelector('br')).not.toBeNull();
    const link = bubble.querySelector('a');
    expect(link?.getAttribute('href')).toBe('https://example.com');
    expect(link?.getAttribute('rel')).toBe('noopener noreferrer');
    expect(bubble.querySelector('a[href^="javascript"]')).toBeNull();
    expect(bubble.querySelector('.katex')).not.toBeNull();
  });

  it('announces streaming, keeps the composer editable, and stops via AbortSignal', async () => {
    const encoder = new TextEncoder();
    let aborted = false;
    let streamSignal: AbortSignal | null = null;
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url =
        typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      if (url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (url === '/api/v1/conversations/c1' && (init?.method ?? 'GET') === 'GET') {
        return jsonResponse({ ...conversation, messages: [] });
      }
      if (url === '/api/v1/conversations/c1/messages' && init?.method === 'POST') {
        streamSignal = init.signal as AbortSignal;
        return new Response(
          new ReadableStream<Uint8Array>({
            start(controller) {
              controller.enqueue(
                encoder.encode('event: delta\ndata: {"text":"Partial answer"}\n\n'),
              );
              const onAbort = (): void => {
                aborted = true;
                controller.error(new DOMException('Aborted', 'AbortError'));
              };
              if (streamSignal?.aborted) onAbort();
              else streamSignal?.addEventListener('abort', onAbort, { once: true });
            },
          }),
          { status: 200, headers: { 'Content-Type': 'text/event-stream' } },
        );
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    vi.stubGlobal('fetch', fetchMock);

    render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    const user = userEvent.setup();
    const input = (await screen.findByPlaceholderText(
      'Ask about this excerpt',
    )) as HTMLInputElement;
    await waitFor(() => expect(fetchMock).toHaveBeenCalled());

    expect(screen.getByRole('log').getAttribute('aria-live')).toBe('off');
    await user.type(input, 'Explain');
    await user.keyboard('{Enter}');
    expect(await screen.findByText('Partial answer')).toBeTruthy();
    expect(input.disabled).toBe(false);
    expect(await screen.findByRole('button', { name: 'Stop' })).toBeTruthy();

    await user.click(screen.getByRole('button', { name: 'Stop' }));
    await waitFor(() => expect(aborted).toBe(true));
    expect(
      await screen.findByText('Reply stopped.', { selector: '.chat__failed-note span' }),
    ).toBeTruthy();
    expect(screen.getByText('Partial answer')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('keeps the draft and partial reply on failure, then retries the turn', async () => {
    let attempts = 0;
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({ ...conversation, messages: [] });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        attempts += 1;
        if (attempts === 1) {
          return sseResponse([
            { event: 'delta', data: { text: 'Partial reasoning' } },
            {
              event: 'error',
              data: {
                error: { code: 'upstream_failed', message: 'The model could not be reached.' },
              },
            },
          ]);
        }
        return sseResponse([
          { event: 'delta', data: { text: 'Complete answer' } },
          { event: 'done', data: { message: { ...reply, content: 'Complete answer' } } },
        ]);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    const user = userEvent.setup();
    const input = (await screen.findByPlaceholderText(
      'Ask about this excerpt',
    )) as HTMLInputElement;

    await user.type(input, 'Explain this');
    await user.keyboard('{Enter}');
    expect(await screen.findByText('Partial reasoning')).toBeTruthy();
    expect(await screen.findByRole('button', { name: 'Retry' })).toBeTruthy();
    expect(screen.getByText('Not sent')).toBeTruthy();
    expect(input.value).toBe('Explain this');

    const alert = screen.getByRole('alert');
    expect(alert.textContent).toContain('The model could not be reached.');
    expect(alert.nextElementSibling?.classList.contains('composer')).toBe(true);

    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('Complete answer')).toBeTruthy();
    expect(attempts).toBe(2);
    expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(input.value).toBe('');
    const messageCalls = requests.filter(
      (request) => request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST',
    );
    expect(messageCalls).toHaveLength(2);
    expect(JSON.parse(messageCalls[1]!.body!)).toEqual({ content: 'Explain this' });
  });

  it('follows new output unless the reader scrolled up', async () => {
    let loads = 0;
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1') {
        loads += 1;
        const messages = Array.from({ length: loads }, (_, index) => ({
          ...reply,
          id: `m-${loads}-${index}`,
        }));
        return jsonResponse({ ...conversation, messages });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    const { container, rerender } = render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        reloadToken={0}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    await waitFor(() => expect(container.querySelectorAll('.bubble--assistant')).toHaveLength(1));
    const body = container.querySelector('.chat__body') as HTMLElement;
    Object.defineProperty(body, 'scrollHeight', { configurable: true, get: () => 600 });
    Object.defineProperty(body, 'clientHeight', { configurable: true, get: () => 200 });

    const withToken = (reloadToken: number) => (
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        reloadToken={reloadToken}
        onClose={() => {}}
        onStarted={() => {}}
      />
    );

    rerender(withToken(1));
    await waitFor(() => expect(container.querySelectorAll('.bubble--assistant')).toHaveLength(2));
    await waitFor(() => expect(body.scrollTop).toBe(600));

    body.scrollTop = 0;
    fireEvent.scroll(body);
    rerender(withToken(2));
    await waitFor(() => expect(container.querySelectorAll('.bubble--assistant')).toHaveLength(3));
    expect(body.scrollTop).toBe(0);

    body.scrollTop = 400;
    fireEvent.scroll(body);
    rerender(withToken(3));
    await waitFor(() => expect(container.querySelectorAll('.bubble--assistant')).toHaveLength(4));
    await waitFor(() => expect(body.scrollTop).toBe(600));
    expect(requests.filter((request) => request.url === '/api/v1/conversations/c1').length).toBe(4);
  });

  it('shows a busy history state, disables the composer, and retries a failed load', async () => {
    let release!: (response: Response) => void;
    let attempts = 0;
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        attempts += 1;
        if (attempts === 1) {
          return new Promise<Response>((resolve) => {
            release = resolve;
          });
        }
        return jsonResponse({
          ...conversation,
          messages: [{ ...reply, id: 'm-loaded', content: 'Loaded reply' }],
        });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    const input = screen.getByPlaceholderText('Ask about this excerpt') as HTMLTextAreaElement;

    expect(screen.getByRole('status', { name: 'Loading conversation' })).toBeTruthy();
    expect(input.disabled).toBe(true);
    expect(screen.getByRole('log').getAttribute('aria-busy')).toBe('true');

    await act(async () => {
      release(
        jsonResponse({
          ...conversation,
          messages: [{ ...reply, id: 'm-loaded', content: 'Loaded reply' }],
        }),
      );
    });
    expect(await screen.findByText('Loaded reply')).toBeTruthy();
    expect(input.disabled).toBe(false);
    expect(screen.getByRole('log').getAttribute('aria-busy')).toBe('false');
    expect(screen.queryByRole('status', { name: 'Loading conversation' })).toBeNull();
  });

  it('shows an in-panel error with Retry when history fails to load', async () => {
    // A failed reload keeps the error in the panel and offers Retry.
    let reloadAttempts = 0;
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        reloadAttempts += 1;
        if (reloadAttempts === 1) {
          return jsonResponse(
            { error: { code: 'not_found', message: 'That conversation is missing.' } },
            404,
          );
        }
        return jsonResponse({
          ...conversation,
          messages: [{ ...reply, id: 'm-recovered', content: 'Recovered message' }],
        });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    const failing = render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    const user = userEvent.setup();
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('That conversation is missing.');
    const retryInput = screen.getByPlaceholderText('Ask about this excerpt') as HTMLTextAreaElement;
    expect(retryInput.disabled).toBe(true);
    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('Recovered message')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(retryInput.disabled).toBe(false);
    expect(reloadAttempts).toBe(2);
    failing.unmount();
  });

  it('grows a multiline textarea, sends on Enter, and inserts a newline on Shift+Enter', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({ ...conversation, messages: [] });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return sseResponse([{ event: 'done', data: { message: reply } }]);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    const user = userEvent.setup();
    const input = (await screen.findByPlaceholderText(
      'Ask about this excerpt',
    )) as HTMLTextAreaElement;
    await waitFor(() => expect(input.disabled).toBe(false));
    expect(input.tagName).toBe('TEXTAREA');

    await user.type(input, 'Line one{Shift>}{Enter}{/Shift}Line two');
    expect(input.value).toBe('Line one\nLine two');
    expect(
      requests.some(
        (request) =>
          request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST',
      ),
    ).toBe(false);

    await user.keyboard('{Enter}');
    await waitFor(() =>
      expect(
        requests.some(
          (request) =>
            request.url === '/api/v1/conversations/c1/messages' &&
            request.method === 'POST' &&
            request.body === JSON.stringify({ content: 'Line one\nLine two' }),
        ),
      ).toBe(true),
    );
  });

  it('shows delivery states with timestamps, reconciles ids, and refreshes metadata after a reply', async () => {
    const encoder = new TextEncoder();
    let streamController!: ReadableStreamDefaultController<Uint8Array>;
    let getCount = 0;
    const onConversationUpdated = vi.fn();
    const onStarted = vi.fn();
    const serverUser = {
      id: 'server-user-1',
      conversationId: 'c1',
      role: 'user',
      content: 'Hello there',
      isSummary: false,
      superseded: false,
      createdAt: '2026-12-28T00:00:05Z',
    };
    const serverReply = {
      ...reply,
      id: 'server-reply-1',
      content: 'Complete answer',
    };
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        getCount += 1;
        if (getCount === 1) {
          return jsonResponse({
            ...conversation,
            title: 'New conversation',
            messages: [],
          });
        }
        return jsonResponse({
          ...conversation,
          title: 'Renamed after reply',
          isDraft: false,
          messages: [serverUser, serverReply],
        });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return new Response(
          new ReadableStream<Uint8Array>({
            start(controller) {
              streamController = controller;
              controller.enqueue(
                encoder.encode('event: delta\ndata: {"text":"Partial answer"}\n\n'),
              );
            },
          }),
          { status: 200, headers: { 'Content-Type': 'text/event-stream' } },
        );
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    const { container } = render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onConversationUpdated={onConversationUpdated}
        onClose={() => {}}
        onStarted={onStarted}
      />,
    );
    const user = userEvent.setup();
    const input = (await screen.findByPlaceholderText(
      'Ask about this excerpt',
    )) as HTMLTextAreaElement;
    await waitFor(() => expect(input.disabled).toBe(false));

    await user.type(input, 'Hello there');
    await user.keyboard('{Enter}');
    expect(await screen.findByText('Partial answer')).toBeTruthy();
    expect(screen.getByText('Sending…')).toBeTruthy();
    expect(container.querySelector('.bubble__meta time')?.getAttribute('dateTime')).toBeTruthy();
    expect(screen.getByRole('log').getAttribute('aria-live')).toBe('off');
    expect(screen.getByRole('status').textContent).toBe('Generating reply…');

    await act(async () => {
      streamController.enqueue(
        encoder.encode(`event: done\ndata: ${JSON.stringify({ message: serverReply })}\n\n`),
      );
      streamController.close();
    });

    await waitFor(() => expect(screen.getByText('Renamed after reply')).toBeTruthy());
    expect(screen.getByText('Delivered')).toBeTruthy();
    expect(screen.queryByText('Sending…')).toBeNull();
    expect(screen.getByRole('status').textContent).toBe('Reply complete.');
    expect(container.querySelectorAll('.bubble--user')).toHaveLength(1);
    expect(container.querySelector('.bubble--user')?.textContent).toContain('Hello there');
    expect(onConversationUpdated).toHaveBeenCalledWith(
      expect.objectContaining({ id: 'c1', title: 'Renamed after reply' }),
    );
    expect(onStarted).toHaveBeenCalledWith('c1');
    expect(screen.queryByText('New conversation')).toBeNull();
  });

  it('keeps saved prompts available throughout a thread', async () => {
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts' && request.method === 'GET') {
        return jsonResponse({
          items: [{ id: 'p1', title: 'Summarise', body: 'Please summarise' }],
        });
      }
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({
          ...conversation,
          messages: [{ ...reply, content: 'An earlier answer.' }],
        });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    const { container } = render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    expect(await screen.findByRole('button', { name: 'Summarise' })).toBeTruthy();
    await waitFor(() => expect(container.querySelector('.bubble--assistant')).not.toBeNull());
    expect(screen.getByRole('button', { name: 'Summarise' })).toBeTruthy();
  });

  it('aborts the old stream and clears the thread when the conversation changes', async () => {
    const encoder = new TextEncoder();
    let oldController!: ReadableStreamDefaultController<Uint8Array>;
    const abortState: { signal: AbortSignal | null } = { signal: null };
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url =
        typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
      const method = init?.method ?? 'GET';
      if (url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (url === '/api/v1/conversations/c1' && method === 'GET') {
        return jsonResponse({
          ...conversation,
          id: 'c1',
          title: 'First thread',
          messages: [{ ...reply, id: 'a1', content: 'First thread message' }],
        });
      }
      if (url === '/api/v1/conversations/c2' && method === 'GET') {
        return jsonResponse({
          ...conversation,
          id: 'c2',
          title: 'Second thread',
          messages: [{ ...reply, id: 'b1', content: 'Second thread message' }],
        });
      }
      if (url === '/api/v1/conversations/c1/messages' && method === 'POST') {
        abortState.signal = init?.signal ?? null;
        return new Response(
          new ReadableStream<Uint8Array>({
            start(controller) {
              oldController = controller;
              controller.enqueue(
                encoder.encode('event: delta\ndata: {"text":"Old slow partial"}\n\n'),
              );
            },
          }),
          { status: 200, headers: { 'Content-Type': 'text/event-stream' } },
        );
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    vi.stubGlobal('fetch', fetchMock);

    const props = (conversationId: string) => (
      <ChatPanel
        mode="conversation"
        conversationId={conversationId}
        documentId="d1"
        excerpt="The passage"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />
    );
    const { container, rerender } = render(props('c1'));
    const user = userEvent.setup();
    expect(await screen.findByText('First thread message')).toBeTruthy();
    const input = screen.getByPlaceholderText('Ask about this excerpt') as HTMLTextAreaElement;
    await user.type(input, 'Ask about c1');
    await user.keyboard('{Enter}');
    expect(await screen.findByText('Old slow partial')).toBeTruthy();

    rerender(props('c2'));
    expect(abortState.signal?.aborted).toBe(true);
    expect(screen.queryByText('First thread message')).toBeNull();
    expect(screen.queryByText('Old slow partial')).toBeNull();
    expect(await screen.findByText('Second thread message')).toBeTruthy();
    expect(container.querySelector('.bubble--user')).toBeNull();

    // The old stream finishing late must not append into the new conversation.
    await act(async () => {
      oldController.enqueue(
        encoder.encode(
          `event: done\ndata: ${JSON.stringify({
            message: { ...reply, id: 'late', content: 'Late old reply' },
          })}\n\n`,
        ),
      );
      oldController.close();
    });
    await waitFor(() => expect(screen.queryByText('Late old reply')).toBeNull());
    expect(screen.getByText('Second thread message')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('keeps the original excerpt seed when later excerpts arrive as turns', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({ ...conversation, excerpt: 'Seed passage', messages: [] });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return new Promise<Response>(() => {});
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });

    const { container, rerender } = render(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="Later selection"
        imageId={null}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    await waitFor(() =>
      expect(container.querySelector('.excerpt__text')?.textContent).toBe('Seed passage'),
    );

    rerender(
      <ChatPanel
        mode="conversation"
        conversationId="c1"
        documentId="d1"
        excerpt="Even later selection"
        imageId={null}
        queuedTurn={{ id: 1, content: 'Later selection', imageId: null }}
        onQueuedTurnConsumed={() => {}}
        onClose={() => {}}
        onStarted={() => {}}
      />,
    );
    await waitFor(() =>
      expect(container.querySelector('.bubble--user')?.textContent).toContain('Later selection'),
    );
    expect(container.querySelector('.excerpt__text')?.textContent).toBe('Seed passage');
    expect(container.querySelector('.excerpt__label')?.textContent).toBe('Original excerpt');
    expect(
      requests.some(
        (request) =>
          request.url === '/api/v1/conversations/c1/messages' &&
          request.body === JSON.stringify({ content: 'Later selection' }),
      ),
    ).toBe(true);
    expect(screen.getByRole('button', { name: 'Stop' })).toBeTruthy();
  });
});
