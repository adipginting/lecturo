// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { loadConfig } from '../config';
import { handleApi, routeRegistry } from './index';
import type { ApiAuth, HttpMethod, ServerContext } from './types';

/**
 * The API routing table (method, path, auth) from the original 40-endpoint
 * surface (see `lecturo-web/api/openapi.yaml`), pinned here so the registry
 * cannot silently drop or mistag an endpoint. The only addition is the
 * convenience `GET /api/v1/health` alias.
 */
const EXPECTED: readonly (readonly [HttpMethod, string, ApiAuth])[] = [
  ['GET', '/health', 'public'],
  ['GET', '/api/v1/health', 'public'],
  ['POST', '/api/v1/auth/register', 'public'],
  ['POST', '/api/v1/auth/login', 'public'],
  ['POST', '/api/v1/auth/logout', 'csrf'],
  ['GET', '/api/v1/auth/me', 'user'],
  ['GET', '/api/v1/documents', 'user'],
  ['POST', '/api/v1/documents', 'csrf'],
  ['POST', '/api/v1/documents/import-url', 'csrf'],
  ['GET', '/api/v1/documents/:id', 'user'],
  ['DELETE', '/api/v1/documents/:id', 'csrf'],
  ['GET', '/api/v1/documents/:id/file', 'user'],
  ['PUT', '/api/v1/documents/:id/position', 'csrf'],
  ['GET', '/api/v1/prompts', 'user'],
  ['POST', '/api/v1/prompts', 'csrf'],
  ['PUT', '/api/v1/prompts/:id', 'csrf'],
  ['DELETE', '/api/v1/prompts/:id', 'csrf'],
  ['GET', '/api/v1/skills', 'user'],
  ['GET', '/api/v1/skills/runs', 'user'],
  ['POST', '/api/v1/skills/browse', 'csrf'],
  ['POST', '/api/v1/skills', 'csrf'],
  ['PATCH', '/api/v1/skills/:id', 'csrf'],
  ['DELETE', '/api/v1/skills/:id', 'csrf'],
  ['GET', '/api/v1/provider', 'user'],
  ['PUT', '/api/v1/provider', 'csrf'],
  ['GET', '/api/v1/provider/models', 'user'],
  ['GET', '/api/v1/conversations', 'user'],
  ['POST', '/api/v1/conversations', 'csrf'],
  ['GET', '/api/v1/conversations/:id', 'user'],
  ['PATCH', '/api/v1/conversations/:id', 'csrf'],
  ['DELETE', '/api/v1/conversations/:id', 'csrf'],
  ['GET', '/api/v1/conversations/:id/messages', 'user'],
  ['POST', '/api/v1/conversations/:id/messages', 'csrf'],
  ['POST', '/api/v1/conversations/:id/compact', 'csrf'],
  ['POST', '/api/v1/images', 'csrf'],
  ['GET', '/api/v1/images/:id', 'user'],
  ['GET', '/api/v1/servers', 'user'],
  ['PUT', '/api/v1/servers', 'csrf'],
  ['GET', '/api/v1/remote/:source/browse', 'user'],
  ['GET', '/api/v1/remote/:source/search', 'user'],
  ['POST', '/api/v1/remote/:source/download', 'csrf'],
];

function key(method: string, pattern: string): string {
  return `${method} ${pattern}`;
}

function makeContext(): ServerContext {
  return {
    config: loadConfig({}),
    pool: null,
    blob: null,
    secretbox: null,
    identity: null,
  };
}

function probePath(pattern: string): string {
  return pattern
    .split('/')
    .map((segment) => (segment.startsWith(':') ? 'probe' : segment))
    .join('/');
}

describe('route registry', () => {
  it('registers every API endpoint exactly once with its auth policy', () => {
    const actual = routeRegistry
      .list()
      .map((route) => `${key(route.method, route.pattern)} ${route.auth}`)
      .sort();
    const expected = EXPECTED.map(
      ([method, pattern, auth]) => `${key(method, pattern)} ${auth}`,
    ).sort();
    expect(actual).toEqual(expected);
  });

  it('has no duplicate endpoints', () => {
    const keys = routeRegistry.list().map((route) => key(route.method, route.pattern));
    expect(new Set(keys).size).toBe(keys.length);
  });

  it('lists static patterns before overlapping :param patterns', () => {
    const routes = routeRegistry.list();
    const segments = (pattern: string) => pattern.split('/').slice(1);
    for (let earlierIndex = 0; earlierIndex < routes.length; earlierIndex += 1) {
      for (let laterIndex = earlierIndex + 1; laterIndex < routes.length; laterIndex += 1) {
        const earlier = routes[earlierIndex]!;
        const later = routes[laterIndex]!;
        if (earlier.method !== later.method) continue;
        const a = segments(earlier.pattern);
        const b = segments(later.pattern);
        if (a.length !== b.length) continue;
        let earlierIsGeneric = false;
        let compatible = true;
        for (let index = 0; index < a.length; index += 1) {
          const left = a[index]!;
          const right = b[index]!;
          if (left.startsWith(':')) {
            earlierIsGeneric ||= !right.startsWith(':');
          } else if (left !== right) {
            compatible = false;
            break;
          }
        }
        expect(
          compatible && earlierIsGeneric,
          `${key(earlier.method, earlier.pattern)} shadows ${key(later.method, later.pattern)}`,
        ).toBe(false);
      }
    }
  });

  it('matches every registered route through handleApi', async () => {
    const ctx = makeContext();
    for (const [method, pattern, auth] of EXPECTED) {
      const response = await handleApi(
        new Request(`http://localhost${probePath(pattern)}`, { method }),
        ctx,
      );
      if (auth === 'public') {
        expect([404, 405, 501], `${method} ${pattern}`).not.toContain(response.status);
      } else {
        expect(response.status, `${method} ${pattern}`).toBe(401);
      }
    }
  });
});
