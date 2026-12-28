import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { i18nStore } from '../core/i18n';
import { jsonResponse, mockFetch, type RecordedRequest } from '../test/http';
import SettingsScreen from './settings';

const providerSettings = {
  provider: 'deepseek',
  baseUrl: 'https://api.deepseek.com',
  model: 'deepseek-chat',
  hasKey: true,
  modelSupportsImages: false,
  destination: 'Your key',
  providers: [
    { id: 'openai', label: 'OpenAI', supportsImages: true, supported: true, configured: false },
    { id: 'deepseek', label: 'DeepSeek', supportsImages: false, supported: true, configured: true },
    {
      id: 'copilot',
      label: 'GitHub Copilot',
      supportsImages: false,
      supported: false,
      configured: false,
    },
  ],
};

function providerResponse(request: RecordedRequest): Response {
  if (request.method === 'PUT' && request.url === '/api/v1/provider') {
    const body = JSON.parse(request.body!) as {
      provider: string;
      baseUrl?: string;
      model?: string;
      apiKey?: string;
      visionOverride?: boolean;
    };
    return jsonResponse({
      ...providerSettings,
      provider: body.provider,
      baseUrl: body.baseUrl ?? null,
      model: body.model ?? null,
      hasKey: providerSettings.hasKey || Boolean(body.apiKey),
      modelSupportsImages: body.visionOverride ?? false,
    });
  }
  if (request.method === 'GET' && request.url === '/api/v1/provider') {
    return jsonResponse(providerSettings);
  }
  return jsonResponse({ items: [], calibreHasPassword: false, zoteroHasKey: false });
}

function renderSettings() {
  const Stub = createRoutesStub([
    { path: '/settings', Component: SettingsScreen },
    { path: '/login', Component: () => <div>Login route</div> },
  ]);
  return render(<Stub initialEntries={['/settings']} />);
}

describe('SettingsScreen', () => {
  it('loads provider settings and saves the provider selection', async () => {
    const { requests } = mockFetch(providerResponse);
    renderSettings();
    const user = userEvent.setup();

    expect(await screen.findByRole('radio', { name: /DeepSeek/ })).toBeTruthy();
    expect(screen.getByDisplayValue('https://api.deepseek.com')).toBeTruthy();
    expect(screen.getByText('API key (a key is stored)')).toBeTruthy();

    const save = screen.getByRole('button', { name: 'Save provider' });
    await waitFor(() => expect((save as HTMLButtonElement).disabled).toBe(false));
    await user.click(save);

    expect(await screen.findByText('Provider saved.')).toBeTruthy();
    const put = requests.find(
      (request) => request.url === '/api/v1/provider' && request.method === 'PUT',
    );
    expect(JSON.parse(put!.body!)).toEqual({
      provider: 'deepseek',
      baseUrl: 'https://api.deepseek.com',
      model: 'deepseek-chat',
      visionOverride: false,
    });
  });

  it('toggles KaTeX rendering and the runtime language', async () => {
    mockFetch(providerResponse);
    renderSettings();
    const user = userEvent.setup();

    await screen.findByRole('radio', { name: /DeepSeek/ });

    const mathToggle = screen.getByRole('switch', { name: /Render mathematics/ });
    expect(mathToggle.getAttribute('aria-checked')).toBe('true');
    await user.click(mathToggle);
    expect(mathToggle.getAttribute('aria-checked')).toBe('false');
    expect(localStorage.getItem('lecturo.math')).toBe('false');

    await user.click(screen.getByRole('button', { name: 'Bahasa Indonesia' }));
    expect(i18nStore.getSnapshot()).toBe('id');
  });
});
