import { useState, type FormEvent } from 'react';
import { useNavigate } from 'react-router';
import { ApiError } from '../core/api';
import { sessionStore } from '../core/session';

type Mode = 'login' | 'register';

export default function LoginScreen() {
  const navigate = useNavigate();
  const [mode, setMode] = useState<Mode>('login');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const chooseMode = (next: Mode) => {
    setMode(next);
    setError(null);
  };

  const submit = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (busy) return;

    setBusy(true);
    setError(null);
    try {
      if (mode === 'register') {
        await sessionStore.register(email, password);
      } else {
        await sessionStore.login(email, password);
      }
      await navigate('/library');
    } catch (caught) {
      setError(caught instanceof ApiError ? caught.message : 'Something went wrong. Try again.');
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="login">
      <div className="login__panes" aria-hidden="true">
        <span className="login__pane login__pane--back" />
        <span className="login__pane login__pane--front" />
      </div>
      <form className="login__card" aria-busy={busy} onSubmit={(event) => void submit(event)}>
        <span className="login__mark" aria-hidden="true">
          <span className="ms">auto_stories</span>
        </span>
        <h1 className="login__brand">Lecturo</h1>
        <p className="login__tag">Read · Excerpt · Ask</p>

        <div className="segmented">
          <button
            type="button"
            className={`segmented__item${mode === 'login' ? ' segmented__item--active' : ''}`}
            aria-pressed={mode === 'login'}
            onClick={() => chooseMode('login')}
          >
            Sign in
          </button>
          <button
            type="button"
            className={`segmented__item${mode === 'register' ? ' segmented__item--active' : ''}`}
            aria-pressed={mode === 'register'}
            onClick={() => chooseMode('register')}
          >
            Create account
          </button>
        </div>

        <label className="field">
          <span>Email</span>
          <input
            className="text-field"
            type="email"
            autoComplete="email"
            required
            value={email}
            onChange={(event) => setEmail(event.target.value)}
          />
        </label>

        <label className="field">
          <span>Password</span>
          <input
            className="text-field"
            type="password"
            autoComplete={mode === 'register' ? 'new-password' : 'current-password'}
            required
            minLength={12}
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        </label>

        {mode === 'register' && <p className="login__hint">At least 12 characters.</p>}
        {error !== null && (
          <p className="login__error" role="alert">
            {error}
          </p>
        )}

        {busy && (
          <p className="sr-only" role="status" aria-live="polite">
            {mode === 'register' ? 'Creating account…' : 'Signing in…'}
          </p>
        )}

        <button className="btn btn--filled login__submit" type="submit" disabled={busy}>
          {busy
            ? mode === 'register'
              ? 'Creating account…'
              : 'Signing in…'
            : mode === 'register'
              ? 'Create account'
              : 'Sign in'}
        </button>
      </form>
    </div>
  );
}
