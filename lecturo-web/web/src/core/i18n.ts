/**
 * English UI strings. A second locale ships only once its dictionary covers the
 * whole app; until then the control to switch language is intentionally absent.
 */
export type Locale = 'en';

export const DEFAULT_LOCALE: Locale = 'en';

export const DICTIONARIES: Record<Locale, Record<string, string>> = {
  en: {
    'app.name': 'Lecturo',
    'app.tag': 'Read · Excerpt · Ask',
    'route.library': 'Library',
    'route.chats': 'Chats',
    'route.settings': 'Settings',
    'route.login': 'Sign in',
    'route.reader': 'Reader',
    'nav.library': 'Library',
    'nav.chats': 'Chats',
    'nav.settings': 'Settings',
    'provider.label': 'CHAT PROVIDER',
    'settings.glass': 'Glass effects',
    'settings.glass.hint':
      'Translucent leather and vellum surfaces. Turn off to reduce transparency.',
  },
};

export function translate(locale: Locale, key: string): string {
  return DICTIONARIES[locale][key] ?? DICTIONARIES.en[key] ?? key;
}

/** Document title for a route path, using the same names as the UI. */
export function titleForPath(pathname: string): string {
  const path = pathname.replace(/\/+$/, '') || '/';
  let key: string | null = null;
  if (path === '/login') key = 'route.login';
  else if (path === '/' || path === '/library') key = 'route.library';
  else if (path === '/chats') key = 'route.chats';
  else if (path === '/settings') key = 'route.settings';
  else if (path === '/reader' || path.startsWith('/reader/')) key = 'route.reader';
  const name = translate(DEFAULT_LOCALE, key ?? 'app.name');
  return key === null ? name : `${name} · ${translate(DEFAULT_LOCALE, 'app.name')}`;
}

export interface I18n {
  readonly locale: Locale;
  t(key: string): string;
}

export function useI18n(): I18n {
  const locale = DEFAULT_LOCALE;
  return {
    locale,
    t: (key) => translate(locale, key),
  };
}
