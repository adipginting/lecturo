import { useEffect } from 'react';
import {
  isRouteErrorResponse,
  Links,
  Meta,
  Outlet,
  Scripts,
  ScrollRestoration,
  type LinksFunction,
  type MetaFunction,
} from 'react-router';
import { registerServiceWorker } from './core/pwa';
import 'katex/dist/katex.min.css';
import './styles.scss';

export const links: LinksFunction = () => [
  { rel: 'icon', type: 'image/x-icon', href: '/favicon.ico' },
  { rel: 'manifest', href: '/manifest.webmanifest' },
  { rel: 'preconnect', href: 'https://fonts.googleapis.com' },
  { rel: 'preconnect', href: 'https://fonts.gstatic.com', crossOrigin: 'anonymous' },
  {
    rel: 'stylesheet',
    href: 'https://fonts.googleapis.com/css2?family=Plus+Jakarta+Sans:wght@400;500;600;700&family=Source+Serif+4:opsz,wght@8..60,400;8..60,600;8..60,700&display=swap',
  },
  {
    rel: 'stylesheet',
    href: 'https://fonts.googleapis.com/css2?family=Material+Symbols+Outlined:opsz,wght,FILL,GRAD@20..48,100..700,0..1,-50..200&display=block',
  },
];

export const meta: MetaFunction = () => [{ title: 'Lecturo' }];

export function Layout({ children }: { children: React.ReactNode }) {
  return (
    <html lang="en">
      <head>
        <meta charSet="utf-8" />
        <meta name="viewport" content="width=device-width, initial-scale=1" />
        <Meta />
        <Links />
      </head>
      <body>
        {children}
        <ScrollRestoration />
        <Scripts />
      </body>
    </html>
  );
}

/**
 * SPA mode pre-renders the root route at build time; this is the shell shown
 * while the client bundle loads and before the first route resolves.
 */
export function HydrateFallback() {
  return (
    <div className="login">
      <div className="login__card">
        <h1 className="login__brand">Lecturo</h1>
        <p className="login__tag">Read · Save · Ask</p>
      </div>
    </div>
  );
}

export default function App() {
  useEffect(() => {
    registerServiceWorker();
  }, []);

  return <Outlet />;
}

export function ErrorBoundary({ error }: { error: unknown }) {
  const notFound = isRouteErrorResponse(error) && error.status === 404;
  return (
    <div className="login">
      <div className="login__card" role="alert">
        <h1 className="login__brand">{notFound ? 'Not found' : 'Something went wrong'}</h1>
        <p className="login__tag">
          {notFound
            ? 'The requested page could not be found.'
            : 'An unexpected error occurred. Reload to try again.'}
        </p>
        <a className="btn btn--filled" href="/library">
          Open library
        </a>
      </div>
    </div>
  );
}
