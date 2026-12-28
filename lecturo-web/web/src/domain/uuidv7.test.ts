import { describe, expect, it } from 'vitest';
import { hexToBytes, loadFixture } from '../test/fixtures';
import { UUIDV7_PATTERN, isUuidV7, uuidV7, uuidV7FromParts, uuidV7TimestampMillis } from './uuidv7';

interface GeneratorCase {
  name: string;
  unixMillis: number;
  random10Hex: string;
  expected: string;
}

interface UuidFixture {
  schemaVersion: number;
  rules: { format: string; ordering: string };
  generatorCases: GeneratorCase[];
  validPattern: string;
}

const fixture = loadFixture<UuidFixture>('uuidv7.json');

describe('UUIDv7', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
    expect(UUIDV7_PATTERN).toBe(fixture.validPattern);
  });

  for (const testCase of fixture.generatorCases) {
    it(testCase.name, () => {
      const uuid = uuidV7FromParts(testCase.unixMillis, hexToBytes(testCase.random10Hex));
      expect(uuid).toBe(testCase.expected);
      expect(isUuidV7(uuid)).toBe(true);
      expect(uuidV7TimestampMillis(uuid)).toBe(testCase.unixMillis);
    });
  }

  it('generates RFC 9562 version 7 UUIDs with random bits', () => {
    const first = uuidV7(1735689600000);
    const second = uuidV7(1735689600000);
    expect(isUuidV7(first)).toBe(true);
    expect(isUuidV7(second)).toBe(true);
    expect(first).not.toBe(second);
    expect(uuidV7TimestampMillis(first)).toBe(1735689600000);
  });

  it('sorts lexicographically by timestamp', () => {
    const zeros = new Uint8Array(10);
    const earlier = uuidV7FromParts(1700000000000, zeros);
    const later = uuidV7FromParts(1700000000001, zeros);
    expect(earlier < later).toBe(true);
  });

  it('rejects malformed values', () => {
    expect(isUuidV7('not-a-uuid')).toBe(false);
    expect(isUuidV7('018bcfe5-6800-6000-8000-000000000000')).toBe(false);
    expect(isUuidV7('018bcfe5-6800-7000-c000-000000000000')).toBe(false);
  });
});
