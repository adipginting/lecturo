import { createCipheriv, createDecipheriv, randomBytes } from 'node:crypto';

/**
 * AES-256-GCM sealing of small secrets: `nonce(12) || ciphertext || tag(16)`,
 * no AAD. The layout is byte-compatible with secrets stored before the cutover.
 */

const KEY_BYTES = 32;
const NONCE_BYTES = 12;
const TAG_BYTES = 16;

export class SecretboxError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'SecretboxError';
  }
}

const STD_BASE64 = /^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2}==|[A-Za-z0-9+/]{3}=)?$/;
const RAW_STD_BASE64 = /^(?:[A-Za-z0-9+/]{4})*(?:[A-Za-z0-9+/]{2,3})?$/;
const HEX = /^[0-9a-fA-F]+$/;

function decodeStdBase64(value: string): Buffer | null {
  if (value.length === 0 || value.length % 4 !== 0 || !STD_BASE64.test(value)) return null;
  const decoded = Buffer.from(value, 'base64');
  // Node's decoder is lenient; standard base64 is strict. Reject non-canonical input.
  return decoded.toString('base64') === value ? decoded : null;
}

function decodeRawStdBase64(value: string): Buffer | null {
  if (value.length === 0 || value.length % 4 === 1 || !RAW_STD_BASE64.test(value)) return null;
  const decoded = Buffer.from(value, 'base64');
  return decoded.toString('base64').replace(/=+$/, '') === value ? decoded : null;
}

/**
 * Parses a key encoded as standard/raw base64 or hex (32 bytes):
 * `openssl rand -base64 32` or `openssl rand -hex 32`.
 */
export function parseKey(encoded: string): Buffer {
  const value = encoded.trim();
  if (value === '') throw new SecretboxError('secretbox: empty key');

  const std = decodeStdBase64(value);
  if (std !== null && std.length === KEY_BYTES) return std;

  const raw = decodeRawStdBase64(value);
  if (raw !== null && raw.length === KEY_BYTES) return raw;

  if (value.length % 2 === 0 && HEX.test(value)) {
    const hex = Buffer.from(value, 'hex');
    if (hex.length === KEY_BYTES) return hex;
  }

  throw new SecretboxError('secretbox: key must be 32 bytes encoded as base64 or hex');
}

export class Secretbox {
  private readonly key: Buffer;

  constructor(key: Uint8Array) {
    if (key.length !== KEY_BYTES) {
      throw new SecretboxError(`secretbox: key must be 32 bytes, got ${key.length}`);
    }
    this.key = Buffer.from(key);
  }

  static fromEncoded(encoded: string): Secretbox {
    return new Secretbox(parseKey(encoded));
  }

  /** Encrypts plaintext; returns random nonce || ciphertext || GCM tag. */
  seal(plaintext: Uint8Array): Buffer {
    const nonce = randomBytes(NONCE_BYTES);
    const cipher = createCipheriv('aes-256-gcm', this.key, nonce);
    const ciphertext = Buffer.concat([cipher.update(plaintext), cipher.final()]);
    return Buffer.concat([nonce, ciphertext, cipher.getAuthTag()]);
  }

  /** Decrypts a value produced by Seal. */
  open(sealed: Uint8Array): Buffer {
    const data = Buffer.from(sealed);
    if (data.length < NONCE_BYTES) {
      throw new SecretboxError('secretbox: ciphertext too short');
    }
    if (data.length < NONCE_BYTES + TAG_BYTES) {
      throw new SecretboxError('secretbox: open: cipher: message authentication failed');
    }
    const nonce = data.subarray(0, NONCE_BYTES);
    const tag = data.subarray(data.length - TAG_BYTES);
    const ciphertext = data.subarray(NONCE_BYTES, data.length - TAG_BYTES);
    const decipher = createDecipheriv('aes-256-gcm', this.key, nonce);
    decipher.setAuthTag(tag);
    try {
      return Buffer.concat([decipher.update(ciphertext), decipher.final()]);
    } catch {
      throw new SecretboxError('secretbox: open: cipher: message authentication failed');
    }
  }
}
