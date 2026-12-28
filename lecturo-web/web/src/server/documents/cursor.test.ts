// @vitest-environment node
import { describe, expect, it } from 'vitest';
import {
  decodeDocumentCursor,
  encodeDocumentCursor,
  isRfc3339Nano,
  rfc3339NanoFromDate,
} from './cursor';

describe('document cursor', () => {
  it('round-trips a timestamp with microsecond precision', () => {
    const encoded = encodeDocumentCursor('2026-12-28T12:34:56.123456Z', 'doc-1');
    expect(encoded).not.toContain('=');
    expect(decodeDocumentCursor(encoded)).toEqual({
      updatedAt: '2026-12-28T12:34:56.123456Z',
      id: 'doc-1',
    });
  });

  it('matches raw base64url of RFC3339Nano + "|" + id', () => {
    const raw = '2026-01-02T03:04:05.123Z|0190f00d-0000-7000-8000-000000000001';
    expect(
      encodeDocumentCursor('2026-01-02T03:04:05.123Z', '0190f00d-0000-7000-8000-000000000001'),
    ).toBe(Buffer.from(raw, 'utf8').toString('base64url'));
  });

  it('formats Dates as RFC3339Nano (no trailing zeros, no fraction when zero)', () => {
    expect(rfc3339NanoFromDate(new Date('2026-01-02T03:04:05.500Z'))).toBe(
      '2026-01-02T03:04:05.5Z',
    );
    expect(rfc3339NanoFromDate(new Date('2026-01-02T03:04:05.000Z'))).toBe('2026-01-02T03:04:05Z');
    expect(rfc3339NanoFromDate(new Date('2026-01-02T03:04:05.123Z'))).toBe(
      '2026-01-02T03:04:05.123Z',
    );
  });

  it('accepts RFC3339Nano values with offsets and without fractions', () => {
    expect(isRfc3339Nano('2026-01-02T03:04:05Z')).toBe(true);
    expect(isRfc3339Nano('2026-01-02T03:04:05.123456789+07:00')).toBe(true);
    expect(isRfc3339Nano('2026-02-29T00:00:00Z')).toBe(false);
    expect(isRfc3339Nano('2028-02-29T00:00:00Z')).toBe(true);
    expect(isRfc3339Nano('2026-13-01T00:00:00Z')).toBe(false);
    expect(isRfc3339Nano('2026-01-02 03:04:05Z')).toBe(false);
    expect(isRfc3339Nano('not-a-time')).toBe(false);
  });

  it('keeps an offset timestamp exactly as decoded', () => {
    const encoded = Buffer.from('2026-01-02T10:04:05+07:00|doc-2', 'utf8').toString('base64url');
    expect(decodeDocumentCursor(encoded)).toEqual({
      updatedAt: '2026-01-02T10:04:05+07:00',
      id: 'doc-2',
    });
  });

  it('rejects malformed cursors', () => {
    expect(() => decodeDocumentCursor('not a cursor!')).toThrow('library: bad cursor');
    expect(() => decodeDocumentCursor('a')).toThrow('library: bad cursor');
    expect(() =>
      decodeDocumentCursor(Buffer.from('no-separator', 'utf8').toString('base64url')),
    ).toThrow('library: bad cursor');
    expect(() =>
      decodeDocumentCursor(Buffer.from('not-a-time|doc', 'utf8').toString('base64url')),
    ).toThrow('library: bad cursor');
    expect(() => decodeDocumentCursor('abc=')).toThrow('library: bad cursor');
  });
});
