import { describe, expect, it } from 'vitest';
import { loadFixture } from '../test/fixtures';
import {
  DEFAULT_PROVIDER,
  LECTURO_PROVIDER_ID,
  PROVIDERS,
  PROVIDER_ORDER,
  baseUrl,
  defaultProvider,
  effectiveBaseUrl,
  findProvider,
  providersInOrder,
  type Provider,
} from './providers';

interface ProviderFixture {
  schemaVersion: number;
  rules: { defaultProvider: string; lecturoBaseUrl: string };
  defaultProvider: string;
  providerOrder: string[];
  providers: Provider[];
}

const fixture = loadFixture<ProviderFixture>('providers.json');

describe('provider catalog', () => {
  it('implements schema version 1 of the fixture', () => {
    expect(fixture.schemaVersion).toBe(1);
  });

  it('matches the canonical catalogue, order, and default', () => {
    expect(DEFAULT_PROVIDER).toBe(fixture.defaultProvider);
    expect(DEFAULT_PROVIDER).toBe(fixture.rules.defaultProvider);
    expect(PROVIDER_ORDER).toEqual(fixture.providerOrder);
    expect(PROVIDERS).toEqual(fixture.providers);
    expect(providersInOrder().map((provider) => provider.id)).toEqual(fixture.providerOrder);
    expect(defaultProvider().id).toBe(fixture.defaultProvider);
  });

  it('finds providers by id and resolves base URLs', () => {
    for (const provider of fixture.providers) {
      expect(findProvider(provider.id)).toEqual(provider);
    }
    expect(findProvider('not-a-provider')).toBeUndefined();

    const lecturo = findProvider(LECTURO_PROVIDER_ID)!;
    expect(lecturo.defaultBaseUrl).toBeNull();
    expect(baseUrl('lecturo', null)).toBeNull();
    expect(baseUrl('lecturo', 'https://cloud.example')).toBe('https://cloud.example');
    expect(baseUrl('openai', null)).toBe('https://api.openai.com/v1');
    expect(baseUrl('copilot', null)).toBe('');
    expect(baseUrl('not-a-provider', 'https://cloud.example')).toBeNull();
    expect(effectiveBaseUrl(lecturo, null)).toBeNull();
  });
});
