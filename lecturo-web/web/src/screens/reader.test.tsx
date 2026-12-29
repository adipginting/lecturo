import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub, useLocation } from 'react-router';
import { describe, expect, it, vi } from 'vitest';
import { jsonResponse, mockFetch, sseResponse } from '../test/http';
import ReaderScreen, {
  EPUB_PARCHMENT_THEME,
  excerptFromText,
  flattenTocEntries,
  latestConversationId,
  pdfFitScale,
  readWarmPagesPreference,
  selectionPillPosition,
  writeWarmPagesPreference,
} from './reader';

const pdfMock = vi.hoisted(() => {
  const page = {
    getViewport: ({ scale }: { scale: number }) => ({
      width: 612 * scale,
      height: 792 * scale,
      scale,
      rotation: 0,
    }),
    render: () => ({ promise: Promise.resolve() }),
    streamTextContent: () => ({}),
  };
  const document = {
    numPages: 2,
    getPage: async () => page,
  };
  return {
    page,
    document,
    getDocument: vi.fn(() => ({
      promise: Promise.resolve(document),
      destroy: async () => {},
    })),
  };
});

vi.mock('pdfjs-dist', () => ({
  GlobalWorkerOptions: { workerSrc: '' },
  getDocument: pdfMock.getDocument,
  TextLayer: class {
    async render(): Promise<void> {}
  },
}));

const conversation = {
  id: 'c1',
  title: 'Meditations thread',
  excerpt: 'The passage',
  provider: 'deepseek',
  isDraft: true,
  documentId: null,
  contextImageId: null,
  createdAt: '2026-12-28T00:00:00Z',
  updatedAt: '2026-12-28T00:00:00Z',
};

const reply = {
  id: 'm2',
  conversationId: 'c1',
  role: 'assistant',
  content: 'First reply.',
  isSummary: false,
  superseded: false,
  createdAt: '2026-12-28T00:00:02Z',
};

const pdfDocument = {
  id: 'd1',
  title: 'A Field Guide',
  format: 'pdf',
  locator: null,
  createdAt: '2026-12-28T00:00:00Z',
  updatedAt: '2026-12-28T00:00:00Z',
};

function LocationProbe() {
  const location = useLocation();
  return <div data-testid="location">{location.search}</div>;
}

function renderReader(entry = '/reader') {
  const Stub = createRoutesStub([
    {
      path: '/reader',
      Component: () => (
        <>
          <ReaderScreen />
          <LocationProbe />
        </>
      ),
    },
    {
      path: '/reader/:id',
      Component: () => (
        <>
          <ReaderScreen />
          <LocationProbe />
        </>
      ),
    },
    { path: '/library', Component: () => <div>Library route</div> },
  ]);
  return render(<Stub initialEntries={[entry]} />);
}

function selectNode(
  node: HTMLElement,
  dispatch: 'pointer' | 'selectionchange' = 'selectionchange',
) {
  const range = document.createRange();
  range.selectNodeContents(node);
  const selection = window.getSelection();
  if (!selection) throw new Error('No selection available.');
  selection.removeAllRanges();
  selection.addRange(range);
  if (dispatch === 'pointer') fireEvent.pointerUp(node);
  else fireEvent(document, new Event('selectionchange'));
  return selection.toString().trim();
}

function selectionPill(): HTMLElement {
  const pill = document.querySelector<HTMLElement>('.selection-action');
  if (!pill) throw new Error('Selection pill did not open.');
  return pill;
}

async function openReaderMenu(user: ReturnType<typeof userEvent.setup>): Promise<void> {
  await user.click(screen.getByRole('button', { name: 'More reader actions' }));
}

