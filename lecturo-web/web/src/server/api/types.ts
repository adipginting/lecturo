import type { BlobStore } from '../blob';
import type { Config } from '../config';
import type { IdentityService } from '../identity/service';
import type { Secretbox } from '../secretbox';
import type { Pool } from 'pg';

/** The signed-in user exposed to request handlers (User JSON, ISO createdAt). */
export interface AuthUser {
  readonly id: string;
  readonly email: string;
  readonly createdAt: string;
}

/** The resolved session for this request. */
export interface AuthSession {
  readonly userId: string;
  readonly csrfToken: string;
  readonly expiresAt: Date;
}

/**
 * Dependencies shared by every API request. Built once at startup (or lazily
 * by the dev resource route). Absent pieces disable the routes that need them:
 * - no pool -> database routes return 503 (health still answers);
 * - no blob -> blob routes return 503;
 * - no secretbox -> secret writes return 503 encryption_unavailable.
 *
 * `identity` is an injection seam for tests/fakes. When omitted, a Postgres
 * identity service is built from `pool`; when `null`, identity routes are off.
 */
export interface ServerContext {
  readonly config: Config;
  readonly pool: Pool | null;
  readonly blob: BlobStore | null;
  readonly secretbox: Secretbox | null;
  readonly identity?: IdentityService | null;
}

/** Everything a route handler receives after auth/CSRF have been applied. */
export interface RequestContext {
  readonly request: Request;
  readonly url: URL;
  readonly params: Readonly<Record<string, string>>;
  readonly ctx: ServerContext;
  readonly user: AuthUser | null;
  readonly session: AuthSession | null;
  readonly sessionToken: string | null;
}

export type ApiAuth = 'public' | 'user' | 'csrf';
export type HttpMethod = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD' | 'OPTIONS';
export type ApiHandler = (rc: RequestContext) => Response | Promise<Response>;

/**
 * One API endpoint. `pattern` is an absolute path supporting `:param`
 * segments (e.g. `/api/v1/documents/:id`). `auth`:
 * - `public`: no session required;
 * - `user`: a signed-in user is required (401 unauthorized otherwise);
 * - `csrf`: a signed-in user plus `X-CSRF-Token` matching the session's CSRF
 *   token is required (401 / 403 csrf_failed).
 */
export interface ApiRoute {
  readonly method: HttpMethod;
  readonly pattern: string;
  readonly auth: ApiAuth;
  readonly handler: ApiHandler;
}
