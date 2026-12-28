import { pingPool } from '../db';
import { jsonResponse } from './http';
import type { ApiRoute, RequestContext } from './types';

const HEALTH_PING_TIMEOUT_MS = 2_000;

/**
 * `GET /health`: 200 `{status: "ok"}`; `"degraded"` when a database is
 * configured but a ping (2s timeout) fails. Works without DATABASE_URL.
 */
async function health({ ctx }: RequestContext): Promise<Response> {
  let status: 'ok' | 'degraded' = 'ok';
  if (ctx.pool) {
    try {
      await pingPool(ctx.pool, HEALTH_PING_TIMEOUT_MS);
    } catch {
      status = 'degraded';
    }
  }
  return jsonResponse({ status }, 200);
}

export const healthRoutes: readonly ApiRoute[] = [
  { method: 'GET', pattern: '/health', auth: 'public', handler: health },
  // Alias served through the api/* resource route; browser health checks use
  // /api/v1/health as well as /health.
  { method: 'GET', pattern: '/api/v1/health', auth: 'public', handler: health },
];
