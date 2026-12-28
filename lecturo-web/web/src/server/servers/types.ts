/**
 * Calibre/Zotero connection settings (domain `settings.Servers` and
 * `settings.ServerCredentials`): secrets are write-only and only their
 * presence is part of the client-facing settings view.
 */

/** The client-facing view of Calibre/Zotero settings; secrets never appear here. */
export interface ServerSettings {
  readonly calibreUrl: string;
  readonly calibreUser: string;
  readonly hasCalibrePassword: boolean;
  readonly zoteroUserId: string;
  readonly hasZoteroKey: boolean;
}

/** Decrypted Calibre/Zotero values for server-side calls. */
export interface ServerCredentials {
  readonly calibreUrl: string;
  readonly calibreUser: string;
  readonly calibrePassword: string;
  readonly zoteroUserId: string;
  readonly zoteroApiKey: string;
}

/**
 * The writable fields. `undefined` leaves a field unchanged; `""` clears it
 * (and clears a stored secret without needing an encryption key).
 */
export interface ServerSettingsUpdate {
  readonly calibreUrl?: string;
  readonly calibreUser?: string;
  readonly calibrePassword?: string;
  readonly zoteroUserId?: string;
  readonly zoteroApiKey?: string;
}

/** No encryption key is configured, so a secret cannot be sealed/opened. */
export class EncryptionUnavailableError extends Error {
  constructor(message = 'settings: encryption key not configured') {
    super(message);
    this.name = 'EncryptionUnavailableError';
  }
}

/** The persistence port the server-settings use cases depend on. */
export interface ServerSettingsRepository {
  get(userId: string): Promise<ServerSettings>;
  save(userId: string, update: ServerSettingsUpdate): Promise<ServerSettings>;
  credentials(userId: string): Promise<ServerCredentials>;
}
