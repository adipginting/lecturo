import { identityServiceFor, type IdentityService } from '../identity/service';
import type { User } from '../identity/users';
import { IdentityError } from '../identity/validation';
import {
  clearSessionCookieHeaders,
  decodeJson,
  errorCodes,
  HttpError,
  jsonResponse,
  sessionCookieHeaders,
  withCookies,
} from './http';
import type { ApiRoute, AuthUser, RequestContext, ServerContext } from './types';

interface Credentials {
  readonly email: string;
  readonly password: string;
}

function invalidPayload(): HttpError {
  return new HttpError(400, errorCodes.invalidPayload, 'The request body is not valid JSON.');
}

/**
 * Reads `{email,password}` into a credentials struct: missing and null fields
 * are empty strings; a wrong field type or a non-object top-level value is
 * invalid_payload. JSON `null` becomes empty credentials (and then
 * invalid_email).
 */
function parseCredentials(value: unknown): Credentials {
  if (value === null) return { email: '', password: '' };
  if (typeof value !== 'object' || Array.isArray(value)) throw invalidPayload();
  const record = value as Record<string, unknown>;
  const field = (name: 'email' | 'password'): string => {
    const raw = record[name];
    if (raw === undefined || raw === null) return '';
    if (typeof raw !== 'string') throw invalidPayload();
    return raw;
  };
  return { email: field('email'), password: field('password') };
}

/** Require identity: an absent pool (and no injected service) is a 503. */
function requireIdentity(ctx: ServerContext): IdentityService {
  const identity = identityServiceFor(ctx);
  if (!identity) {
    throw new HttpError(503, errorCodes.internalError, 'The database is not configured.');
  }
  return identity;
}

function toUserResponse(user: User | AuthUser): AuthUser {
  return { id: user.id, email: user.email, createdAt: user.createdAt };
}

async function register({ request, ctx }: RequestContext): Promise<Response> {
  // Check the database before decoding the body.
  const identity = requireIdentity(ctx);
  const body = parseCredentials(await decodeJson(request));

  try {
    const { user, session } = await identity.register(body.email, body.password);
    return withCookies(
      jsonResponse(toUserResponse(user), 201),
      sessionCookieHeaders(
        session.token,
        session.csrfToken,
        session.expiresAt,
        ctx.config.cookieSecure,
      ),
    );
  } catch (error) {
    if (error instanceof IdentityError) {
      switch (error.code) {
        case 'invalid_email':
          throw new HttpError(422, errorCodes.invalidEmail, 'Enter a valid email address.');
        case 'weak_password':
          throw new HttpError(
            422,
            errorCodes.weakPassword,
            'Choose a password of at least 12 characters.',
          );
        case 'email_taken':
          throw new HttpError(409, errorCodes.emailTaken, 'That email is already registered.');
        default:
          break;
      }
    }
    console.error('register:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not create the account.');
  }
}

async function login({ request, ctx }: RequestContext): Promise<Response> {
  const identity = requireIdentity(ctx);
  const body = parseCredentials(await decodeJson(request));

  try {
    const { user, session } = await identity.login(body.email, body.password);
    return withCookies(
      jsonResponse(toUserResponse(user), 200),
      sessionCookieHeaders(
        session.token,
        session.csrfToken,
        session.expiresAt,
        ctx.config.cookieSecure,
      ),
    );
  } catch (error) {
    if (error instanceof IdentityError && error.code === 'invalid_credentials') {
      throw new HttpError(401, errorCodes.invalidCredentials, 'Wrong email or password.');
    }
    console.error('login:', error);
    throw new HttpError(500, errorCodes.internalError, 'Could not sign in.');
  }
}

async function logout(rc: RequestContext): Promise<Response> {
  const identity = identityServiceFor(rc.ctx);
  if (rc.sessionToken && identity) {
    try {
      await identity.logout(rc.sessionToken);
    } catch (error) {
      console.error('logout: delete:', error);
    }
  }
  const headers = new Headers();
  for (const cookie of clearSessionCookieHeaders(rc.ctx.config.cookieSecure)) {
    headers.append('Set-Cookie', cookie);
  }
  return new Response(null, { status: 204, headers });
}

function me(rc: RequestContext): Response {
  if (!rc.user) {
    throw new HttpError(401, errorCodes.unauthorized, 'You are not signed in.');
  }
  return jsonResponse(toUserResponse(rc.user), 200);
}

/**
 * Auth routes with their statuses/codes/messages and cookie behaviour:
 * - POST /api/v1/auth/register -> 201 User + cookies (422 invalid_email /
 *   weak_password, 409 email_taken);
 * - POST /api/v1/auth/login -> 200 User + cookies (401 invalid_credentials);
 * - POST /api/v1/auth/logout -> 204 + cleared cookies (session + CSRF required);
 * - GET /api/v1/auth/me -> 200 User or 401 unauthorized.
 */
export const authRoutes: readonly ApiRoute[] = [
  { method: 'POST', pattern: '/api/v1/auth/register', auth: 'public', handler: register },
  { method: 'POST', pattern: '/api/v1/auth/login', auth: 'public', handler: login },
  { method: 'POST', pattern: '/api/v1/auth/logout', auth: 'csrf', handler: logout },
  { method: 'GET', pattern: '/api/v1/auth/me', auth: 'user', handler: me },
];
