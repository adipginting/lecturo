import type { Pool } from 'pg';
import { emailTaken } from './validation';

/** A user as returned by the API: timestamps are ISO-8601 strings. */
export interface User {
  readonly id: string;
  readonly email: string;
  readonly createdAt: string;
}

export interface UserWithHash {
  readonly user: User;
  readonly passwordHash: string;
}

export interface UserRepository {
  create(email: string, passwordHash: string): Promise<User>;
  /** Looks up by lower-cased email; null when there is no such account. */
  findByEmail(email: string): Promise<UserWithHash | null>;
  findByID(id: string): Promise<User | null>;
}

/**
 * The tiny slice of a pg Pool (or a test double) repositories need. Pool
 * satisfies it at runtime; the cast happens in `createIdentityService`.
 */
export interface Queryable {
  query(text: string, values?: unknown[]): Promise<{ rows: Record<string, unknown>[] }>;
}

interface UserRow {
  id: string;
  email: string;
  created_at: Date | string;
}

function iso(value: Date | string): string {
  return value instanceof Date ? value.toISOString() : new Date(value).toISOString();
}

function mapUser(row: Record<string, unknown>): User {
  const typed = row as unknown as UserRow;
  return {
    id: String(typed.id),
    email: String(typed.email),
    createdAt: iso(typed.created_at),
  };
}

function isUniqueViolation(error: unknown): boolean {
  return (
    typeof error === 'object' && error !== null && (error as { code?: unknown }).code === '23505'
  );
}

/** Postgres-backed accounts. */
export class PgUserRepository implements UserRepository {
  constructor(private readonly pool: Queryable) {}

  async create(email: string, passwordHash: string): Promise<User> {
    try {
      const result = await this.pool.query(
        `insert into users (email, password_hash) values ($1, $2)
         returning id::text, email, created_at`,
        [email, passwordHash],
      );
      const row = result.rows[0];
      if (!row) throw new Error('users: insert returned no row');
      return mapUser(row);
    } catch (error) {
      if (isUniqueViolation(error)) {
        throw emailTaken();
      }
      throw error;
    }
  }

  async findByEmail(email: string): Promise<UserWithHash | null> {
    const result = await this.pool.query(
      `select id::text, email, password_hash, created_at
       from users where lower(email) = $1`,
      [email],
    );
    const row = result.rows[0];
    if (!row) return null;
    return { user: mapUser(row), passwordHash: String(row['password_hash'] ?? '') };
  }

  async findByID(id: string): Promise<User | null> {
    const result = await this.pool.query(
      `select id::text, email, created_at from users where id = $1`,
      [id],
    );
    const row = result.rows[0];
    return row ? mapUser(row) : null;
  }
}

/** Builds a repository against a pg Pool (or a test double). */
export function createUserRepository(pool: Pool | Queryable): UserRepository {
  return new PgUserRepository(pool as Queryable);
}