describe('ReaderScreen', () => {
  it('shows clearly labelled sample reading, one Ask AI, and why crop is unavailable', async () => {
    renderReader();
    const user = userEvent.setup();

    expect(screen.getByRole('heading', { level: 1, name: 'Sample reading' })).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Book II' })).toBeTruthy();
    expect(screen.getByText(/Sample text/)).toBeTruthy();
    expect(screen.getByText(/Begin the morning by saying to thyself/)).toBeTruthy();
    const askAi = screen.getByRole('button', { name: 'Ask AI' }) as HTMLButtonElement;
    expect(askAi.disabled).toBe(false);
    expect(askAi.getAttribute('aria-describedby')).toBe('reader-ask-hint');
    expect(screen.getByText(/Select text for a precise excerpt/)).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Contents' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Ask about this page' })).toBeNull();

    await openReaderMenu(user);
    await user.click(screen.getByRole('menuitem', { name: 'Screenshot a passage' }));
    const notice = screen.getByRole('status');
    expect(notice.textContent).toContain('Screenshots are available for PDFs for now.');
  });

  it('opens the contents from the toolbar, marks the current chapter, and filters it', async () => {
    renderReader();
    const user = userEvent.setup();

    await user.click(screen.getByRole('button', { name: 'Contents' }));
    const dialog = await screen.findByRole('dialog');
    const current = within(dialog).getByRole('button', { name: 'Book II' });
    expect(current.getAttribute('aria-current')).toBe('true');
    expect(
      within(dialog).getByRole('button', { name: 'Book I' }).getAttribute('aria-current'),
    ).toBe(null);
    expect(screen.queryByRole('log')).toBeNull();

    await user.type(within(dialog).getByLabelText('Filter contents'), 'IV');
    expect(within(dialog).queryByRole('button', { name: 'Book I' })).toBeNull();
    expect(within(dialog).getByRole('button', { name: 'Book IV' })).toBeTruthy();
  });

  it('opens the contents dialog in the compact window class', async () => {
    const { layoutStore } = await import('../core/layout');
    layoutStore.setWidth(390);
    renderReader();
    const user = userEvent.setup();

    await user.click(await screen.findByRole('button', { name: 'Contents' }));
    expect(await screen.findByRole('dialog')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Book I' })).toBeTruthy();
  });

  it('captures keyboard selections, preserves them on focus loss, and asks with them', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations' && request.method === 'POST') {
        return jsonResponse(conversation, 201);
      }
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({ ...conversation, messages: [] });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader();
    const user = userEvent.setup();
    const paragraph = screen.getByText(/To act against one another/);
    const selected = paragraph.textContent!.trim();

    selectNode(paragraph, 'selectionchange');
    const pill = selectionPill();
    expect(within(pill).getByRole('button', { name: 'Ask AI' })).toBeTruthy();
    expect(screen.getByText(/Selection ready/)).toBeTruthy();

    // Collapsing the native selection (for example by moving focus) must not
    // discard the captured passage.
    window.getSelection()?.removeAllRanges();
    fireEvent(document, new Event('selectionchange'));
    expect(selectionPill()).toBeTruthy();

    await user.click(within(selectionPill()).getByRole('button', { name: 'Ask AI' }));
    await waitFor(() =>
      expect(
        requests.filter(
          (request) => request.url === '/api/v1/conversations' && request.method === 'POST',
        ),
      ).toHaveLength(1),
    );
    const create = requests.find(
      (request) => request.url === '/api/v1/conversations' && request.method === 'POST',
    );
    expect(JSON.parse(create!.body!)).toEqual({
      excerpt: selected,
      documentId: null,
      locator: 'Book II',
    });
    expect(await screen.findByText('Meditations thread')).toBeTruthy();
    expect(document.querySelector('.selection-action')).toBeNull();
    expect(screen.queryByText(/Selection ready/)).toBeNull();
  });

  it('offers an always-available Ask about this page fallback from the page text', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader();
    const user = userEvent.setup();

    await user.click(screen.getByRole('button', { name: 'Ask AI' }));
    expect(await screen.findByRole('log')).toBeTruthy();
    await waitFor(() =>
      expect(document.querySelector('.excerpt__text')?.textContent).toContain(
        'Begin the morning by saying to thyself',
      ),
    );
    expect(requests.some((request) => request.url === '/api/v1/conversations')).toBe(false);
  });

  it('keeps one thread when a chat started from the panel is followed by a selection', async () => {
    let creates = 0;
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations' && request.method === 'POST') {
        creates += 1;
        return jsonResponse(conversation, 201);
      }
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({ ...conversation, messages: [] });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return sseResponse([
          { event: 'delta', data: { text: 'First reply.' } },
          { event: 'done', data: { message: reply } },
        ]);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader();
    const user = userEvent.setup();

    await openReaderMenu(user);
    await user.click(screen.getByRole('menuitem', { name: 'Chat' }));
    const composer = await screen.findByPlaceholderText('Ask about this page');
    await user.type(composer, 'What is this page about?');
    await user.keyboard('{Enter}');
    expect(await screen.findByText('First reply.')).toBeTruthy();
    expect(await screen.findByText('Meditations thread')).toBeTruthy();

    const paragraph = screen.getByText(/Whatever this is that I am/);
    const selected = selectNode(paragraph, 'selectionchange');
    await user.click(within(selectionPill()).getByRole('button', { name: 'Ask AI' }));

    await waitFor(() =>
      expect(
        requests.filter(
          (request) =>
            request.url === '/api/v1/conversations/c1/messages' &&
            request.method === 'POST' &&
            request.body !== undefined &&
            JSON.parse(request.body)['content'] === selected,
        ),
      ).toHaveLength(1),
    );
    expect(creates).toBe(1);
    expect(requests.some((request) => request.url.includes('messages?stream=false'))).toBe(false);
    expect(screen.queryByRole('button', { name: 'Dismiss' })).toBeNull();
    const excerpt = document.querySelector('.excerpt');
    expect(excerpt?.textContent).toContain('Original excerpt');
    expect(excerpt?.textContent).toContain('The passage');
    expect(excerpt?.textContent).not.toContain(selected);
    expect(screen.getByText('Meditations thread')).toBeTruthy();
  });

  it('opens the chat immediately and streams a selection appended to an open conversation', async () => {
    const encoder = new TextEncoder();
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({ ...conversation, messages: [] });
      }
      if (request.url === '/api/v1/conversations/c1/messages' && request.method === 'POST') {
        return new Response(
          new ReadableStream<Uint8Array>({
            start(controller) {
              controller.enqueue(
                encoder.encode('event: delta\ndata: {"text":"Working on it"}\n\n'),
              );
            },
          }),
          { status: 200, headers: { 'Content-Type': 'text/event-stream' } },
        );
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader('/reader?conversation=c1');
    const user = userEvent.setup();

    const paragraph = screen.getByText(/To act against one another/);
    const selected = selectNode(paragraph, 'selectionchange');
    await user.click(within(selectionPill()).getByRole('button', { name: 'Ask AI' }));

    expect(await screen.findByRole('button', { name: 'Stop' })).toBeTruthy();
    await waitFor(() =>
      expect(
        requests.some(
          (request) =>
            request.url === '/api/v1/conversations/c1/messages' &&
            request.method === 'POST' &&
            request.body !== undefined &&
            JSON.parse(request.body)['content'] === selected,
        ),
      ).toBe(true),
    );
    await waitFor(() =>
      expect(document.querySelector('.bubble--user')?.textContent).toContain(selected),
    );
    expect(screen.getByText('Working on it')).toBeTruthy();
    await waitFor(() =>
      expect(screen.getByTestId('location').textContent).toContain('chat=conversation'),
    );
    expect(screen.getByTestId('location').textContent).toContain('conversation=c1');
    expect(document.querySelector('.selection-action')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('preserves the selection when starting a chat fails', async () => {
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations' && request.method === 'POST') {
        return jsonResponse(
          { error: { code: 'provider_unavailable', message: 'Provider not ready.' } },
          503,
        );
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader();
    const user = userEvent.setup();
    const paragraph = screen.getByText(/To act against one another/);
    selectNode(paragraph, 'selectionchange');

    await user.click(within(selectionPill()).getByRole('button', { name: 'Ask AI' }));
    expect((await screen.findByRole('alert')).textContent).toContain('Could not start a chat.');
    expect(selectionPill()).toBeTruthy();
    expect(screen.getByText(/Selection ready/)).toBeTruthy();
  });

  it('dismisses the selection pill when the page scrolls away from it', () => {
    renderReader();
    const paragraph = screen.getByText(/To act against one another/);
    selectNode(paragraph, 'selectionchange');
    expect(selectionPill()).toBeTruthy();
    const scroll = document.querySelector('.reader__scroll') as HTMLElement;
    fireEvent.scroll(scroll);
    expect(document.querySelector('.selection-action')).toBeNull();
  });

  it('shows a loading skeleton and an alert with Retry on document failure, never sample text', async () => {
    const resolvers: ((response: Response) => void)[] = [];
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations?documentId=d1') {
        return jsonResponse({ items: [] });
      }
      if (request.url === '/api/v1/documents/d1') {
        return new Promise<Response>((resolve) => resolvers.push(resolve));
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader('/reader/d1');
    const user = userEvent.setup();

    expect(
      await screen.findByRole('heading', { level: 1, name: 'Opening document…' }),
    ).toBeTruthy();
    expect(screen.getByRole('status', { name: 'Opening document' })).toBeTruthy();
    expect(screen.queryByText(/Begin the morning/)).toBeNull();
    expect(screen.queryByText('marcus-aurelius_meditations_george-long')).toBeNull();
    await waitFor(() => expect(resolvers.length).toBe(1));

    await act(async () => {
      resolvers[0]!(
        jsonResponse({ error: { code: 'not_found', message: 'That document is gone.' } }, 404),
      );
    });
    const alert = await screen.findByRole('alert');
    expect(alert.textContent).toContain('That document is gone.');
    expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();
    expect(screen.getByRole('heading', { level: 1, name: 'Document unavailable' })).toBeTruthy();
    expect(screen.queryByText(/Begin the morning/)).toBeNull();

    await user.click(screen.getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(resolvers.length).toBe(2));
    expect(screen.getByRole('status', { name: 'Opening document' })).toBeTruthy();
    await act(async () => {
      resolvers[1]!(jsonResponse({ error: { code: 'not_found', message: 'Still gone.' } }, 404));
    });
    expect((await screen.findByRole('alert')).textContent).toContain('Still gone.');
    expect(requests.filter((request) => request.url === '/api/v1/documents/d1')).toHaveLength(2);
  });

  it('restores the document conversation from listConversations and keeps it in the URL', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations?documentId=d1') {
        return jsonResponse({
          items: [{ ...conversation, documentId: 'd1', title: 'Meditations thread' }],
        });
      }
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({
          ...conversation,
          documentId: 'd1',
          title: 'Meditations thread',
          messages: [
            {
              id: 'm1',
              conversationId: 'c1',
              role: 'user',
              content: 'Earlier question',
              isSummary: false,
              superseded: false,
              createdAt: '2026-12-28T00:00:01Z',
            },
          ],
        });
      }
      if (request.url === '/api/v1/documents/d1') {
        return jsonResponse({ error: { code: 'not_found', message: 'Gone.' } }, 404);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    const first = renderReader('/reader/d1?chat=conversation');

    expect(await screen.findByText('Earlier question')).toBeTruthy();
    expect(screen.getByText('Meditations thread')).toBeTruthy();
    expect(requests.some((request) => request.url === '/api/v1/conversations?documentId=d1')).toBe(
      true,
    );
    await waitFor(() =>
      expect(screen.getByTestId('location').textContent).toContain('conversation=c1'),
    );
    expect(screen.getByTestId('location').textContent).toContain('chat=conversation');

    // Refresh/re-entry: the URL alone is enough to restore the same thread.
    first.unmount();
    const before = requests.filter(
      (request) => request.url === '/api/v1/conversations/c1' && request.method === 'GET',
    ).length;
    renderReader('/reader/d1?chat=conversation&conversation=c1');
    expect(await screen.findByText('Earlier question')).toBeTruthy();
    expect(
      requests.filter(
        (request) => request.url === '/api/v1/conversations/c1' && request.method === 'GET',
      ).length,
    ).toBeGreaterThan(before);
  });

  it('opens the restored conversation from the overflow menu when the chat starts closed', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations?documentId=d1') {
        return jsonResponse({ items: [{ ...conversation, documentId: 'd1' }] });
      }
      if (request.url === '/api/v1/conversations/c1' && request.method === 'GET') {
        return jsonResponse({
          ...conversation,
          documentId: 'd1',
          messages: [
            {
              id: 'm1',
              conversationId: 'c1',
              role: 'user',
              content: 'Saved thread message',
              isSummary: false,
              superseded: false,
              createdAt: '2026-12-28T00:00:01Z',
            },
          ],
        });
      }
      if (request.url === '/api/v1/documents/d1') {
        return jsonResponse({ error: { code: 'not_found', message: 'Gone.' } }, 404);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderReader('/reader/d1');
    const user = userEvent.setup();
    await waitFor(() =>
      expect(screen.getByTestId('location').textContent).toContain('conversation=c1'),
    );
    expect(screen.queryByRole('log')).toBeNull();

    await openReaderMenu(user);
    await user.click(screen.getByRole('menuitem', { name: 'Open conversation' }));
    expect(await screen.findByText('Saved thread message')).toBeTruthy();
    await waitFor(() =>
      expect(screen.getByTestId('location').textContent).toContain('chat=conversation'),
    );
    expect(requests.some((request) => request.url === '/api/v1/conversations/c1')).toBe(true);
  });

  it('fits PDF pages to the container width, reflows on resize, and persists warm pages', async () => {
    const widthSpy = vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(400);
    const canvasSpy = vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
    mockFetch((request) => {
      if (request.url === '/api/v1/prompts') return jsonResponse({ items: [] });
      if (request.url === '/api/v1/conversations?documentId=d1') {
        return jsonResponse({ items: [] });
      }
      if (request.url === '/api/v1/documents/d1' && request.method === 'GET') {
        return jsonResponse(pdfDocument);
      }
      if (request.url === '/api/v1/documents/d1/file') {
        return new Response(new ArrayBuffer(8), { status: 200 });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    try {
      renderReader('/reader/d1');
      const user = userEvent.setup();
      await waitFor(() => expect(document.querySelectorAll('.pdf-page')).toHaveLength(2));
      const firstPage = document.querySelector<HTMLElement>('.pdf-page')!;
      const fittedWidth = Number.parseFloat(firstPage.style.width);
      expect(fittedWidth).toBeLessThanOrEqual(400);
      expect(fittedWidth).toBeGreaterThan(0);
      expect(screen.getByRole('heading', { level: 1, name: 'A Field Guide' })).toBeTruthy();

      // Warm pages are the default and can be turned off (persisted) in overflow.
      const scroll = document.querySelector('.reader__scroll')!;
      expect(scroll.classList.contains('reader__scroll--warm')).toBe(true);
      await openReaderMenu(user);
      const warmToggle = screen.getByRole('menuitemcheckbox', { name: 'Warm pages' });
      expect(warmToggle.getAttribute('aria-checked')).toBe('true');
      await user.click(warmToggle);
      expect(warmToggle.getAttribute('aria-checked')).toBe('false');
      expect(scroll.classList.contains('reader__scroll--warm')).toBe(false);
      expect(localStorage.getItem('lecturo.reader.warmPages')).toBe('false');

      // Resize re-lays the pages out to the new usable width.
      widthSpy.mockReturnValue(300);
      fireEvent(window, new Event('resize'));
      await waitFor(() =>
        expect(Number.parseFloat(firstPage.style.width)).toBeLessThanOrEqual(300),
      );
      expect(Number.parseFloat(firstPage.style.width)).toBeLessThan(fittedWidth);

      await user.click(screen.getByRole('menuitem', { name: 'Screenshot a passage' }));
      const cropBar = screen.getByRole('group', { name: 'Screenshot capture' });
      const captureSelection = within(cropBar).getByRole('button', {
        name: 'Capture selection',
      }) as HTMLButtonElement;
      expect(captureSelection.disabled).toBe(true);
      const wholePage = within(cropBar).getByRole('button', { name: 'Capture whole page' });
      expect(document.activeElement).toBe(wholePage);
      const overlay = screen.getByRole('group', { name: 'Crop area' });
      expect(overlay.getAttribute('tabindex')).toBe('0');
      fireEvent.keyDown(overlay, { key: 'Escape' });
      expect(screen.queryByRole('group', { name: 'Screenshot capture' })).toBeNull();
    } finally {
      widthSpy.mockRestore();
      canvasSpy.mockRestore();
    }
  });

  it('positions the selection pill from the selection rect within the viewport', () => {
    const rect = { left: 390, top: 200, right: 410, bottom: 220, width: 20, height: 20 };
    expect(selectionPillPosition(rect, { width: 800, height: 600 })).toEqual({
      left: 400,
      top: 130,
    });

    const leftEdge = selectionPillPosition(
      { ...rect, left: 0, right: 10, width: 10 },
      { width: 800, height: 600 },
    );
    expect(leftEdge.left).toBe(118);

    const rightEdge = selectionPillPosition(
      { ...rect, left: 790, right: 800, width: 10 },
      { width: 800, height: 600 },
    );
    expect(rightEdge.left).toBe(682);

    const nearTop = selectionPillPosition(
      { ...rect, top: 10, bottom: 30, height: 20 },
      { width: 800, height: 600 },
    );
    expect(nearTop.top).toBe(42);

    const nearBottom = selectionPillPosition(
      { ...rect, top: 590, bottom: 600, height: 10 },
      { width: 800, height: 100 },
    );
    expect(nearBottom.top).toBe(34);

    expect(selectionPillPosition(null, { width: 800, height: 600 })).toEqual({
      left: 400,
      top: 72,
    });
  });

  it('builds compact excerpts, fits PDFs, flattens TOC depth, and persists warm pages', () => {
    expect(excerptFromText('  a   b \n\n\n\n c  ')).toBe('a b\n\nc');
    expect(excerptFromText('abcdef', 3)).toBe('abc…');
    expect(EPUB_PARCHMENT_THEME.body['background-color']).toBe('#f4e8cf');
    expect(EPUB_PARCHMENT_THEME.body.color).toBe('#2a1b12');

    expect(pdfFitScale(360, 612)).toBeCloseTo(0.588, 2);
    expect(pdfFitScale(1200, 612)).toBe(1.4);
    expect(pdfFitScale(0, 612)).toBe(1.4);
    expect(pdfFitScale(360, 0)).toBe(1.4);

    expect(
      flattenTocEntries([
        {
          label: 'Part I',
          href: 'p1',
          subitems: [
            {
              label: 'Chapter 1',
              href: 'c1',
              subitems: [{ label: 'Section 1.1', href: 's1' }],
            },
          ],
        },
        { label: 'Part II', href: 'p2' },
      ]),
    ).toEqual([
      { label: 'Part I', href: 'p1', depth: 0 },
      { label: 'Chapter 1', href: 'c1', depth: 1 },
      { label: 'Section 1.1', href: 's1', depth: 2 },
      { label: 'Part II', href: 'p2', depth: 0 },
    ]);

    expect(
      latestConversationId([
        { id: 'old', updatedAt: '2026-12-28T00:00:00Z' },
        { id: 'new', updatedAt: '2026-12-29T00:00:00Z' },
      ]),
    ).toBe('new');
    expect(latestConversationId([])).toBe(null);

    expect(readWarmPagesPreference()).toBe(true);
    writeWarmPagesPreference(false);
    expect(readWarmPagesPreference()).toBe(false);
  });
});
