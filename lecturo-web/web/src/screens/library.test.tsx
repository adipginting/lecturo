import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { layoutStore } from '../core/layout';
import { jsonResponse, mockFetch } from '../test/http';
import LibraryScreen from './library';

const documents = [
  {
    id: 'd1',
    title: 'Meditations',
    format: 'epub',
    locator: 'epubcfi(/6/4[chap01]!/4/2/2/1:0)',
    source: 'calibre',
    createdAt: '2026-12-28T00:00:00Z',
    updatedAt: '2026-12-28T00:00:00Z',
  },
  {
    id: 'd2',
    title: 'The Republic',
    format: 'pdf',
    locator: '15',
    createdAt: '2026-12-28T00:00:00Z',
    updatedAt: '2026-12-28T00:00:00Z',
  },
];

function renderLibrary() {
  const Stub = createRoutesStub([
    { path: '/library', Component: LibraryScreen },
    { path: '/reader/:id', Component: () => <div>Reader route</div> },
    { path: '/settings', Component: () => <div>Settings route</div> },
  ]);
  return render(<Stub initialEntries={['/library']} />);
}

function notFound(request: { url: string }) {
  return jsonResponse({ error: { code: 'not_found', message: `Not found: ${request.url}` } }, 404);
}

describe('LibraryScreen', () => {
  it('lists documents, shows metadata, and opens one with a real link', async () => {
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: documents });
      }
      return notFound(request);
    });
    renderLibrary();
    const user = userEvent.setup();

    expect(await screen.findByText('Meditations')).toBeTruthy();
    expect(screen.getByText('The Republic')).toBeTruthy();
    expect(screen.getByText('EPUB · calibre')).toBeTruthy();
    expect(screen.getByText('PDF · p. 15')).toBeTruthy();
    expect(screen.queryByText(/epubcfi/i)).toBeNull();

    const link = screen.getByRole('link', { name: 'Open The Republic' });
    expect(link.getAttribute('href')).toBe('/reader/d2');
    link.focus();
    expect(document.activeElement).toBe(link);
    await user.click(link);
    await waitFor(() => expect(screen.getByText('Reader route')).toBeTruthy());
  });

  it('shows a loading skeleton instead of the empty state while the first load is pending', async () => {
    let resolveLoad: ((response: Response) => void) | null = null;
    mockFetch(
      () =>
        new Promise<Response>((resolve) => {
          resolveLoad = resolve;
        }),
    );
    renderLibrary();

    expect(screen.getByRole('status').textContent).toContain('Loading library…');
    expect(screen.queryByText('No documents yet')).toBeNull();

    await act(async () => {
      resolveLoad!(jsonResponse({ items: [] }));
    });
    expect(await screen.findByText('No documents yet')).toBeTruthy();
  });

  it('shows an error state distinct from the empty state and retries', async () => {
    let fail = true;
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        if (fail) {
          return jsonResponse(
            { error: { code: 'internal_error', message: 'Library unavailable.' } },
            500,
          );
        }
        return jsonResponse({ items: documents });
      }
      return notFound(request);
    });
    renderLibrary();
    const user = userEvent.setup();

    expect(await screen.findByText('Could not load your library')).toBeTruthy();
    expect(screen.getByText('Library unavailable.')).toBeTruthy();
    expect(screen.queryByText('No documents yet')).toBeNull();

    fail = false;
    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('Meditations')).toBeTruthy();
    expect(screen.queryByText('Could not load your library')).toBeNull();
  });

  it('marks refresh busy and disables the control until it finishes', async () => {
    let listCalls = 0;
    let resolveRefresh: ((response: Response) => void) | null = null;
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        listCalls += 1;
        if (listCalls === 1) return jsonResponse({ items: documents });
        return new Promise<Response>((resolve) => {
          resolveRefresh = resolve;
        });
      }
      return notFound(request);
    });
    renderLibrary();
    const user = userEvent.setup();

    await screen.findByText('Meditations');
    const refresh = screen.getByRole('button', { name: 'Refresh' });
    await user.click(refresh);

    expect(await screen.findByText('Refreshing library…')).toBeTruthy();
    expect(refresh).toHaveProperty('disabled', true);
    expect(refresh.getAttribute('aria-busy')).toBe('true');

    await act(async () => {
      resolveRefresh!(jsonResponse({ items: documents }));
    });
    await waitFor(() => expect(screen.queryByText('Refreshing library…')).toBeNull());
    expect(refresh).toHaveProperty('disabled', false);
  });

  it('asks for confirmation, supports cancel, and deletes with a contextual name', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: documents });
      }
      if (request.url === '/api/v1/documents/d1' && request.method === 'DELETE') {
        return new Response(null, { status: 204 });
      }
      return notFound(request);
    });
    renderLibrary();
    const user = userEvent.setup();

    await screen.findByText('Meditations');
    await user.click(screen.getByRole('button', { name: 'Delete Meditations' }));

    const dialog = await screen.findByRole('dialog');
    expect(within(dialog).getByText('Delete document?')).toBeTruthy();
    expect(within(dialog).getByText(/“Meditations”/)).toBeTruthy();
    expect(
      requests.some(
        (request) => request.url === '/api/v1/documents/d1' && request.method === 'DELETE',
      ),
    ).toBe(false);

    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(
      requests.some(
        (request) => request.url === '/api/v1/documents/d1' && request.method === 'DELETE',
      ),
    ).toBe(false);

    await user.click(screen.getByRole('button', { name: 'Delete Meditations' }));
    const confirm = await screen.findByRole('dialog');
    await user.click(within(confirm).getByRole('button', { name: 'Delete document' }));

    await waitFor(() =>
      expect(
        requests.some(
          (request) => request.url === '/api/v1/documents/d1' && request.method === 'DELETE',
        ),
      ).toBe(true),
    );
    await waitFor(() => expect(screen.queryByText('Meditations')).toBeNull());
    expect(screen.queryByText('Reader route')).toBeNull();
  });

  it('announces per-file upload progress and then opens the imported document', async () => {
    const pending: ((response: Response) => void)[] = [];
    const uploaded = [
      {
        id: 'u1',
        title: 'First upload',
        format: 'pdf',
        createdAt: '2026-12-28T00:00:00Z',
        updatedAt: '2026-12-28T00:00:00Z',
      },
      {
        id: 'u2',
        title: 'Second upload',
        format: 'epub',
        createdAt: '2026-12-28T00:00:00Z',
        updatedAt: '2026-12-28T00:00:00Z',
      },
    ];
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: pending.length === 0 ? [] : uploaded });
      }
      if (request.url === '/api/v1/documents' && request.method === 'POST') {
        return new Promise<Response>((resolve) => {
          pending.push(resolve);
        });
      }
      return notFound(request);
    });
    const { container } = renderLibrary();

    await screen.findByText('No documents yet');
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, {
      target: {
        files: [
          new File(['one'], 'first.pdf', { type: 'application/pdf' }),
          new File(['two'], 'second.epub', { type: 'application/epub+zip' }),
        ],
      },
    });

    expect(await screen.findByText(/Importing file 1 of 2: first\.pdf/)).toBeTruthy();
    expect(screen.getByLabelText('File upload progress').getAttribute('value')).toBe('0');
    await waitFor(() => expect(pending).toHaveLength(1));
    await act(async () => {
      pending[0]!(jsonResponse(uploaded[0], 201));
    });

    expect(await screen.findByText(/Importing file 2 of 2: second\.epub/)).toBeTruthy();
    expect(screen.getByLabelText('File upload progress').getAttribute('value')).toBe('1');
    await waitFor(() => expect(pending).toHaveLength(2));
    await act(async () => {
      pending[1]!(jsonResponse(uploaded[1], 201));
    });

    await waitFor(() => expect(screen.getByText('Reader route')).toBeTruthy());
  });

  it('keeps per-file upload failures visible and stays in the library', async () => {
    let uploads = 0;
    let uploaded: Record<string, string>[] = [];
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: uploaded });
      }
      if (request.url === '/api/v1/documents' && request.method === 'POST') {
        uploads += 1;
        if (uploads === 1) {
          const document = {
            id: 'u1',
            title: 'First upload',
            format: 'pdf',
            createdAt: '2026-12-28T00:00:00Z',
            updatedAt: '2026-12-28T00:00:00Z',
          };
          uploaded = [document];
          return jsonResponse(document, 201);
        }
        return jsonResponse(
          { error: { code: 'validation_error', message: 'That EPUB is damaged.' } },
          400,
        );
      }
      return notFound(request);
    });
    const { container } = renderLibrary();

    await screen.findByText('No documents yet');
    const input = container.querySelector('input[type="file"]') as HTMLInputElement;
    fireEvent.change(input, {
      target: {
        files: [
          new File(['one'], 'first.pdf', { type: 'application/pdf' }),
          new File(['two'], 'broken.epub', { type: 'application/epub+zip' }),
        ],
      },
    });

    expect(await screen.findByText('One file could not be imported:')).toBeTruthy();
    expect(screen.getByText('broken.epub: That EPUB is damaged.')).toBeTruthy();
    expect(await screen.findByText('First upload')).toBeTruthy();
    expect(screen.getByText('broken.epub: That EPUB is damaged.')).toBeTruthy();
    expect(screen.queryByText('Reader route')).toBeNull();
    expect(input).toBeTruthy();
  });

  it('selects rows for the medium detail pane and opens only from the explicit link', async () => {
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: documents });
      }
      return notFound(request);
    });
    act(() => layoutStore.setWidth(800));
    renderLibrary();
    const user = userEvent.setup();

    expect(await screen.findByRole('button', { name: 'Select Meditations' })).toBeTruthy();
    expect(screen.queryByRole('link', { name: 'Open Meditations' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Open The Republic' })).toBeNull();
    expect(screen.getByRole('link', { name: 'Open' }).getAttribute('href')).toBe('/reader/d1');

    await user.click(screen.getByRole('button', { name: 'Select The Republic' }));
    expect(screen.getByRole('link', { name: 'Open' }).getAttribute('href')).toBe('/reader/d2');
    expect(screen.queryByText('Reader route')).toBeNull();

    await user.click(screen.getByRole('link', { name: 'Open' }));
    await waitFor(() => expect(screen.getByText('Reader route')).toBeTruthy());
  });

  it('shows remote breadcrumbs and an empty folder state that offers a way back', async () => {
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: [] });
      }
      if (request.url === '/api/v1/remote/calibre/browse' && request.method === 'GET') {
        return jsonResponse({
          title: 'Calibre',
          path: null,
          searchable: true,
          items: [
            {
              remoteId: 'f1',
              title: 'Fiction',
              format: 'epub',
              isCatalog: true,
              downloaded: false,
              url: '/fiction',
            },
          ],
        });
      }
      if (
        request.url === '/api/v1/remote/calibre/browse?path=%2Ffiction' &&
        request.method === 'GET'
      ) {
        return jsonResponse({
          title: 'Fiction',
          path: '/fiction',
          searchable: true,
          items: [],
        });
      }
      return notFound(request);
    });
    renderLibrary();
    const user = userEvent.setup();

    await screen.findByText('No documents yet');
    await user.click(screen.getByRole('tab', { name: 'Calibre' }));
    await user.click(await screen.findByRole('button', { name: /Fiction/ }));

    expect(await screen.findByText('This folder is empty')).toBeTruthy();
    const breadcrumb = screen.getByRole('navigation', { name: 'Folder path' });
    expect(within(breadcrumb).getByText('Calibre')).toBeTruthy();
    expect(within(breadcrumb).getByText('Fiction')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Back' })).toBeTruthy();

    await user.click(screen.getByRole('button', { name: 'Back to library' }));
    expect(await screen.findByRole('button', { name: /Fiction/ })).toBeTruthy();
    const rootBreadcrumb = screen.getByRole('navigation', { name: 'Folder path' });
    expect(within(rootBreadcrumb).getByText('All books')).toBeTruthy();
  });
});
