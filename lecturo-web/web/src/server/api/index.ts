import { SESSION_COOKIE } from '../identity/sessions';
import { identityServiceFor } from '../identity/service';
import type { User } from '../identity/users';
import { authRoutes } from './auth';
import { routes as conversationRoutes } from './conversations';
import { routes as documentRoutes } from './documents';
import { healthRoutes } from './health';
import { constantTimeEqual, errorCodes, errorResponse, HttpError, readCookie } from './http';
import { routes as imageRoutes } from './images';
import { routes as promptRoutes } from './prompts';
import { routes as providerRoutes } from './provider';
import { routes as remoteRoutes } from './remote';
import { routes as serverRoutes } from './servers';
import { routes as skillRoutes } from './skills';
import type { ApiRoute, AuthSession, AuthUser, RequestContext, ServerContext } from './types';

export type { ApiRoute, RequestContext, ServerContext } from './types';
export { errorCodes, errorResponse, HttpError, jsonResponse } from './http';

/**
 * Feature-module extension contract
 * ---------------------------------
 * Later stages add feature route modules (documents, prompts, conversations,
 * providers, skills, servers, remote, images). Each module exports a
 * `routes: readonly ApiRoute[]` (or calls `routeRegistry.register(...routes)`
 * at import time) and describes its handlers with the same `ApiRoute` shape
 * used by auth:
 *
 *   export const routes: ApiRoute[] = [
 *     { method: 'GET', pattern: '/api/v1/documents', auth: 'user', handler: listDocuments },
 *     { method: 'POST', pattern: '/api/v1/documents', auth: 'csrf', handler: uploadDocument },
 *     { method: 'GET', pattern: '/api/v1/documents/:id', auth: 'user', handler: getDocument },
 *   ];
 *
 * `handleApi` resolves the session/user and enforces `auth`/CSRF before the
 * handler runs. Handler failures should throw `HttpError(status, code, message)`
 * (or return a `Response`); the router renders both with the canonical error
 * envelope. Dependencies come from `rc.ctx` (`pool`, `blob`, `secretbox`,
 * `config`); use `requirePool`/`requireBlob`/`requireBox` for the 503 guards.
 *
 * Registration: either add the module to the default registry below, or pass
 * its routes as `handleApi(request, ctx, routes)`. Explicit `extraRoutes` are
 * matched before the registry, so a feature (or a test) can override a route.
 * More specific patterns must be listed before overlapping param patterns.
 */
export interface RouteRegistry {
  register(...routes: readonly ApiRoute[]): void;
  registerModule(module: { readonly routes: readonly ApiRoute[] }): void;
  list(): readonly ApiRoute[];
  clear(): void;
}

export function createRouteRegistry(initial: readonly ApiRoute[] = []): RouteRegistry {
  const routes: ApiRoute[] = [...initial];
  return {
    register(...next) {
      routes.push(...next);
    },
    registerModule(module) {
      routes.push(...module.routes);
    },
    list() {
      return [...routes];
    },
    clear() {
      routes.length = 0;
    },
  };
}

/**
 * The process-wide registry: health, auth and every feature module, mirroring
 * the original API routing table. Static patterns are listed before
 * overlapping `:param` patterns (e.g. `/documents/import-url` before
 * `/documents/:id`), and `handleApi` scans in this order.
 */
export const routeRegistry: RouteRegistry = createRouteRegistry([
  ...healthRoutes,
  ...authRoutes,
  ...documentRoutes,
  ...promptRoutes,
  ...skillRoutes,
  ...providerRoutes,
  ...conversationRoutes,
  ...imageRoutes,
  ...serverRoutes,
  ...remoteRoutes,
]);

interface CompiledRoute {
  readonly route: ApiRoute;
  readonly segments: readonly string[];
}

function compileRoute(route: ApiRoute): CompiledRoute {
  if (!route.pattern.startsWith('/')) {
    throw new Error(`api: route pattern must start with "/": ${route.pattern}`);
  }
  return { route, segments: route.pattern.split('/').slice(1) };
}

function pathSegments(pathname: string): string[] {
  return pathname.split('/').slice(1);
}

function matchSegments(
  pattern: readonly string[],
  path: readonly string[],
): Record<string, string> | null {
  if (pattern.length !== path.length) return null;
  const params: Record<string, string> = {};
  for (let index = 0; index < pattern.length; index += 1) {
    const expected = pattern[index] as string;
    const actual = path[index] as string;
    if (expected.startsWith(':')) {
      if (actual === '') return null;
      let decoded: string;
      try {
        decoded = decodeURIComponent(actual);
      } catch {
        return null;
      }
      params[expected.slice(1)] = decoded;
    } else if (expected !== actual) {
      return null;
    }
  }
  return params;
}

