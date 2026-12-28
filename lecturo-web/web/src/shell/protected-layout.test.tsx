import { act, render, screen } from '@testing-library/react';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { i18nStore } from '../core/i18n';
import { layoutStore } from '../core/layout';
import ProtectedLayout from './protected-layout';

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

  it('shows the expanded rail with translated navigation and the provider card', () => {
    renderShell();

    expect(screen.getByText('Library content')).toBeTruthy();
    expect(screen.getByText('DeepSeek')).toBeTruthy();
    expect(screen.getAllByRole('link', { name: /Library/ }).length).toBeGreaterThan(0);
    expect(screen.getByText('Read · Save · Ask')).toBeTruthy();
  });

  it('switches the shell language at runtime', () => {
    renderShell();

    act(() => i18nStore.setLocale('id'));
    expect(screen.getByText('Perpustakaan')).toBeTruthy();
    expect(screen.getByText('PENYEDIA OBROLAN')).toBeTruthy();
    expect(screen.getByText('Baca · Simpan · Tanya')).toBeTruthy();
  });

  it('uses a compact bottom navigation without the provider card below 600px', () => {
    act(() => layoutStore.setWidth(390));
    renderShell();

    expect(screen.queryByText('DeepSeek')).toBeNull();
    const links = screen.getAllByRole('link');
    expect(links.length).toBeGreaterThanOrEqual(3);
    expect(screen.getByText('Library content')).toBeTruthy();
  });
});
