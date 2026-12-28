import type { ProviderCredentials, ProviderSettings, ProviderUpdate } from './catalog';
import type { ProviderRepository } from './store';

/** Provider use cases: delegates to the port. */
export class ProviderService {
  constructor(private readonly repository: ProviderRepository) {}

  get(userId: string): Promise<ProviderSettings> {
    return this.repository.get(userId);
  }

  save(userId: string, update: ProviderUpdate): Promise<ProviderSettings> {
    return this.repository.save(userId, update);
  }

  credentials(userId: string, providerId: string): Promise<ProviderCredentials> {
    return this.repository.credentials(userId, providerId);
  }

  models(
    providerId: string,
    baseUrl: string,
    apiKey: string,
    signal?: AbortSignal,
  ): Promise<string[]> {
    return this.repository.models(providerId, baseUrl, apiKey, signal);
  }

  visionOverride(userId: string, key: string): Promise<boolean | null> {
    return this.repository.visionOverride(userId, key);
  }

  setVisionOverride(userId: string, key: string, supports: boolean | null): Promise<void> {
    return this.repository.setVisionOverride(userId, key, supports);
  }
}
