import { useSyncExternalStore } from 'react';
import { readStorage, writeStorage } from './storage';

export type Locale = 'en' | 'id';

export const DEFAULT_LOCALE: Locale = 'en';

/**
 * Runtime strings. English ships now; Indonesian is one dictionary away and can
 * be selected without a rebuild.
 */
export const DICTIONARIES: Record<Locale, Record<string, string>> = {
  en: {
    'nav.library': 'Library',
    'nav.saved': 'Saved',
    'nav.chats': 'Chats',
    'nav.settings': 'Settings',
    'app.tag': 'Read · Save · Ask',
    'provider.label': 'CHAT PROVIDER',
  },
  id: {
    'nav.library': 'Perpustakaan',
    'nav.saved': 'Tersimpan',
    'nav.chats': 'Obrolan',
    'nav.settings': 'Pengaturan',
    'app.tag': 'Baca · Simpan · Tanya',
    'provider.label': 'PENYEDIA OBROLAN',
  },
};

export function isLocale(value: unknown): value is Locale {
  return value === 'en' || value === 'id';
}

export function translate(locale: Locale, key: string): string {
  return DICTIONARIES[locale][key] ?? DICTIONARIES.en[key] ?? key;
}

/** Pick the stored locale, else Indonesian for an `id`-* browser, else English. */
export function detectLocale(stored: string | null, browserLanguage: string | undefined): Locale {
  if (isLocale(stored)) return stored;
  return browserLanguage?.toLowerCase().startsWith('id') ? 'id' : DEFAULT_LOCALE;
}

function initialLocale(): Locale {
  const browser =
    typeof navigator !== 'undefined' && typeof navigator.language === 'string'
      ? navigator.language
      : undefined;
  return detectLocale(readStorage('lecturo.locale'), browser);
}

export class I18nStore {
  private current: Locale;
  private readonly listeners = new Set<() => void>();

  constructor(locale: Locale = initialLocale()) {
    this.current = locale;
  }

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  getSnapshot = (): Locale => this.current;

  getServerSnapshot = (): Locale => DEFAULT_LOCALE;

  setLocale(locale: Locale): void {
    if (locale === this.current) return;
    this.current = locale;
    writeStorage('lecturo.locale', locale);
    for (const listener of this.listeners) listener();
  }

  t(key: string): string {
    return translate(this.current, key);
  }
}

export const i18nStore = new I18nStore();

export interface I18n {
  readonly locale: Locale;
  t(key: string): string;
  setLocale(locale: Locale): void;
}

export function useI18n(): I18n {
  const locale = useSyncExternalStore(
    i18nStore.subscribe,
    i18nStore.getSnapshot,
    i18nStore.getServerSnapshot,
  );
  return {
    locale,
    t: (key) => translate(locale, key),
    setLocale: (next) => i18nStore.setLocale(next),
  };
}
