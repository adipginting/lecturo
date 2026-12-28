import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  ANTHROPIC_PREFIXES,
  KIMI_PREFIXES,
  OPENAI_PREFIXES,
  supportsVision,
  type VisionOverrides,
} from './vision';

interface VisionCase {
  name: string;
  provider: string;
  model: string;
  overrides: Record<string, boolean>;
  expected: boolean;
}

interface VisionFixture {
  schemaVersion: number;
  rules: {
    openaiPrefixes: string[];
    anthropicPrefixes: string[];
    kimiPrefixes: string[];
  };
  cases: VisionCase[];
}

const fixture = loadFixture<VisionFixture>('vision.json');

describe('vision capability', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  it('keeps its prefix lists in step with the fixture', () => {
    expect(OPENAI_PREFIXES).toEqual(fixture.rules.openaiPrefixes);
    expect(ANTHROPIC_PREFIXES).toEqual(fixture.rules.anthropicPrefixes);
    expect(KIMI_PREFIXES).toEqual(fixture.rules.kimiPrefixes);
  });

  for (const testCase of fixture.cases) {
    it(testCase.name, () => {
      expect(
        supportsVision(testCase.provider, testCase.model, testCase.overrides as VisionOverrides),
      ).toBe(testCase.expected);
    });
  }

  it('matches the default rule when no override is stored', () => {
    expect(supportsVision('openai', 'gpt-4o')).toBe(true);
    expect(supportsVision('deepseek', 'deepseek-chat')).toBe(false);
    expect(supportsVision('lecturo', 'anything')).toBe(true);
    expect(supportsVision('OpenAI', ' GPT-4o-MINI ')).toBe(true);
  });
});
