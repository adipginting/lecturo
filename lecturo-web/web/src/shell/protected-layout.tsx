import { useEffect, useState } from 'react';
import { Link, NavLink, Outlet } from 'react-router';
import { api, type ProviderSettingsDto } from '../core/api';
import { requireUser } from '../core/guard';
import { useI18n } from '../core/i18n';
import { useWindowClass } from '../core/layout';
import { NAV_ITEMS } from './nav';
import './shell.scss';

type ProviderLoad =
  { status: 'loading' } | { status: 'ready'; settings: ProviderSettingsDto } | { status: 'error' };

/** Every route inside the shell requires a session; no session goes to /login. */
export async function clientLoader(): Promise<null> {
  await requireUser();
  return null;
}

export default function ProtectedLayout() {
  const windowClass = useWindowClass();
  const { t } = useI18n();
  const isCompact = windowClass === 'compact';
  const isExpanded = windowClass === 'expanded';
  const nav = NAV_ITEMS.map((item) => ({ ...item, label: t(item.key) }));
  const [providerLoad, setProviderLoad] = useState<ProviderLoad>({ status: 'loading' });

  useEffect(() => {
    if (!isExpanded) return;
    let active = true;
    api
      .getProvider()
      .then((settings) => {
        if (active) setProviderLoad({ status: 'ready', settings });
      })
      .catch(() => {
        if (active) setProviderLoad({ status: 'error' });
      });
    return () => {
      active = false;
    };
  }, [isExpanded]);

  const ready = providerLoad.status === 'ready' ? providerLoad.settings : null;
  const selectedProvider = ready
    ? ready.providers.find((provider) => provider.id === ready.provider)
    : undefined;
  const providerName =
    providerLoad.status === 'ready'
      ? (selectedProvider?.label ?? ready?.provider ?? 'Provider')
      : providerLoad.status === 'error'
        ? 'Provider unavailable'
        : 'Checking…';
  const configured = selectedProvider?.configured ?? ready?.hasKey ?? false;
  const providerState =
    providerLoad.status === 'loading'
      ? 'Checking…'
      : providerLoad.status === 'error'
        ? 'Could not load'
        : configured
          ? 'Ready'
          : 'Needs setup';
  const providerTone =
    providerLoad.status === 'loading'
      ? 'pending'
      : providerLoad.status === 'error'
        ? 'error'
        : configured
          ? 'ready'
          : 'setup';

  return (
    <div className="shell" data-window={windowClass}>
      {!isCompact && (
        <nav className={`rail${isExpanded ? ' rail--wide' : ''}`} aria-label="Primary">
          <div className={`brand${isExpanded ? '' : ' brand--compact'}`}>
            <span className="brand__mark" aria-hidden="true">
              <span className="ms">auto_stories</span>
            </span>
            {isExpanded && (
              <span className="brand__text">
                <span className="brand__name">Lecturo</span>
                <span className="brand__tag">{t('app.tag')}</span>
              </span>
            )}
          </div>

          <ul className="rail__items">
            {nav.map((item) => (
              <li key={item.path}>
                <NavLink
                  className={({ isActive }) => `nav-item${isActive ? ' nav-item--active' : ''}`}
                  to={item.path}
                >
                  <span className="ms nav-item__icon" aria-hidden="true">
                    {item.icon}
                  </span>
                  <span className="nav-item__label">{item.label}</span>
                </NavLink>
              </li>
            ))}
          </ul>

          {isExpanded && (
            <Link
              className="provider"
              to="/settings"
              title="Open chat provider settings"
              aria-label={`Chat provider: ${providerName}. ${providerState}. Open settings.`}
            >
              <span className="provider__label">{t('provider.label')}</span>
              <span className="provider__top">
                <span className="provider__name">{providerName}</span>
                <span
                  className={`provider__dot provider__dot--${providerTone}`}
                  aria-hidden="true"
                />
              </span>
              <span className="provider__status">
                <span className="ms provider__status-icon" aria-hidden="true">
                  {providerTone === 'error'
                    ? 'error'
                    : providerTone === 'setup'
                      ? 'warning'
                      : providerTone === 'ready'
                        ? 'check_circle'
                        : 'progress_activity'}
                </span>
                {providerState}
              </span>
            </Link>
          )}
        </nav>
      )}

      <main className="content">
        <Outlet />
      </main>

      {isCompact && (
        <nav className="bottom-nav" aria-label="Primary">
          {nav.map((item) => (
            <NavLink
              key={item.path}
              className={({ isActive }) =>
                `bottom-nav__item${isActive ? ' bottom-nav__item--active' : ''}`
              }
              to={item.path}
            >
              <span className="ms" aria-hidden="true">
                {item.icon}
              </span>
              <span className="bottom-nav__label">{item.label}</span>
            </NavLink>
          ))}
        </nav>
      )}
    </div>
  );
}
