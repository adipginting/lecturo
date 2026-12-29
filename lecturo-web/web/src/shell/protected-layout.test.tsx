import { act, render, screen } from '@testing-library/react';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { layoutStore } from '../core/layout';
import { jsonResponse, mockFetch } from '../test/http';
import ProtectedLayout from './protected-layout';

const providerSettings = {
  provider: 'deepseek',
  baseUrl: 'https://api.deepseek.com',
  model: 'deepseek-chat',
  hasKey: true,
  modelSupportsImages: false,
  destination: 'Your key',
  providers: [
    {
      id: 'deepseek',
      label: 'DeepSeek',
      supportsImages: false,
      supported: true,
      configured: true,
    },
  ],
};

function mockProvider() {
  return mockFetch((request) => {
    if (request.url === '/api/v1/provider' && request.method === 'GET') {
      return jsonResponse(providerSettings);
    }
    return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
  });
}

describe('ProtectedLayout', () => {
  function renderShell() {
    const Stub = createRoutesStub([
      {
        path: '/',
        Component: ProtectedLayout,
        children: [
          { path: 'library', Component: () => <p>Library content</p> },
          { path: 'chats', Component: () => <p>Chats content</p> },
          { path: 'settings', Component: () => <p>Settings content</p> },
        ],
      },
    ]);
    return render(<Stub initialEntries={['/library']} />);
  }

  it('shows the expanded rail with navigation and a linked provider card', async () => {
    mockProvider();
    renderShell();

    expect(screen.getByText('Library content')).toBeTruthy();
    const providerLink = await screen.findByRole('link', {
      name: 'Chat provider: DeepSeek. Ready. Open settings.',
    });
    expect(providerLink.getAttribute('href')).toBe('/settings');
    expect(screen.getByText('DeepSeek')).toBeTruthy();
    expect(screen.getByText('Ready')).toBeTruthy();
    expect(screen.getAllByRole('link', { name: /Library/ }).length).toBeGreaterThan(0);
    expect(screen.getByText('Read · Excerpt · Ask')).toBeTruthy();
  });

  it('uses a compact bottom navigation without the provider card below 600px', () => {
    mockProvider();
    act(() => layoutStore.setWidth(390));
    renderShell();

    expect(screen.queryByText('DeepSeek')).toBeNull();
    const links = screen.getAllByRole('link');
    expect(links.length).toBeGreaterThanOrEqual(3);
    expect(screen.getByText('Library content')).toBeTruthy();
  });
});
