// @vitest-environment node
import { describe, expect, it } from 'vitest';
import { hashPassword, InvalidPasswordHashError, verifyPassword } from './passwords';

// Reference Argon2id PHC vectors
// (argon2id, m=65536 KiB, t=1, p=4, salt 16, key 32, PHC with raw std base64).
const GO_HASH_LONG =
  '$argon2id$v=19$m=65536,t=1,p=4$yYfykX0wYO3J+RXbtNwI/g$czoUKUFYDarSFPyrM/b5b1V6INigif+jgiiIlEXCLko';
const GO_HASH_PHRASE =
  '$argon2id$v=19$m=65536,t=1,p=4$VIy5M/gX2JZPQTiYofXTKg$h5ZRmcRtg9rpg0PU2txItCO5WxjAPwmUogxGb5bQE70';
const GO_PASSWORD_LONG = 'a-long-enough-password';
const GO_PASSWORD_PHRASE = 'correct horse battery staple';

function decodeRaw(value: string): Buffer {
  return Buffer.from(value, 'base64');
}

describe('hashPassword', () => {
  it('emits the PHC format and parameters', async () => {
    const encoded = await hashPassword('a-long-enough-password');
    const parts = encoded.split('$');
    expect(parts).toHaveLength(6);
    expect(parts[0]).toBe('');
    expect(parts[1]).toBe('argon2id');
    expect(parts[2]).toBe('v=19');
    expect(parts[3]).toBe('m=65536,t=1,p=4');
    expect(parts[4]).toMatch(/^[A-Za-z0-9+/]{22}$/);
    expect(parts[5]).toMatch(/^[A-Za-z0-9+/]{43}$/);
    expect(decodeRaw(parts[4] as string)).toHaveLength(16);
    expect(decodeRaw(parts[5] as string)).toHaveLength(32);
  });

  it('uses a fresh random salt per hash', async () => {
    const first = await hashPassword('a-long-enough-password');
    const second = await hashPassword('a-long-enough-password');
    expect(first).not.toBe(second);
    expect(first.split('$')[4]).not.toBe(second.split('$')[4]);
  });

  it('produces hashes verifyPassword accepts, and rejects a wrong password', async () => {
    const encoded = await hashPassword('correct horse battery staple');
    await expect(verifyPassword(encoded, 'correct horse battery staple')).resolves.toBe(true);
    await expect(verifyPassword(encoded, 'correct horse battery stapl')).resolves.toBe(false);
    await expect(verifyPassword(encoded, '')).resolves.toBe(false);
  });
});

describe('verifyPassword', () => {
  it('verifies reference hashes', async () => {
    await expect(verifyPassword(GO_HASH_LONG, GO_PASSWORD_LONG)).resolves.toBe(true);
    await expect(verifyPassword(GO_HASH_PHRASE, GO_PASSWORD_PHRASE)).resolves.toBe(true);
    await expect(verifyPassword(GO_HASH_LONG, 'wrong-password')).resolves.toBe(false);
    await expect(verifyPassword(GO_HASH_PHRASE, 'a-long-enough-password')).resolves.toBe(false);
  });

  it.each([
    ['empty', ''],
    ['garbage', 'not-a-hash'],
    ['wrong algorithm', GO_HASH_LONG.replace('argon2id', 'argon2i')],
    ['wrong version', GO_HASH_LONG.replace('v=19', 'v=18')],
    ['missing fields', '$argon2id$v=19$m=65536,t=1,p=4$abc'],
    ['bad params', GO_HASH_LONG.replace('m=65536,t=1,p=4', 'm=abc,t=1,p=4')],
    ['p too large', GO_HASH_LONG.replace('p=4', 'p=300')],
    [
      'padded salt base64',
      GO_HASH_LONG.replace('yYfykX0wYO3J+RXbtNwI/g', 'yYfykX0wYO3J+RXbtNwI/g='),
    ],
    [
      'salt with invalid alphabet',
      GO_HASH_LONG.replace('yYfykX0wYO3J+RXbtNwI/g', 'yYfykX0wYO3J-RXbtNwI/g'),
    ],
    [
      'hash with invalid alphabet',
      GO_HASH_LONG.replace(
        'czoUKUFYDarSFPyrM/b5b1V6INigif+jgiiIlEXCLko',
        'czoUKUFYDarSFPyrM_b5b1V6INigif+jgiiIlEXCLko',
      ),
    ],
  ])('throws InvalidPasswordHashError for %s', async (_label, encoded) => {
    await expect(verifyPassword(encoded, GO_PASSWORD_LONG)).rejects.toBeInstanceOf(
      InvalidPasswordHashError,
    );
  });

  it('accepts a hash with extra trailing Sscanf-style parameters', async () => {
    // The params parser stops after p=%d, so trailing text in the params field is ignored.
    const withTrailing = GO_HASH_LONG.replace('p=4', 'p=4,extra=1');
    await expect(verifyPassword(withTrailing, GO_PASSWORD_LONG)).resolves.toBe(true);
  });
});
