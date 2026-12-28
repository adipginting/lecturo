/**
 * Provider catalogue, picker order, defaults, and base URLs.
 *
 * Pinned by `spec/fixtures/providers.json`.
 */

/** The provider a fresh installation starts on. */
export const DEFAULT_PROVIDER = 'deepseek';

/** The canonical picker order. */
export const PROVIDER_ORDER = [
  'openai',
  'kimi',
  'openrouter',
  'deepseek',
  'anthropic',
  'lecturo',
  'copilot',
] as const;

/** Lecturo Cloud's base URL is deployment/user configuration, never a constant. */
export const LECTURO_PROVIDER_ID = 'lecturo';

export interface Provider {
  readonly id: string;
  readonly label: string;
  readonly defaultBaseUrl: string | null;
  readonly defaultModel: string;
  readonly requiresKey: boolean;
  readonly supported: boolean;
  readonly anthropic: boolean;
}

export const PROVIDERS: readonly Provider[] = [
  {
    id: 'openai',
    label: 'OpenAI',
    defaultBaseUrl: 'https://api.openai.com/v1',
    defaultModel: 'gpt-4o-mini',
    requiresKey: true,
    supported: true,
    anthropic: false,
  },
  {
    id: 'kimi',
    label: 'Kimi',
    defaultBaseUrl: 'https://api.moonshot.ai/v1',
    defaultModel: 'moonshot-v1-8k',
    requiresKey: true,
    supported: true,
    anthropic: false,
  },
  {
    id: 'openrouter',
    label: 'OpenRouter',
    defaultBaseUrl: 'https://openrouter.ai/api/v1',
    defaultModel: 'openai/gpt-4o-mini',
    requiresKey: true,
    supported: true,
    anthropic: false,
  },
  {
    id: 'deepseek',
    label: 'DeepSeek',
    defaultBaseUrl: 'https://api.deepseek.com',
    defaultModel: 'deepseek-chat',
    requiresKey: true,
    supported: true,
    anthropic: false,
  },
  {
    id: 'anthropic',
    label: 'Anthropic Claude',
    defaultBaseUrl: 'https://api.anthropic.com',
    defaultModel: 'claude-sonnet-4-5',
    requiresKey: true,
    supported: true,
    anthropic: true,
  },
  {
    id: 'lecturo',
    label: 'Lecturo Cloud',
    defaultBaseUrl: null,
    defaultModel: 'lecturo-cloud',
    requiresKey: false,
    supported: true,
    anthropic: false,
  },
  {
    id: 'copilot',
    label: 'GitHub Copilot',
    defaultBaseUrl: '',
    defaultModel: '',
    requiresKey: false,
    supported: false,
    anthropic: false,
  },
];

/** Find a provider by its canonical id. */
export function findProvider(id: string): Provider | undefined {
  return PROVIDERS.find((provider) => provider.id === id);
}

/** The default provider entry. */
export function defaultProvider(): Provider {
  const provider = findProvider(DEFAULT_PROVIDER);
  if (!provider)
    throw new Error(`The canonical default provider "${DEFAULT_PROVIDER}" is missing.`);
  return provider;
}

/** The catalogue in canonical picker order. */
export function providersInOrder(): Provider[] {
  return PROVIDER_ORDER.map((id) => findProvider(id)).filter(
    (provider): provider is Provider => provider !== undefined,
  );
}

/**
 * The effective base URL for `provider`.
 *
 * Lecturo Cloud has no fixture URL: it comes from deployment configuration or
 * user settings. Every other provider uses its catalogue URL, which may be an
 * empty string for a stub provider.
 */
export function effectiveBaseUrl(provider: Provider, lecturoBaseUrl: string | null): string | null {
  return provider.id === LECTURO_PROVIDER_ID ? lecturoBaseUrl : provider.defaultBaseUrl;
}

/** Convenience lookup by provider id, resolving the Lecturo Cloud URL. */
export function baseUrl(providerId: string, lecturoBaseUrl: string | null): string | null {
  const provider = findProvider(providerId);
  return provider ? effectiveBaseUrl(provider, lecturoBaseUrl) : null;
}
