/**
 * Per-provider vision defaults and per-model overrides.
 *
 * Pinned by `spec/fixtures/vision.json`.
 */

export const OPENAI_PREFIXES = ['gpt-4o', 'gpt-4.1', 'gpt-5'] as const;
export const ANTHROPIC_PREFIXES = ['claude-3', 'claude-sonnet-4', 'claude-opus-4'] as const;
export const KIMI_PREFIXES = ['kimi-k2'] as const;

/** Stored overrides keyed by the exact `"{provider}/{model}"` string. */
export type VisionOverrides = Readonly<Record<string, boolean>>;

function anyPrefix(model: string, prefixes: readonly string[]): boolean {
  return prefixes.some((prefix) => model.startsWith(prefix));
}

function openaiVision(model: string): boolean {
  return anyPrefix(model, OPENAI_PREFIXES);
}

function anthropicVision(model: string): boolean {
  return anyPrefix(model, ANTHROPIC_PREFIXES);
}

function kimiVision(model: string): boolean {
  if (anyPrefix(model, KIMI_PREFIXES)) return true;
  return model.startsWith('moonshot-v1-') && model.includes('vision');
}

/** The provider rule alone, ignoring stored overrides. Input must be normalized. */
function providerDefault(provider: string, model: string): boolean {
  switch (provider) {
    case 'openai':
      return openaiVision(model);
    case 'anthropic':
      return anthropicVision(model);
    case 'kimi':
      return kimiVision(model);
    case 'openrouter': {
      const slash = model.indexOf('/');
      const remainder = slash >= 0 ? model.slice(slash + 1) : model;
      return openaiVision(remainder) || anthropicVision(remainder) || kimiVision(remainder);
    }
    // Lecturo Cloud always accepts images, whatever model id is behind it.
    case 'lecturo':
      return true;
    default:
      return false;
  }
}

/**
 * Whether `provider` / `model` is vision-capable.
 *
 * A stored override for the exact `"{provider}/{model}"` key wins in both
 * directions. Otherwise the model id is trimmed and lowercased before the
 * provider rule is applied.
 */
export function supportsVision(
  provider: string,
  model: string,
  overrides: VisionOverrides = {},
): boolean {
  const key = `${provider}/${model}`;
  if (Object.prototype.hasOwnProperty.call(overrides, key)) {
    return overrides[key] === true;
  }

  const normalizedProvider = provider.trim().toLowerCase();
  const normalizedModel = model.trim().toLowerCase();
  return providerDefault(normalizedProvider, normalizedModel);
}
