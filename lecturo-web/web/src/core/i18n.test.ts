import { describe, expect, it } from 'vitest';
import { DICTIONARIES, titleForPath, translate, useI18n } from './i18n';

describe('i18n', () => {
  it('ships English navigation and app strings', () => {
    expect(translate('en', 'nav.library')).toBe('Library');
    expect(translate('en', 'app.tag')).toBe('Read · Excerpt · Ask');
    expect(translate('en', 'provider.label')).toBe('CHAT PROVIDER');
    expect(translate('en', 'settings.glass')).toBe('Glass effects');
  });

  it('has no incomplete second dictionary', () => {
    expect(Object.keys(DICTIONARIES)).toEqual(['en']);
  });

  it('falls back to the key for unknown strings', () => {
    expect(translate('en', 'missing.key')).toBe('missing.key');
  });

  it('exposes a stable English hook', () => {
    const i18n = useI18n();
    expect(i18n.locale).toBe('en');
    expect(i18n.t('nav.library')).toBe('Library');
  });

  it('names document titles per route', () => {
    expect(titleForPath('/')).toBe('Library · Lecturo');
    expect(titleForPath('/library')).toBe('Library · Lecturo');
    expect(titleForPath('/chats')).toBe('Chats · Lecturo');
    expect(titleForPath('/settings')).toBe('Settings · Lecturo');
    expect(titleForPath('/login')).toBe('Sign in · Lecturo');
    expect(titleForPath('/reader/abc')).toBe('Reader · Lecturo');
    expect(titleForPath('/unknown')).toBe('Lecturo');
  });
});
