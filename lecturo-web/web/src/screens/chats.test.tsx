import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { layoutStore } from '../core/layout';
import { jsonResponse, mockFetch, type RecordedRequest } from '../test/http';
import ChatsScreen from './chats';

const conversations = [
  {
    id: 'c1',
    title: 'Meditations notes',
    excerpt: 'The happiness of your life depends upon the quality of your thoughts.',
    documentTitle: 'Meditations',
    documentId: 'd1',
    provider: 'deepseek',
    isDraft: false,
    sentAt: '2026-12-28T01:00:00Z',
    createdAt: '2026-12-28T00:00:00Z',
    updatedAt: '2026-12-28T01:00:00Z',
  },
  {
    id: 'c2',
    title: 'Republic questions',
    excerpt: 'What is justice?',
    documentTitle: 'The Republic',
    documentId: 'd2',
    provider: 'openai',
    isDraft: false,
    sentAt: '2026-12-28T02:00:00Z',
    createdAt: '2026-12-28T00:00:00Z',
    updatedAt: '2026-12-28T02:00:00Z',
  },
];

function chatResponse(request: RecordedRequest): Response {
  if (request.url.startsWith('/api/v1/conversations?status=') && request.method === 'GET') {
    return jsonResponse({ items: conversations });
  }
  if (request.url === '/api/v1/prompts' && request.method === 'GET') {
    return jsonResponse({ items: [] });
  }
  if (request.url.startsWith('/api/v1/conversations/c') && request.method === 'GET') {
    const id = request.url.split('/').pop();
    const conversation = conversations.find((item) => item.id === id);
    return jsonResponse({ ...(conversation ?? conversations[0]), messages: [] });
  }
  if (request.url.startsWith('/api/v1/conversations/c') && request.method === 'DELETE') {
    return new Response(null, { status: 204 });
  }
  return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
}

function renderChats() {
  const Stub = createRoutesStub([{ path: '/chats', Component: ChatsScreen }]);
  return render(<Stub initialEntries={['/chats']} />);
}

describe('ChatsScreen', () => {
  it('opens a conversation from a real button with the keyboard', async () => {
    mockFetch(chatResponse);
    renderChats();
    const user = userEvent.setup();

    const open = await screen.findByRole('button', { name: 'Open Meditations notes' });
    expect(screen.getByRole('button', { name: 'Open Republic questions' })).toBeTruthy();
    open.focus();
    expect(document.activeElement).toBe(open);
    await user.keyboard('{Enter}');

    await waitFor(() => expect(open.getAttribute('aria-pressed')).toBe('true'));
  });

  it('does not auto-open a conversation on compact and opens one only on demand', async () => {
    mockFetch(chatResponse);
    act(() => layoutStore.setWidth(390));
    renderChats();
    const user = userEvent.setup();

    const open = await screen.findByRole('button', { name: 'Open Meditations notes' });
    expect(open.getAttribute('aria-pressed')).toBe('false');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.querySelector('.chats > .chats__panel')).toBeNull();

    await user.click(open);
    expect(await screen.findByRole('dialog')).toBeTruthy();
    expect(open.getAttribute('aria-pressed')).toBe('true');
    expect(document.querySelector('.chats > .chats__panel')).toBeNull();
  });

  it('uses a right-side dialog drawer on medium instead of a panel below the list', async () => {
    mockFetch(chatResponse);
    act(() => layoutStore.setWidth(800));
    renderChats();
    const user = userEvent.setup();

    const open = await screen.findByRole('button', { name: 'Open Meditations notes' });
    expect(open.getAttribute('aria-pressed')).toBe('false');
    expect(screen.queryByRole('dialog')).toBeNull();

    await user.click(open);
    const dialog = await screen.findByRole('dialog');
    expect(dialog.className).toContain('chats-chat-dialog--drawer');
    expect(document.querySelector('.chats > .chats__panel')).toBeNull();
    expect(document.querySelector('.chats__list')).not.toBeNull();
  });

  it('validates renames inline and shows server errors inside the dialog', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/conversations/c1' && request.method === 'PATCH') {
        return jsonResponse(
          { error: { code: 'conflict', message: 'That title is already taken.' } },
          409,
        );
      }
      return chatResponse(request);
    });
    renderChats();
    const user = userEvent.setup();

    await screen.findByRole('button', { name: 'Open Meditations notes' });
    await user.click(screen.getByRole('button', { name: 'Rename Meditations notes' }));

    const dialog = await screen.findByRole('dialog');
    const input = within(dialog).getByLabelText('Conversation title') as HTMLInputElement;
    const save = within(dialog).getByRole('button', { name: 'Save' }) as HTMLButtonElement;
    await user.clear(input);
    expect(save.disabled).toBe(true);
    expect(within(dialog).getByText('A title is required to save.')).toBeTruthy();

    await user.type(input, 'New title');
    expect(save.disabled).toBe(false);
    await user.click(save);

    expect(await within(dialog).findByRole('alert')).toHaveProperty(
      'textContent',
      'That title is already taken.',
    );
    expect(screen.getByRole('dialog')).toBeTruthy();
    const put = requests.find(
      (request) => request.url === '/api/v1/conversations/c1' && request.method === 'PATCH',
    );
    expect(JSON.parse(put!.body!)).toEqual({ title: 'New title' });
  });

  it('asks for confirmation and names rename and delete actions contextually', async () => {
    const { requests } = mockFetch(chatResponse);
    renderChats();
    const user = userEvent.setup();

    await screen.findByRole('button', { name: 'Open Meditations notes' });
    expect(screen.getByRole('button', { name: 'Rename Meditations notes' })).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Delete Meditations notes' }));

    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('Delete conversation?')).toBeTruthy();
    expect(within(dialog).getByText(/“Meditations notes”/)).toBeTruthy();
    expect(
      requests.some(
        (request) => request.url === '/api/v1/conversations/c1' && request.method === 'DELETE',
      ),
    ).toBe(false);

    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());

    await user.click(screen.getByRole('button', { name: 'Delete Meditations notes' }));
    const confirm = await screen.findByRole('dialog');
    await user.click(within(confirm).getByRole('button', { name: 'Delete conversation' }));

    await waitFor(() =>
      expect(
        requests.some(
          (request) => request.url === '/api/v1/conversations/c1' && request.method === 'DELETE',
        ),
      ).toBe(true),
    );
    await waitFor(() =>
      expect(screen.queryByRole('button', { name: 'Open Meditations notes' })).toBeNull(),
    );
  });
});
