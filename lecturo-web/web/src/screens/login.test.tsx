import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { createRoutesStub } from 'react-router';
import { describe, expect, it } from 'vitest';
import { sessionStore } from '../core/session';
import { jsonResponse, mockFetch } from '../test/http';
import LoginScreen from './login';

const account = {
  id: 'u1',
  email: 'reader@example.com',
  createdAt: '2026-12-28T00:00:00Z',
};

function renderLogin() {
  const Stub = createRoutesStub([
    { path: '/login', Component: LoginScreen },
    { path: '/library', Component: () => <div>Library route</div> },
  ]);
  return render(<Stub initialEntries={['/login']} />);
}

function submitButton(name: 'Sign in' | 'Create account'): HTMLElement {
  // The segmented mode switch has the same label as the submit button.
  const buttons = screen.getAllByRole('button', { name });
  return buttons[buttons.length - 1]!;
}

describe('LoginScreen', () => {
  it('signs in and navigates to the library', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/auth/login' && request.method === 'POST') {
        return jsonResponse(account);
      }
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderLogin();
    const user = userEvent.setup();

    await user.type(screen.getByLabelText('Email'), 'reader@example.com');
    await user.type(screen.getByLabelText('Password'), 'a-long-enough-password');
    await user.click(submitButton('Sign in'));

    await waitFor(() => expect(screen.getByText('Library route')).toBeTruthy());
    expect(sessionStore.getSnapshot()).toEqual({ user: account, loaded: true });
    expect(requests).toHaveLength(1);
    expect(requests[0]!.url).toBe('/api/v1/auth/login');
    expect(JSON.parse(requests[0]!.body!)).toEqual({
      email: 'reader@example.com',
      password: 'a-long-enough-password',
    });
  });

  it('creates an account in register mode', async () => {
    const { requests } = mockFetch((request) => {
      if (request.url === '/api/v1/auth/register') return jsonResponse(account, 201);
      return jsonResponse({ error: { code: 'not_found', message: 'Not found.' } }, 404);
    });
    renderLogin();
    const user = userEvent.setup();

    await user.click(screen.getByRole('button', { name: 'Create account' }));
    expect(screen.getByText('At least 12 characters.')).toBeTruthy();
    await user.type(screen.getByLabelText('Email'), 'reader@example.com');
    await user.type(screen.getByLabelText('Password'), 'a-long-enough-password');
    await user.click(submitButton('Create account'));

    await waitFor(() => expect(screen.getByText('Library route')).toBeTruthy());
    expect(requests[0]!.url).toBe('/api/v1/auth/register');
  });

  it('shows the server error envelope message', async () => {
    mockFetch(() =>
      jsonResponse({ error: { code: 'unauthorized', message: 'Sign in to continue.' } }, 401),
    );
    renderLogin();
    const user = userEvent.setup();

    await user.type(screen.getByLabelText('Email'), 'reader@example.com');
    await user.type(screen.getByLabelText('Password'), 'a-long-enough-password');
    await user.click(submitButton('Sign in'));

    expect(await screen.findByRole('alert')).toHaveProperty('textContent', 'Sign in to continue.');
    expect(screen.queryByText('Library route')).toBeNull();
  });

  it('shows a busy label and live status while signing in', async () => {
    let resolveLogin: ((response: Response) => void) | null = null;
    mockFetch(
      () =>
        new Promise<Response>((resolve) => {
          resolveLogin = resolve;
        }),
    );
    renderLogin();
    const user = userEvent.setup();

    await user.type(screen.getByLabelText('Email'), 'reader@example.com');
    await user.type(screen.getByLabelText('Password'), 'a-long-enough-password');
    const submit = submitButton('Sign in') as HTMLButtonElement;
    await user.click(submit);

    expect(submit.textContent).toBe('Signing in…');
    expect(submit.disabled).toBe(true);
    expect(screen.getByRole('status').textContent).toBe('Signing in…');

    resolveLogin!(jsonResponse(account));
    await waitFor(() => expect(screen.getByText('Library route')).toBeTruthy());
  });

  it('falls back to a generic message when the request fails unexpectedly', async () => {
    mockFetch(() => {
      throw new Error('network down');
    });
    renderLogin();
    const user = userEvent.setup();

    await user.type(screen.getByLabelText('Email'), 'reader@example.com');
    await user.type(screen.getByLabelText('Password'), 'a-long-enough-password');
    await user.click(submitButton('Sign in'));

    expect((await screen.findByRole('alert')).textContent).toBe('Something went wrong. Try again.');
  });
});
