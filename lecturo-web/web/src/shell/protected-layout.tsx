import { NavLink, Outlet } from 'react-router';
import { requireUser } from '../core/guard';
import { useI18n } from '../core/i18n';
import { useWindowClass } from '../core/layout';
import { NAV_ITEMS } from './nav';
import './shell.scss';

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

  return (
    <div className="shell" data-window={windowClass}>
      {!isCompact && (
        <nav className={`rail${isExpanded ? ' rail--wide' : ''}`} aria-label="Primary">
          {isExpanded && (
            <div className="brand">
              <span className="brand__name">Lecturo</span>
              <span className="brand__tag">{t('app.tag')}</span>
            </div>
          )}

          <ul className="rail__items">
            {nav.map((item) => (
              <li key={item.path}>
                <NavLink
                  className={({ isActive }) => `nav-item${isActive ? ' nav-item--active' : ''}`}
                  to={item.path}
                >
                  <span className="ms nav-item__icon">{item.icon}</span>
                  <span className="nav-item__label">{item.label}</span>
                </NavLink>
              </li>
            ))}
          </ul>

          {isExpanded && (
            <div className="provider">
              <span className="provider__label">{t('provider.label')}</span>
              <span className="provider__name">DeepSeek</span>
            </div>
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
              <span className="ms">{item.icon}</span>
              <span className="bottom-nav__label">{item.label}</span>
            </NavLink>
          ))}
        </nav>
      )}
    </div>
  );
}
