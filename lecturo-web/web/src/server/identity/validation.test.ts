// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  IdentityError,
  invalidCredentials,
  MIN_PASSWORD_LENGTH,
  normalizeEmail,
  validatePassword,
} from './validation';

describe('normalizeEmail', () => {
  it.each([
    ['Reader@Example.com', 'reader@example.com'],
    ['  reader@example.com  ', 'reader@example.com'],
    ['a@b', 'a@b'],
    ['a@b.c', 'a@b.c'],
    ['a@localhost', 'a@localhost'],
    ['a+b@example.com', 'a+b@example.com'],
    ['a_b-c@example.com', 'a_b-c@example.com'],
    ['a@-b.com', 'a@-b.com'],
    ['a@b-.com', 'a@b-.com'],
    ['a@b.c-d.com', 'a@b.c-d.com'],
    ['a@b_c.com', 'a@b_c.com'],
    ['ü@example.com', 'ü@example.com'],
    ['a@exämple.com', 'a@exämple.com'],
    ['a@127.0.0.1', 'a@127.0.0.1'],
    ['a@[127.0.0.1]', 'a@[127.0.0.1]'],
    ['a@b.com\n', 'a@b.com'],
  ])('accepts %j', (raw, expected) => {
    expect(normalizeEmail(raw)).toBe(expected);
  });

  it.each([
    '',
    '   ',
    'plainaddress',
    'a b@example.com',
    'a@@b.com',
    'a@b..com',
    '.a@b.com',
    'a.@b.com',
    'a..b@example.com',
    'a@b.c.',
    '"a b"@example.com',
    'Name <a@b.com>',
    '<a@b.com>',
    'a@b.com (comment)',
    'a@',
    '@b.com',
    'a@b.com,a@c.com',
    'a@b.com;',
    'a@b.com\r\nBcc: x@y.com',
    'a@b.com\x00',
  ])('rejects %j', (raw) => {
    expect(() => normalizeEmail(raw)).toThrow(IdentityError);
    try {
      normalizeEmail(raw);
    } catch (error) {
      expect((error as IdentityError).code).toBe('invalid_email');
    }
  });
});

describe('validatePassword', () => {
  it('requires at least 12 bytes', () => {
    expect(MIN_PASSWORD_LENGTH).toBe(12);
    expect(() => validatePassword('')).toThrow(IdentityError);
    expect(() => validatePassword('short')).toThrow(IdentityError);
    expect(() => validatePassword('12345678901')).toThrow(IdentityError);
    expect(() => validatePassword('123456789012')).not.toThrow();
    expect(() => validatePassword('a-long-enough-password')).not.toThrow();
  });

  it('counts UTF-8 bytes, not code points', () => {
    expect(() => validatePassword('é'.repeat(6))).not.toThrow(); // 12 bytes, 6 chars
    expect(() => validatePassword('é'.repeat(5))).toThrow(IdentityError); // 10 bytes
  });

  it('throws weak_password', () => {
    try {
      validatePassword('short');
      expect.unreachable();
    } catch (error) {
      expect(error).toBeInstanceOf(IdentityError);
      expect((error as IdentityError).code).toBe('weak_password');
    }
  });
});

describe('IdentityError', () => {
  it('carries the domain code', () => {
    const error = invalidCredentials();
    expect(error).toBeInstanceOf(Error);
    expect(error.code).toBe('invalid_credentials');
    expect(error.message).toBe('identity: wrong email or password');
  });
});
