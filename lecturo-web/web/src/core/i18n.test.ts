import { describe, expect, it, vi } from 'vitest';
import { DICTIONARIES, I18nStore, detectLocale, translate } from './i18n';

describe('i18n', () => {
  it('translates English and Indonesian navigation and app strings', () => {
    expect(translate('en', 'nav.library')).toBe('Library');
    expect(translate('id', 'nav.library')).toBe('Perpustakaan');
    expect(translate('en', 'app.tag')).toBe('Read · Save · Ask');
    expect(translate('id', 'app.tag')).toBe('Baca · Simpan · Tanya');
    expect(translate('en', 'provider.label')).toBe('CHAT PROVIDER');
    expect(translate('id', 'provider.label')).toBe('PENYEDIA OBROLAN');
    expect(Object.keys(DICTIONARIES.id)).toEqual(Object.keys(DICTIONARIES.en));
  });

  it('falls back to the key for unknown strings', () => {
    expect(translate('en', 'missing.key')).toBe('missing.key');
    expect(translate('id', 'missing.key')).toBe('missing.key');
  });

  it('detects the locale from storage and browser language', () => {
    expect(detectLocale('id', 'en-US')).toBe('id');
    expect(detectLocale('en', 'id-ID')).toBe('en');
    expect(detectLocale(null, 'id-ID')).toBe('id');
    expect(detectLocale('fr', 'id')).toBe('id');
    expect(detectLocale(null, 'fr-FR')).toBe('en');
    expect(detectLocale(null, undefined)).toBe('en');
  });

  it('switches locale at runtime and persists the choice', () => {
    const store = new I18nStore('en');
    const listener = vi.fn();
    store.subscribe(listener);

    expect(store.t('nav.library')).toBe('Library');
    store.setLocale('id');
    expect(store.t('nav.library')).toBe('Perpustakaan');
    expect(store.getSnapshot()).toBe('id');
    expect(localStorage.getItem('lecturo.locale')).toBe('id');
    expect(listener).toHaveBeenCalledTimes(1);

    store.setLocale('id');
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it('keeps the English dictionary as the fallback for server rendering', () => {
    const store = new I18nStore('id');
    expect(store.getServerSnapshot()).toBe('en');
  });
});
