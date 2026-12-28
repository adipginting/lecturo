import {
  DEFAULT_PROVIDER,
  LECTURO_PROVIDER_ID,
  findProvider,
  providersInOrder,
  type Provider,
} from '../../domain/providers';
import { supportsVision } from '../../domain/vision';

/**
 * Provider catalogue resolution shared by settings and chat. The catalogue
 * itself (labels, default base URLs and models) lives in the shared domain
 * module; these helpers add the server-side projections the settings and chat
 * routes need.
 */

export const DEFAULT_PROVIDER_ID = DEFAULT_PROVIDER;

export function lookupProvider(id: string): Provider | undefined {
  return findProvider(id);
}

/** Whether a provider is advertised as image-capable. */
export function providerSupportsImages(provider: Provider): boolean {
  return supportsVision(provider.id, provider.defaultModel, {});
}

export function destinationFor(providerId: string): string {
  return providerId === LECTURO_PROVIDER_ID ? 'Lecturo relay' : 'Your key';
}

/** The canonical storage key for a per-model vision override (trimmed parts). */
export function visionOverrideKey(provider: string, model: string): string {
  return `${provider.trim()}/${model.trim()}`;
}

/**
 * Resolve a model's image capability: a stored override wins in both
 * directions, otherwise the shared provider/model-family rule applies.
 */
export function resolveVision(provider: string, model: string, override: boolean | null): boolean {
  if (override !== null) return override;
  return supportsVision(provider, model, {});
}

/**
 * The effective base URL for a provider with no stored override. Lecturo
 * Cloud resolves through `LECTURO_RELAY_URL`; every other provider uses its
 * catalogue URL (possibly empty for a stub provider).
 */
export function providerBaseUrl(providerId: string, relayUrl: string): string {
  const provider = findProvider(providerId);
  if (!provider) return '';
  if (provider.id === LECTURO_PROVIDER_ID) return relayUrl;
  return provider.defaultBaseUrl ?? '';
}

export function providerDefaultModel(providerId: string): string {
  return findProvider(providerId)?.defaultModel ?? '';
}

export interface ProviderStatus {
  readonly id: string;
  readonly label: string;
  readonly supportsImages: boolean;
  readonly supported: boolean;
  readonly configured: boolean;
}

export interface ProviderSettings {
  readonly provider: string;
  readonly baseUrl: string;
  readonly model: string;
  readonly hasKey: boolean;
  readonly modelSupportsImages: boolean;
  readonly destination: string;
  readonly providers: readonly ProviderStatus[];
}

export interface ProviderCredentials {
  readonly baseUrl: string;
  readonly model: string;
  readonly apiKey: string;
}

export interface ProviderUpdate {
  readonly provider: string;
  /** undefined leaves the stored value, "" clears it. */
  readonly baseUrl?: string;
  readonly model?: string;
  /** undefined leaves the key, "" clears it, any other value is sealed. */
  readonly apiKey?: string;
  /** undefined leaves the override, null clears it, true/false stores it. */
  readonly visionOverride?: boolean | null;
}

/** Builds the client-facing provider list with configured flags. */
export function providerStatuses(configured: ReadonlySet<string>): ProviderStatus[] {
  return providersInOrder().map((provider) => ({
    id: provider.id,
    label: provider.label,
    supportsImages: providerSupportsImages(provider),
    supported: provider.supported,
    configured: configured.has(provider.id),
  }));
}
