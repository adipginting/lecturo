import { randomBytes } from 'node:crypto';
import { hash as argon2Hash, verify as argon2Verify } from '@node-rs/argon2';
import type { Algorithm } from '@node-rs/argon2';

/**
 * Argon2id password hashing: PHC string with raw-standard base64 salt and key,
 * 64 MiB, 1 pass, parallelism 4, 16-byte salt, 32-byte key.
 */

export const ARGON_MEMORY_KIB = 64 * 1024;
export const ARGON_ITERATIONS = 1;
export const ARGON_PARALLELISM = 4;
export const ARGON_SALT_LENGTH = 16;
export const ARGON_KEY_LENGTH = 32;
const ARGON_VERSION = 19;
/** @node-rs/argon2's `Algorithm.Argon2id` (the runtime enum is a const enum). */
const ARGON2ID = 2 as Algorithm;

/** The stored hash is malformed. */
export class InvalidPasswordHashError extends Error {
  constructor() {
    super('auth: invalid password hash');
    this.name = 'InvalidPasswordHashError';
  }
}

export async function hashPassword(password: string): Promise<string> {
  const salt = randomBytes(ARGON_SALT_LENGTH);
  return argon2Hash(password, {
    algorithm: ARGON2ID,
    memoryCost: ARGON_MEMORY_KIB,
    timeCost: ARGON_ITERATIONS,
    parallelism: ARGON_PARALLELISM,
    outputLen: ARGON_KEY_LENGTH,
    salt,
  });
}

const RAW_STD_BASE64 = /^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2,3})?$/;

function decodeRawStdBase64(value: string): Buffer | null {
  if (value.length === 0 || value.length % 4 === 1 || !RAW_STD_BASE64.test(value)) return null;
  const decoded = Buffer.from(value, 'base64');
  return decoded.toString('base64').replace(/=+$/, '') === value ? decoded : null;
}

/**
 * Validates the PHC structure and returns the canonical PHC string (trailing
 * text in the version/parameter fields is ignored, so native verification
 * gets a clean encoding of the same parameters).
 */
function parseHash(encoded: string): string {
  const parts = encoded.split('$');
  if (parts.length !== 6 || parts[1] !== 'argon2id') {
    throw new InvalidPasswordHashError();
  }

  const version = /^v=(\d+)/.exec(parts[2] ?? '');
  if (!version || Number(version[1]) !== ARGON_VERSION) {
    throw new InvalidPasswordHashError();
  }

  const params = /^m=(\d+),t=(\d+),p=(\d+)/.exec(parts[3] ?? '');
  if (!params) throw new InvalidPasswordHashError();
  const memory = Number(params[1]);
  const iterations = Number(params[2]);
  const parallelism = Number(params[3]);
  if (
    !Number.isSafeInteger(memory) ||
    memory > 0xffffffff ||
    !Number.isSafeInteger(iterations) ||
    iterations > 0xffffffff ||
    !Number.isSafeInteger(parallelism) ||
    parallelism > 255
  ) {
    throw new InvalidPasswordHashError();
  }

  if (decodeRawStdBase64(parts[4] ?? '') === null) throw new InvalidPasswordHashError();
  if (decodeRawStdBase64(parts[5] ?? '') === null) throw new InvalidPasswordHashError();

  return `$argon2id$v=${ARGON_VERSION}$m=${memory},t=${iterations},p=${parallelism}$${parts[4]}$${parts[5]}`;
}

/**
 * Reports whether `password` matches `encoded`. Throws InvalidPasswordHashError
 * for a malformed stored hash; returns false for a well-formed hash that does
 * not match.
 */
export async function verifyPassword(encoded: string, password: string): Promise<boolean> {
  const canonical = parseHash(encoded);
  try {
    return await argon2Verify(canonical, password);
  } catch {
    // Native verification rejects some hashes its PHC parser considers invalid.
    throw new InvalidPasswordHashError();
  }
}

export interface PasswordHasher {
  hash(password: string): Promise<string>;
  verify(encoded: string, password: string): Promise<boolean>;
}

/** Argon2id adapter for the PasswordHasher port. */
export const argon2PasswordHasher: PasswordHasher = {
  hash: hashPassword,
  verify: verifyPassword,
};
