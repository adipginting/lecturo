import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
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

const serverSettings = {
  calibreUrl: 'http://calibre.test',
  calibreUser: 'reader',
  calibreHasPassword: true,
  zoteroUserId: '42',
  zoteroHasKey: true,
};

interface Control {
  failProvider?: boolean;
}

function settingsFetch(control: Control = {}) {
  let prompts = [{ id: 'p1', title: 'Style guide', body: 'Answer in a calm, plain voice.' }];
  let skills = [
    {
      id: 's1',
      skillId: 'summarize',
      name: 'Summarize',
      description: 'Condense a passage.',
      enabled: true,
    },
  ];

  return (request: RecordedRequest): Response => {
    if (request.url === '/api/v1/provider' && request.method === 'GET') {
      if (control.failProvider) {
        return jsonResponse(
          { error: { code: 'internal_error', message: 'Provider service unreachable.' } },
          500,
        );
      }
      return jsonResponse(providerSettings);
    }
    if (request.url === '/api/v1/provider' && request.method === 'PUT') {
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
    if (request.url === '/api/v1/provider/models' && request.method === 'GET') {
      return jsonResponse({ items: ['vision-model'] });
    }
    if (request.url === '/api/v1/servers' && request.method === 'GET') {
      return jsonResponse(serverSettings);
    }
    if (request.url === '/api/v1/servers' && request.method === 'PUT') {
      const body = JSON.parse(request.body!) as Record<string, string>;
      return jsonResponse({
        ...serverSettings,
        ...body,
        calibreHasPassword: Boolean(body['calibrePassword']) || serverSettings.calibreHasPassword,
        zoteroHasKey: Boolean(body['zoteroApiKey']) || serverSettings.zoteroHasKey,
      });
    }
    if (request.url === '/api/v1/prompts' && request.method === 'GET') {
      return jsonResponse({ items: prompts });
    }
    if (request.url === '/api/v1/prompts' && request.method === 'POST') {
      const body = JSON.parse(request.body!) as { title: string; body: string };
      const prompt = { id: `p${prompts.length + 1}`, ...body };
      prompts = [...prompts, prompt];
      return jsonResponse(prompt, 201);
    }
    if (request.url.startsWith('/api/v1/prompts/') && request.method === 'DELETE') {
      const id = request.url.split('/').pop();
      prompts = prompts.filter((prompt) => prompt.id !== id);
      return new Response(null, { status: 204 });
    }
    if (request.url === '/api/v1/skills' && request.method === 'GET') {
      return jsonResponse({ items: skills });
    }
    if (request.url.startsWith('/api/v1/skills/') && request.method === 'PATCH') {
      return new Response(null, { status: 204 });
    }
    if (request.url.startsWith('/api/v1/skills/') && request.method === 'DELETE') {
      const id = request.url.split('/').pop();
      skills = skills.filter((skill) => skill.skillId !== id);
      return new Response(null, { status: 204 });
    }
    return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
  };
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
    const { requests } = mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    expect(await screen.findByRole('radio', { name: /DeepSeek/ })).toBeTruthy();
    expect(screen.getByDisplayValue('https://api.deepseek.com')).toBeTruthy();
    expect(
      screen.getByText('A key is stored for this provider. Leave blank to keep it.'),
    ).toBeTruthy();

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

  it('hides unsupported providers and uses a tabbed, disclosed layout', async () => {
    mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    expect(screen.queryByRole('button', { name: 'Bahasa Indonesia' })).toBeNull();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    await screen.findByRole('radio', { name: /DeepSeek/ });
    expect(screen.queryByRole('radio', { name: /GitHub Copilot/ })).toBeNull();
    expect(screen.getByRole('radio', { name: /OpenAI/ })).toBeTruthy();

    const details = screen.getByText('Advanced: base URL and model').closest('details');
    expect(details).not.toBeNull();
    expect(details!.open).toBe(false);
    expect(screen.getByLabelText('API key')).toBeTruthy();
    expect(details!.contains(screen.getByLabelText('API key'))).toBe(false);
    expect(screen.queryByRole('tab', { name: /language/i })).toBeNull();
  });

  it('shows the API key inline and auto-expands optional fields when no key is stored', async () => {
    const handler = settingsFetch();
    mockFetch((request) => {
      if (request.url === '/api/v1/provider' && request.method === 'GET') {
        return jsonResponse({
          ...providerSettings,
          hasKey: false,
          providers: providerSettings.providers.map((provider) =>
            provider.id === 'deepseek' ? { ...provider, configured: false } : provider,
          ),
        });
      }
      return handler(request);
    });
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    await screen.findByRole('radio', { name: /DeepSeek/ });
    const key = screen.getByLabelText('API key');
    const details = screen.getByText('Advanced: base URL and model').closest('details');
    expect(details).not.toBeNull();
    expect(details!.open).toBe(true);
    expect(details!.contains(key)).toBe(false);
  });

  it('keeps per-provider drafts and never saves one provider key under another', async () => {
    const { requests } = mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    await screen.findByRole('radio', { name: /DeepSeek/ });

    const modelInput = screen.getByLabelText('Model') as HTMLInputElement;
    const keyInput = screen.getByLabelText('API key') as HTMLInputElement;
    await user.clear(modelInput);
    await user.type(modelInput, 'custom-model');
    await user.type(keyInput, 'sk-test');

    await user.click(screen.getByRole('radio', { name: /OpenAI/ }));
    expect(
      requests.some((request) => request.url === '/api/v1/provider' && request.method === 'PUT'),
    ).toBe(false);
    expect(modelInput.value).toBe('');
    expect(keyInput.value).toBe('');
    expect(screen.getByText('Unsaved changes')).toBeTruthy();

    await user.click(screen.getByRole('radio', { name: /DeepSeek/ }));
    expect(modelInput.value).toBe('custom-model');
    expect(keyInput.value).toBe('sk-test');

    await user.click(screen.getByRole('radio', { name: /OpenAI/ }));
    await user.click(screen.getByRole('button', { name: 'Save provider' }));

    expect(await screen.findByText('Provider saved.')).toBeTruthy();
    const put = requests.find(
      (request) => request.url === '/api/v1/provider' && request.method === 'PUT',
    );
    expect(JSON.parse(put!.body!)).toEqual({ provider: 'openai' });
  });

  it('reverts provider drafts back to the saved provider', async () => {
    mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    await screen.findByRole('radio', { name: /DeepSeek/ });
    const modelInput = screen.getByLabelText('Model') as HTMLInputElement;
    const keyInput = screen.getByLabelText('API key') as HTMLInputElement;
    await user.clear(modelInput);
    await user.type(modelInput, 'custom-model');
    await user.type(keyInput, 'sk-test');
    await user.click(screen.getByRole('radio', { name: /OpenAI/ }));

    await user.click(screen.getByRole('button', { name: 'Revert' }));
    expect(modelInput.value).toBe('deepseek-chat');
    expect(keyInput.value).toBe('');
    expect(screen.queryByText('Unsaved changes')).toBeNull();
    expect(screen.getByRole('radio', { name: /DeepSeek/ }).getAttribute('aria-checked')).toBe(
      'true',
    );
  });

  it('loads panels independently so one failure does not blank the rest', async () => {
    const control: Control = { failProvider: true };
    mockFetch(settingsFetch(control));
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    expect(await screen.findByText('Provider service unreachable.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeTruthy();

    await user.click(screen.getByRole('tab', { name: 'Connections' }));
    expect(await screen.findByDisplayValue('http://calibre.test')).toBeTruthy();

    control.failProvider = false;
    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    await user.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByRole('radio', { name: /DeepSeek/ })).toBeTruthy();
    expect(screen.queryByText('Provider service unreachable.')).toBeNull();
  });

  it('shows a skeleton while a panel loads', async () => {
    let resolveProvider: ((response: Response) => void) | null = null;
    const handler = settingsFetch();
    mockFetch((request) => {
      if (request.url === '/api/v1/provider' && request.method === 'GET') {
        return new Promise<Response>((resolve) => {
          resolveProvider = resolve;
        });
      }
      return handler(request);
    });
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Chat' }));
    expect(screen.getByRole('status').textContent).toContain('Loading chat provider settings…');
    expect(screen.queryByRole('radio', { name: /DeepSeek/ })).toBeNull();

    resolveProvider!(jsonResponse(providerSettings));
    expect(await screen.findByRole('radio', { name: /DeepSeek/ })).toBeTruthy();
  });

  it('toggles KaTeX rendering and glass effects', async () => {
    mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    const mathToggle = screen.getByRole('switch', { name: /Render mathematics/ });
    expect(mathToggle.getAttribute('aria-checked')).toBe('true');
    await user.click(mathToggle);
    expect(mathToggle.getAttribute('aria-checked')).toBe('false');
    expect(localStorage.getItem('lecturo.math')).toBe('false');

    const glassToggle = screen.getByRole('switch', { name: /Glass effects/ });
    expect(glassToggle.getAttribute('aria-checked')).toBe('true');
    await user.click(glassToggle);
    expect(glassToggle.getAttribute('aria-checked')).toBe('false');
    expect(localStorage.getItem('lecturo.glass')).toBe('reduced');
    expect(document.documentElement.dataset.glass).toBe('reduced');

    await user.click(glassToggle);
    expect(glassToggle.getAttribute('aria-checked')).toBe('true');
    expect(localStorage.getItem('lecturo.glass')).toBe('full');
    expect(document.documentElement.dataset.glass).toBe('full');
  });

  it('accepts multiline saved prompt bodies in a textarea', async () => {
    const { requests } = mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Prompts & skills' }));
    await screen.findByText('Style guide');
    const title = screen.getByLabelText('Prompt title');
    const body = screen.getByLabelText('Prompt body') as HTMLTextAreaElement;
    expect(body.tagName).toBe('TEXTAREA');
    await user.type(title, 'Two lines');
    await user.type(body, 'First line{Enter}Second line');
    await user.click(screen.getByRole('button', { name: 'Add prompt' }));

    await waitFor(() =>
      expect(
        requests.some((request) => request.url === '/api/v1/prompts' && request.method === 'POST'),
      ).toBe(true),
    );
    const post = requests.find(
      (request) => request.url === '/api/v1/prompts' && request.method === 'POST',
    );
    expect(JSON.parse(post!.body!)).toEqual({
      title: 'Two lines',
      body: 'First line\nSecond line',
    });
  });

  it('confirms contextual prompt and skill deletes locally', async () => {
    const { requests } = mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Prompts & skills' }));
    expect(await screen.findByText('Style guide')).toBeTruthy();
    expect(screen.getByText('Summarize')).toBeTruthy();

    await user.click(screen.getByRole('button', { name: 'Delete Style guide' }));
    const promptDialog = await screen.findByRole('dialog');
    expect(within(promptDialog).getByText('Delete prompt?')).toBeTruthy();
    await user.click(within(promptDialog).getByRole('button', { name: 'Delete prompt' }));
    await waitFor(() =>
      expect(
        requests.some(
          (request) => request.url === '/api/v1/prompts/p1' && request.method === 'DELETE',
        ),
      ).toBe(true),
    );
    await waitFor(() => expect(screen.queryByText('Style guide')).toBeNull());

    await user.click(screen.getByRole('button', { name: 'Delete Summarize' }));
    const skillDialog = await screen.findByRole('dialog');
    expect(within(skillDialog).getByText('Delete skill?')).toBeTruthy();
    await user.click(within(skillDialog).getByRole('button', { name: 'Delete skill' }));
    await waitFor(() =>
      expect(
        requests.some(
          (request) => request.url === '/api/v1/skills/summarize' && request.method === 'DELETE',
        ),
      ).toBe(true),
    );
    await waitFor(() => expect(screen.queryByText('Summarize')).toBeNull());
  });

  it('saves servers and shows the status beside their controls', async () => {
    mockFetch(settingsFetch());
    renderSettings();
    const user = userEvent.setup();

    await user.click(screen.getByRole('tab', { name: 'Connections' }));
    expect(await screen.findByDisplayValue('http://calibre.test')).toBeTruthy();
    await user.click(screen.getByRole('button', { name: 'Save servers' }));
    expect(await screen.findByText('Servers saved.')).toBeTruthy();
  });
});
