import { createReadStream, existsSync } from 'node:fs';
import { stat } from 'node:fs/promises';
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http';
import { extname, resolve, sep } from 'node:path';
import { Readable } from 'node:stream';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createRequestListener } from '@react-router/node';
import { handleApi } from './api';
import { createServerRuntime, type ServerRuntime } from './runtime';

/**
 * Production entry (built to build/server.mjs by `pnpm build`).
 *
 * - `pnpm build` (react-router build) emits `build/client` (assets) and
 *   `build/server/index.js` (the SSR handler bundle).
 * - This file loads config, opens Postgres and applies migrations, ensures the
 *   blob bucket and builds the secretbox (failing fast with scoped messages),
 *   then listens on LECTURO_ADDR (default :8787).
 * - `/api/*` and `/health` are answered by `handleApi` with the startup
 *   context; static files come from `build/client`; everything else is
 *   server-rendered by React Router via `createRequestListener`.
 */

const STATIC_TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.map': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.ico': 'image/x-icon',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.svg': 'image/svg+xml',
  '.webp': 'image/webp',
  '.woff': 'font/woff',
  '.woff2': 'font/woff2',
  '.ttf': 'font/ttf',
  '.otf': 'font/otf',
  '.txt': 'text/plain; charset=utf-8',
  '.wasm': 'application/wasm',
  '.pdf': 'application/pdf',
  '.xml': 'application/xml',
};

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** Node IncomingMessage -> Fetch Request (streaming body, Node headers). */
function toFetchRequest(req: IncomingMessage): Request {
  const socket = req.socket as { encrypted?: boolean };
  const protocol = socket.encrypted ? 'https' : 'http';
  const host = (req.headers.host ?? 'localhost').trim() || 'localhost';
  const url = `${protocol}://${host}${req.url ?? '/'}`;
  const headers = new Headers();
  for (const [key, value] of Object.entries(req.headers)) {
    if (value === undefined) continue;
    if (Array.isArray(value)) for (const item of value) headers.append(key, item);
    else headers.append(key, value);
  }
  const method = (req.method ?? 'GET').toUpperCase();
  if (method === 'GET' || method === 'HEAD') {
    return new Request(url, { method, headers });
  }
  const body = Readable.toWeb(req) as unknown as ReadableStream<Uint8Array>;
  return new Request(url, {
    method,
    headers,
    body,
    duplex: 'half',
  } as RequestInit & { duplex: 'half' });
}

async function sendFetchResponse(
  req: IncomingMessage,
  res: ServerResponse,
  response: Response,
): Promise<void> {
  res.statusCode = response.status;
  const setCookies = response.headers.getSetCookie();
  response.headers.forEach((value, key) => {
    if (key.toLowerCase() === 'set-cookie') return;
    res.setHeader(key, value);
  });
  if (setCookies.length > 0) res.setHeader('set-cookie', setCookies);
  if ((req.method ?? 'GET').toUpperCase() === 'HEAD' || response.body === null) {
    res.end();
    return;
  }
  res.flushHeaders();
  const stream = Readable.fromWeb(response.body as never);
  stream.on('error', (error: unknown) => {
    console.error('response stream error:', error);
    res.destroy(error instanceof Error ? error : undefined);
  });
  res.on('close', () => {
    stream.destroy();
  });
  stream.pipe(res);
}

/** Serves a file under build/client when it exists; false lets SSR handle the path. */
async function tryServeStatic(
  req: IncomingMessage,
  res: ServerResponse,
  clientDir: string,
): Promise<boolean> {
  const method = (req.method ?? 'GET').toUpperCase();
  if (method !== 'GET' && method !== 'HEAD') return false;

  let pathname: string;
  try {
    pathname = decodeURIComponent(new URL(req.url ?? '/', 'http://localhost').pathname);
  } catch {
    return false;
  }
  if (pathname === '/' || pathname.includes('\0')) return false;

  const target = resolve(clientDir, pathname.replace(/^\/+/, ''));
  if (target !== clientDir && !target.startsWith(clientDir + sep)) return false;

  let info;
  try {
    info = await stat(target);
  } catch {
    return false;
  }
  if (!info.isFile()) return false;

  res.statusCode = 200;
  res.setHeader(
    'Content-Type',
    STATIC_TYPES[extname(target).toLowerCase()] ?? 'application/octet-stream',
  );
  res.setHeader('Content-Length', String(info.size));
  res.setHeader('Last-Modified', info.mtime.toUTCString());
  res.setHeader(
    'Cache-Control',
    pathname.startsWith('/assets/') ? 'public, max-age=31536000, immutable' : 'no-cache',
  );
  if (method === 'HEAD') {
    res.end();
    return true;
  }

  await new Promise<void>((resolveDone, rejectDone) => {
    const stream = createReadStream(target);
    stream.on('error', rejectDone);
    res.on('finish', () => resolveDone());
    stream.pipe(res);
  });
  return true;
}

