import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  DEFAULT_BUDGET,
  MAX_BUDGET,
  MIN_BUDGET,
  MODEL_WINDOWS,
  RESERVED_OUTPUT,
  SAFETY,
  contextBudget,
  windowFor,
} from './context-budget';

interface BudgetCase {
  name: string;
  model: string;
  override: number | null;
  window: number | null;
  budget: number;
}

interface BudgetFixture {
  schemaVersion: number;
  rules: {
    reservedOutput: number;
    safety: number;
    minBudget: number;
    maxBudget: number;
    defaultBudget: number;
  };
  modelWindows: { pattern: string; window: number }[];
  cases: BudgetCase[];
}

const fixture = loadFixture<BudgetFixture>('context-budget.json');

describe('context budget', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  it('keeps its rule constants in step with the fixture', () => {
    expect(fixture.rules.reservedOutput).toBe(RESERVED_OUTPUT);
    expect(fixture.rules.safety).toBe(SAFETY);
    expect(fixture.rules.minBudget).toBe(MIN_BUDGET);
    expect(fixture.rules.maxBudget).toBe(MAX_BUDGET);
    expect(fixture.rules.defaultBudget).toBe(DEFAULT_BUDGET);
    expect(MODEL_WINDOWS).toEqual(fixture.modelWindows);
  });

  for (const testCase of fixture.cases) {
    it(`${testCase.name}: window ${String(testCase.window)}, budget ${testCase.budget}`, () => {
      expect(windowFor(testCase.model)).toBe(testCase.window);
      expect(contextBudget(testCase.model, testCase.override)).toBe(testCase.budget);
    });
  }
});
