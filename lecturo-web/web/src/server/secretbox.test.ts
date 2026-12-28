// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { parseKey, Secretbox, SecretboxError } from './secretbox';

// Reference AES-256-GCM vectors with
// key bytes 0x00..0x1f, nonce 0xa0..0xab and plaintext below.
const KEY_B64 = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=';
const KEY_B64_RAW = 'AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8';
const KEY_HEX = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f';
const GO_PLAINTEXT = 'sk-test-provider-key-123';
const GO_SEALED_HEX =
  'a0a1a2a3a4a5a6a7a8a9aaab9573515920b876921217e8a56e1ea5ac5dc73c69bf86705f43a82eca2f95b2d819c3f2cd6ab62428';
const GO_NONCE_HEX = 'a0a1a2a3a4a5a6a7a8a9aaab';
const EXPECTED_KEY = Buffer.from(Array.from({ length: 32 }, (_, index) => index));

describe('parseKey', () => {
  it.each([
    ['standard base64', KEY_B64],
    ['raw base64', KEY_B64_RAW],
    ['lower-case hex', KEY_HEX],
    ['upper-case hex', KEY_HEX.toUpperCase()],
  ])('accepts %s', (_label, encoded) => {
    expect(parseKey(encoded)).toEqual(EXPECTED_KEY);
  });

  it('trims surrounding whitespace', () => {
    expect(parseKey(`  ${KEY_B64}\n`)).toEqual(EXPECTED_KEY);
  });

  it('decodes raw base64 before hex', () => {
    // 64 hex characters are also valid standard base64 (48 bytes), so the
    // length check must reject the base64 reading and fall through to hex.
    expect(parseKey(KEY_HEX).toString('hex')).toBe(KEY_HEX);
  });

  it.each([
    ['empty', ''],
    ['whitespace only', '   '],
    ['not base64 or hex', 'not-a-key!!'],
    ['base64 of 31 bytes', Buffer.alloc(31, 1).toString('base64')],
    ['base64 of 33 bytes', Buffer.alloc(33, 1).toString('base64')],
    ['raw base64 of 16 bytes', Buffer.alloc(16, 1).toString('base64url')],
    ['hex of 16 bytes', '00'.repeat(16)],
    ['hex of 33 bytes', '00'.repeat(33)],
    ['odd-length hex', '0'.repeat(63)],
  ])('rejects %s', (_label, encoded) => {
    expect(() => parseKey(encoded)).toThrow(SecretboxError);
  });
});

describe('Secretbox', () => {
  it('decodes previously sealed output and exposes the nonce prefix', () => {
    const box = new Secretbox(parseKey(KEY_B64));
    const sealed = Buffer.from(GO_SEALED_HEX, 'hex');
    expect(sealed.subarray(0, 12).toString('hex')).toBe(GO_NONCE_HEX);
    expect(box.open(sealed).toString('utf8')).toBe(GO_PLAINTEXT);
  });

  it('seals in the stored layout: 12-byte nonce || ciphertext || 16-byte tag', () => {
    const box = new Secretbox(parseKey(KEY_HEX));
    const sealed = box.seal(Buffer.from(GO_PLAINTEXT, 'utf8'));
    expect(sealed.length).toBe(12 + Buffer.byteLength(GO_PLAINTEXT) + 16);
    expect(box.open(sealed).toString('utf8')).toBe(GO_PLAINTEXT);
  });

  it('uses a fresh random nonce per seal', () => {
    const box = new Secretbox(parseKey(KEY_B64_RAW));
    const first = box.seal(Buffer.from('same secret'));
    const second = box.seal(Buffer.from('same secret'));
    expect(first.subarray(0, 12).equals(second.subarray(0, 12))).toBe(false);
    expect(first.equals(second)).toBe(false);
  });

  it('round-trips empty and binary plaintext', () => {
    const box = new Secretbox(EXPECTED_KEY);
    expect(box.open(box.seal(Buffer.alloc(0))).length).toBe(0);
    const binary = Buffer.from(Array.from({ length: 256 }, (_, index) => index));
    expect(box.open(box.seal(binary)).equals(binary)).toBe(true);
  });

  it('rejects tampered ciphertext, tags and nonces', () => {
    const box = new Secretbox(EXPECTED_KEY);
    const sealed = box.seal(Buffer.from('provider key'));
    for (const index of [0, 11, 12, sealed.length - 17, sealed.length - 1]) {
      const tampered = Buffer.from(sealed);
      tampered[index] = (tampered[index] as number) ^ 0x01;
      expect(() => box.open(tampered)).toThrow(SecretboxError);
    }
  });

  it('rejects a different key', () => {
    const sealed = new Secretbox(EXPECTED_KEY).seal(Buffer.from('x'));
    const otherKey = Buffer.from(EXPECTED_KEY);
    otherKey[0] = 0xff;
    expect(() => new Secretbox(otherKey).open(sealed)).toThrow(SecretboxError);
  });

  it('reports short ciphertexts', () => {
    const box = new Secretbox(EXPECTED_KEY);
    expect(() => box.open(Buffer.alloc(0))).toThrow('secretbox: ciphertext too short');
    expect(() => box.open(Buffer.alloc(11, 1))).toThrow('secretbox: ciphertext too short');
    expect(() => box.open(Buffer.alloc(12, 1))).toThrow(
      'secretbox: open: cipher: message authentication failed',
    );
    expect(() => box.open(Buffer.alloc(27, 1))).toThrow(
      'secretbox: open: cipher: message authentication failed',
    );
  });

  it('requires a 32-byte key', () => {
    expect(() => new Secretbox(Buffer.alloc(31))).toThrow(
      'secretbox: key must be 32 bytes, got 31',
    );
    expect(() => new Secretbox(Buffer.alloc(33))).toThrow(
      'secretbox: key must be 32 bytes, got 33',
    );
  });
});
