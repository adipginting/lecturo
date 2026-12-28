import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  FROM_MESSAGE_LENGTH,
  MAX_LENGTH,
  UNTITLED,
  normalizeTitle,
  titleFromMessage,
} from './conversation-title';

interface TitleCase {
  name: string;
  input: string;
  normalize: string | null;
  fromMessage: string | null;
}

interface TitleFixture {
  schemaVersion: number;
  rules: {
    untitled: string;
    maxLength: number;
    fromMessageLength: number;
  };
  cases: TitleCase[];
}

const fixture = loadFixture<TitleFixture>('conversation-title.json');

describe('conversation titles', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  it('keeps its rule constants in step with the fixture', () => {
    expect(fixture.rules.untitled).toBe(UNTITLED);
    expect(fixture.rules.maxLength).toBe(MAX_LENGTH);
    expect(fixture.rules.fromMessageLength).toBe(FROM_MESSAGE_LENGTH);
  });

  for (const testCase of fixture.cases) {
    it(`${testCase.name}: normalize`, () => {
      expect(normalizeTitle(testCase.input)).toBe(testCase.normalize);
    });

    it(`${testCase.name}: fromMessage`, () => {
      expect(titleFromMessage(testCase.input)).toBe(testCase.fromMessage);
    });
  }

  it('treats missing input as nothing to name', () => {
    expect(normalizeTitle(null)).toBeNull();
    expect(titleFromMessage(undefined)).toBeNull();
  });
});
