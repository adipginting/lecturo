import { AnthropicClient } from './anthropic';
import { LlmUnsupportedProviderError } from './errors';
import { OpenAIClient } from './openai';
import type { LlmClient } from './types';

export * from './abort';
export * from './anthropic';
export * from './errors';
export * from './http';
export * from './openai';
export * from './sse';
export * from './types';

/** The providers that speak the OpenAI-compatible chat-completions API. */
export const OPENAI_COMPATIBLE_PROVIDERS = [
  'openai',
  'kimi',
  'openrouter',
  'deepseek',
  'lecturo',
] as const;

/** Returns the streaming client for a provider id. */
export function clientFor(providerId: string): LlmClient {
  switch (providerId) {
    case 'openai':
    case 'kimi':
    case 'openrouter':
    case 'deepseek':
    case 'lecturo':
      return new OpenAIClient();
    case 'anthropic':
      return new AnthropicClient();
    default:
      throw new LlmUnsupportedProviderError(providerId);
  }
}