export interface RunningServer {
  close(): Promise<void>;
}

/** Starts the production server. Throws (with scoped messages) when it cannot start. */
export async function startServer(
  env: Record<string, string | undefined> = process.env,
): Promise<RunningServer> {
  let runtime: ServerRuntime;
  try {
    runtime = await createServerRuntime(env);
  } catch (error) {
    throw new Error(errorMessage(error));
  }

  try {
    const config = runtime.context.config;
    // build/server.mjs sits next to build/client and build/server; fall back
    // to ./build when executed from a different location (e.g. a test import).
    const ownDir = resolve(fileURLToPath(new URL('.', import.meta.url)));
    const buildDir = existsSync(resolve(ownDir, 'server/index.js'))
      ? ownDir
      : resolve(process.cwd(), 'build');
    const clientDir = resolve(buildDir, 'client');
    const buildPath = resolve(buildDir, 'server/index.js');

    let buildModule: unknown;
    try {
      buildModule = await import(pathToFileURL(buildPath).href);
    } catch (error) {
      throw new Error(
        `server build: could not load ${buildPath} (run \`pnpm build\` first): ${errorMessage(error)}`,
      );
    }
    const ssrListener = createRequestListener({
      build: buildModule as Parameters<typeof createRequestListener>[0]['build'],
      mode: env.NODE_ENV ?? 'production',
    });

    const handleRequest = async (req: IncomingMessage, res: ServerResponse): Promise<void> => {
      let pathname: string;
      try {
        pathname = new URL(req.url ?? '/', 'http://localhost').pathname;
      } catch {
        pathname = '/';
      }
      const isApi =
        pathname === '/api' ||
        pathname.startsWith('/api/') ||
        pathname === '/health' ||
        pathname === '/api/v1/health';
      if (isApi) {
        const request = toFetchRequest(req);
        const response = await handleApi(request, runtime.context);
        await sendFetchResponse(req, res, response);
        return;
      }
      if (await tryServeStatic(req, res, clientDir)) return;
      ssrListener(req, res);
    };

    const server = createServer((req, res) => {
      void handleRequest(req, res).catch((error: unknown) => {
        console.error('request failed:', error);
        if (!res.headersSent) {
          res.statusCode = 500;
          res.setHeader('Content-Type', 'application/json');
          res.end(
            JSON.stringify({ error: { code: 'internal_error', message: 'Something went wrong.' } }),
          );
        } else {
          res.destroy();
        }
      });
    });

    await new Promise<void>((resolveListen, rejectListen) => {
      const onError = (error: Error) => {
        server.off('listening', onListening);
        rejectListen(error);
      };
      const onListening = () => {
        server.off('error', onError);
        resolveListen();
      };
      server.once('error', onError);
      server.once('listening', onListening);
      if (config.addr.host === '') server.listen(config.addr.port);
      else server.listen(config.addr.port, config.addr.host);
    });
    server.on('error', (error) => console.error('server error:', error));

    console.log(`lecturo-web server listening on ${config.addr.raw}`);

    let closing = false;
    const close = async (): Promise<void> => {
      if (closing) return;
      closing = true;
      await new Promise<void>((resolveClose) => {
        server.close(() => resolveClose());
        // Do not wait forever for keep-alive connections (10s).
        setTimeout(() => resolveClose(), 10_000).unref();
      });
      await runtime.close();
    };

    const shutdown = (): void => {
      void close().finally(() => process.exit(0));
    };
    process.once('SIGINT', shutdown);
    process.once('SIGTERM', shutdown);

    return { close };
  } catch (error) {
    await runtime.close();
    throw new Error(errorMessage(error));
  }
}

// Start when executed as the entry (node build/server.mjs); importing the
// module (e.g. from a smoke test) has no side effects.
const entry = process.argv[1];
const isEntry = typeof entry === 'string' && import.meta.url === pathToFileURL(resolve(entry)).href;
if (isEntry) {
  startServer().catch((error: unknown) => {
    console.error(errorMessage(error));
    process.exit(1);
  });
}
