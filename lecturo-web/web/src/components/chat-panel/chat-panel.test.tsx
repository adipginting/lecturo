import { render, screen, waitFor } from '@testing-library/react';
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
});
