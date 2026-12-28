import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { jsonResponse, mockFetch } from '../test/http';
import LibraryScreen from './library';

const documents = [
  {
    id: 'd1',
    title: 'Meditations',
    format: 'epub',
    locator: 'chapter-2',
    source: 'calibre',
    createdAt: '2026-12-28T00:00:00Z',
    updatedAt: '2026-12-28T00:00:00Z',
  },
  {
    id: 'd2',
    title: 'The Republic',
    format: 'pdf',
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

describe('LibraryScreen', () => {
  it('lists documents, shows metadata, and opens one in the reader', async () => {
    mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: documents });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderLibrary();
    const user = userEvent.setup();

    expect(await screen.findByText('Meditations')).toBeTruthy();
    expect(screen.getByText('The Republic')).toBeTruthy();
    expect(screen.getByText('EPUB · chapter-2 · calibre')).toBeTruthy();

    await user.click(screen.getByText('The Republic'));
    await waitFor(() => expect(screen.getByText('Reader route')).toBeTruthy());
  });

  it('deletes a document without opening it', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/documents' && request.method === 'GET') {
        return jsonResponse({ items: documents });
      }
      if (request.url === '/api/v1/documents/d1' && request.method === 'DELETE') {
        return new Response(null, { status: 204 });
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderLibrary();
    const user = userEvent.setup();

    await screen.findByText('Meditations');
    const deleteButtons = screen.getAllByRole('button', { name: 'Delete' });
    await user.click(deleteButtons[0]!);

    await waitFor(() =>
      expect(
        requests.some(
          (request) => request.url === '/api/v1/documents/d1' && request.method === 'DELETE',
        ),
      ).toBe(true),
    );
    expect(screen.queryByText('Reader route')).toBeNull();
  });

  it('shows the empty state', async () => {
    mockFetch(() => jsonResponse({ items: [] }));
    renderLibrary();

    expect(await screen.findByText(/No documents yet/)).toBeTruthy();
  });
});