function methodMatches(routeMethod: string, requestMethod: string): boolean {
  if (routeMethod === requestMethod) return true;
  // A GET handler also answers HEAD; the body is dropped below.
  return requestMethod === 'HEAD' && routeMethod === 'GET';
}

function isApiPath(pathname: string): boolean {
  return pathname === '/api/v1' || pathname.startsWith('/api/v1/');
}

async function dispatch(
  request: Request,
  ctx: ServerContext,
  extraRoutes: readonly ApiRoute[],
): Promise<Response> {
  const url = new URL(request.url);
  const method = request.method.toUpperCase();
  const path = pathSegments(url.pathname);
  const compiled = [...extraRoutes, ...routeRegistry.list()].map(compileRoute);

  let selected: { route: ApiRoute; params: Record<string, string> } | null = null;
  const allowed = new Set<string>();
  for (const candidate of compiled) {
    const params = matchSegments(candidate.segments, path);
    if (!params) continue;
    allowed.add(candidate.route.method);
    if (!selected && methodMatches(candidate.route.method, method)) {
      selected = { route: candidate.route, params };
    }
  }

  if (!selected) {
    if (allowed.size > 0) {
      if (method === 'HEAD' && allowed.has('GET')) allowed.add('HEAD');
      const response = errorResponse(405, errorCodes.methodNotAllowed, 'Method not allowed.');
      response.headers.set('Allow', [...allowed].sort().join(', '));
      return response;
    }
    // Unknown "/api/v1/" paths return 501 not_implemented.
    if (isApiPath(url.pathname)) {
      return errorResponse(501, errorCodes.notImplemented, 'Not implemented yet.');
    }
    return errorResponse(404, errorCodes.notFound, 'Not found.');
  }

  const route = selected.route;
  const params = selected.params;
  let sessionToken = readCookie(request.headers.get('cookie'), SESSION_COOKIE) ?? null;
  if (sessionToken === '') sessionToken = null;
  let session: AuthSession | null = null;
  let user: AuthUser | null = null;

  if (route.auth !== 'public' && sessionToken) {
    const identity = identityServiceFor(ctx);
    if (identity) {
      let resolved;
      try {
        resolved = await identity.session(sessionToken);
      } catch (error) {
        console.error('authenticate: session:', error);
        return errorResponse(500, errorCodes.internalError, 'Could not load the session.');
      }
      if (resolved) {
        let account: User | null = null;
        try {
          account = await identity.user(resolved.userId);
        } catch {
          // A session pointing at a missing/unreadable user is treated as signed out.
          account = null;
        }
        if (account) {
          session = {
            userId: resolved.userId,
            csrfToken: resolved.csrfToken,
            expiresAt: resolved.expiresAt,
          };
          user = { id: account.id, email: account.email, createdAt: account.createdAt };
        }
      }
    }
  }

  if (route.auth === 'user' || route.auth === 'csrf') {
    if (!user || !session) {
      throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
    }
  }
  if (route.auth === 'csrf') {
    const header = request.headers.get('x-csrf-token');
    if (!header || !session || !constantTimeEqual(header, session.csrfToken)) {
      throw new HttpError(403, errorCodes.csrfFailed, 'The CSRF token is missing or invalid.');
    }
  }

  const rc: RequestContext = {
    request,
    url,
    params,
    ctx,
    user,
    session,
    sessionToken,
  };
  return route.handler(rc);
}

/**
 * The single entry point for `/api/v1/*`, `/api/v1/health` and `/health`:
 * resolves the session/user cookie, matches the route, applies auth/CSRF and
 * invokes the handler. All failures become canonical JSON errors.
 */
export async function handleApi(
  request: Request,
  ctx: ServerContext,
  extraRoutes: readonly ApiRoute[] = [],
): Promise<Response> {
  try {
    const response = await dispatch(request, ctx, extraRoutes);
    if (request.method.toUpperCase() === 'HEAD' && response.body !== null) {
      return new Response(null, { status: response.status, headers: response.headers });
    }
    return response;
  } catch (error) {
    if (error instanceof HttpError) {
      const response = errorResponse(error.status, error.code, error.message);
      if (request.method.toUpperCase() === 'HEAD') {
        return new Response(null, { status: response.status, headers: response.headers });
      }
      return response;
    }
    console.error('api: unhandled error:', error);
    return errorResponse(500, errorCodes.internalError, 'Something went wrong.');
  }
}
