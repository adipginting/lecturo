/**
 * Model context windows and the compaction budget derived from them.
 *
 * Pinned by `spec/fixtures/context-budget.json`.
 */

/** Room kept for the reply the next call will ask for. */
export const RESERVED_OUTPUT = 4000;
/** Safety margin applied to the remaining window. */
export const SAFETY = 0.85;
/** The smallest budget a known model may receive. */
export const MIN_BUDGET = 2000;
/** The largest budget a known model may receive. */
export const MAX_BUDGET = 32000;
/** The budget for a model we do not recognise. */
export const DEFAULT_BUDGET = 8000;

export interface ModelWindow {
  readonly pattern: string;
  readonly window: number;
}

/** Known windows in match order: lowercase substring, first match wins. */
export const MODEL_WINDOWS: readonly ModelWindow[] = [
  { pattern: 'moonshot-v1-128k', window: 128000 },
  { pattern: 'moonshot-v1-32k', window: 32000 },
  { pattern: 'moonshot-v1-8k', window: 8000 },
  { pattern: 'moonshot', window: 8000 },
  { pattern: 'gpt-4.1', window: 1000000 },
  { pattern: 'gpt-4o', window: 128000 },
  { pattern: 'o3', window: 200000 },
  { pattern: 'o4', window: 200000 },
  { pattern: 'claude', window: 200000 },
  { pattern: 'deepseek', window: 64000 },
  { pattern: 'gemini', window: 1000000 },
];

/** The context window of `model`, or `null` when no known pattern matches. */
export function windowFor(model: string): number | null {
  const name = model.toLowerCase();
  const match = MODEL_WINDOWS.find((candidate) => name.includes(candidate.pattern));
  return match ? match.window : null;
}

/**
 * The compaction budget for `model`.
 *
 * A positive `override` wins outright. Otherwise a known window yields
 * `clamp(floor((window - RESERVED_OUTPUT) * SAFETY), MIN_BUDGET, MAX_BUDGET)`,
 * and an unknown model yields `DEFAULT_BUDGET`.
 */
export function contextBudget(model: string, override?: number | null): number {
  if (typeof override === 'number' && override > 0) return override;

  const window = windowFor(model);
  if (window === null) return DEFAULT_BUDGET;

  const available = window - RESERVED_OUTPUT;
  const scaled = Math.floor(available * SAFETY);
  return Math.min(MAX_BUDGET, Math.max(MIN_BUDGET, scaled));
}
