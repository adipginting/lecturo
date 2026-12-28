import * as Tabs from '@radix-ui/react-tabs';
import { useEffect, useRef, useState, type ChangeEvent, type MouseEvent } from 'react';
import { Link, useNavigate } from 'react-router';
import {
  ApiError,
  api,
  type DocumentDto,
  type RemoteItemDto,
  type RemotePageDto,
} from '../core/api';
import { useWindowClass } from '../core/layout';

type Tab = 'Local' | 'Calibre' | 'Zotero';

const TABS: Tab[] = ['Local', 'Calibre', 'Zotero'];

function sourceForTab(tab: Tab): string {
  if (tab === 'Calibre') return 'calibre';
  if (tab === 'Zotero') return 'zotero';
  return '';
}

function hash(value: string): number {
  let total = 0;
  for (let i = 0; i < value.length; i += 1) total = (total * 31 + value.charCodeAt(i)) >>> 0;
  return total;
}

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}

const TINTS = ['#FFD8E4', '#E8DEF8', '#E6E0E9', '#EADDFF'];
const FOREGROUNDS = ['#31111D', '#1D192B', '#1C1B1F', '#21005D'];

function tint(document: DocumentDto): string {
  return TINTS[hash(document.id) % TINTS.length]!;
}

function foreground(document: DocumentDto): string {
  return FOREGROUNDS[hash(document.id) % FOREGROUNDS.length]!;
}

function initial(document: DocumentDto): string {
  return (document.title.trim()[0] ?? '?').toUpperCase();
}

function meta(document: DocumentDto): string {
  const parts = [document.format.toUpperCase()];
  if (document.locator) parts.push(`${document.locator}`);
  if (document.source) parts.push(document.source);
  return parts.join(' · ');
}

function remoteMeta(item: RemoteItemDto): string {
  if (item.isCatalog) return 'Catalog';
  return [item.format?.toUpperCase(), item.author].filter(Boolean).join(' · ');
}

export default function LibraryScreen() {
  const navigate = useNavigate();
  const windowClass = useWindowClass();
  const isCompact = windowClass === 'compact';

  const [activeTab, setActiveTab] = useState<Tab>('Local');
  const [documents, setDocuments] = useState<DocumentDto[]>([]);
  const [selected, setSelected] = useState<DocumentDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [importUrl, setImportUrl] = useState('');

  const [remotePage, setRemotePage] = useState<RemotePageDto | null>(null);
  const [remotePath, setRemotePath] = useState<string | undefined>(undefined);
  const [remoteQuery, setRemoteQuery] = useState('');
  const [remoteBusy, setRemoteBusy] = useState(false);
  const [remoteError, setRemoteError] = useState<string | null>(null);

  const pickerRef = useRef<HTMLInputElement>(null);

  const refresh = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const loaded = await api.listDocuments();
      setDocuments(loaded);
      setSelected((previous) => {
        if (!previous) return loaded[0] ?? null;
        return loaded.find((candidate) => candidate.id === previous.id) ?? loaded[0] ?? null;
      });
    } catch (caught) {
      setError(message(caught, 'Could not load your library.'));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    void refresh();
    // The list loads once when the screen mounts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const browse = async (source: string, path: string | undefined): Promise<void> => {
    if (!source) return;
    setRemoteBusy(true);
    setRemoteError(null);
    try {
      setRemotePage(await api.browseRemote(source, path));
    } catch (caught) {
      setRemoteError(message(caught, 'Could not reach that source.'));
    } finally {
      setRemoteBusy(false);
    }
  };

  const selectTab = (value: string): void => {
    const tab = value as Tab;
    if (tab === activeTab) return;
    setActiveTab(tab);
    setError(null);
    setRemoteError(null);
    if (tab !== 'Local') {
      // A remote source has its own catalog; start it at the root.
      setRemotePage(null);
      setRemotePath(undefined);
      setRemoteQuery('');
      void browse(sourceForTab(tab), undefined);
    }
  };

  const onFiles = async (event: ChangeEvent<HTMLInputElement>): Promise<void> => {
    const input = event.currentTarget;
    const files = Array.from(input.files ?? []);
    input.value = '';
    if (files.length === 0) return;

    setBusy(true);
    setError(null);
    try {
      for (const file of files) {
        const document = await api.uploadDocument(file);
        await navigate(`/reader/${document.id}`);
      }
      await refresh();
    } catch (caught) {
      setError(message(caught, 'Could not import that file.'));
    } finally {
      setBusy(false);
    }
  };

  const download = async (): Promise<void> => {
    const url = importUrl.trim();
    if (!url || busy) return;

    setBusy(true);
    setError(null);
    try {
      const document = await api.importDocument(url);
      setImportUrl('');
      await navigate(`/reader/${document.id}`);
    } catch (caught) {
      setError(message(caught, 'Could not download that URL.'));
    } finally {
      setBusy(false);
    }
  };

  const open = (document: DocumentDto): void => {
    void navigate(`/reader/${document.id}`);
  };

  const remove = async (document: DocumentDto, event: MouseEvent): Promise<void> => {
    event.stopPropagation();
    try {
      await api.deleteDocument(document.id);
      setSelected((previous) => (previous?.id === document.id ? null : previous));
      await refresh();
    } catch (caught) {
      setError(message(caught, 'Could not delete that document.'));
    }
  };

  // ---- remote libraries ----
  const searchRemote = async (): Promise<void> => {
    const source = sourceForTab(activeTab);
    const query = remoteQuery.trim();
    if (!source) return;

    setRemoteBusy(true);
    setRemoteError(null);
    try {
      setRemotePage(query ? await api.searchRemote(source, query) : await api.browseRemote(source));
    } catch (caught) {
      setRemoteError(message(caught, 'The search failed.'));
    } finally {
      setRemoteBusy(false);
    }
  };

  const openRemote = async (item: RemoteItemDto): Promise<void> => {
    const source = sourceForTab(activeTab);
    if (item.isCatalog) {
      setRemotePath(item.url ?? undefined);
      await browse(source, item.url ?? undefined);
      return;
    }
    if (item.downloaded && item.documentId) {
      void navigate(`/reader/${item.documentId}`);
      return;
    }

    setRemoteBusy(true);
    setRemoteError(null);
    try {
      const document = await api.downloadRemote(source, item);
      await refresh();
      void navigate(`/reader/${document.id}`);
    } catch (caught) {
      setRemoteError(message(caught, 'Could not download that item.'));
    } finally {
      setRemoteBusy(false);
    }
  };

  const remoteBack = (): void => {
    setRemotePath(undefined);
    setRemoteQuery('');
    void browse(sourceForTab(activeTab), undefined);
  };

  const openFilePicker = (): void => {
    pickerRef.current?.click();
  };

  return (
    <section className="screen">
      <input
        ref={pickerRef}
        type="file"
        hidden
        multiple
        accept=".pdf,.epub,application/pdf,application/epub+zip"
        onChange={(event) => void onFiles(event)}
      />

      <div className="screen__bar">
        <h1 className="screen__title">Library</h1>
        <div className="screen__actions">
          <button className="icon-btn" aria-label="Import" onClick={openFilePicker}>
            <span className="ms">add</span>
          </button>
          <button className="icon-btn" aria-label="Refresh" onClick={() => void refresh()}>
            <span className="ms">refresh</span>
          </button>
          <Link className="icon-btn" to="/settings" aria-label="Settings">
            <span className="ms">settings</span>
          </Link>
        </div>
      </div>

      {error !== null && (
        <p className="banner-error" role="alert">
          {error}
        </p>
      )}

      {!isCompact && activeTab === 'Local' && (
        <div className="download-bar">
          <input
            className="text-field"
            placeholder="https://example.com/book.epub"
            value={importUrl}
            onChange={(event) => setImportUrl(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') void download();
            }}
          />
          <button className="btn btn--tonal" disabled={busy} onClick={() => void download()}>
            Download
          </button>
        </div>
      )}

      <Tabs.Root value={activeTab} onValueChange={selectTab}>
        <Tabs.List className="tabs">
          {TABS.map((tab) => (
            <Tabs.Trigger
              key={tab}
              value={tab}
              className={`tab${tab === activeTab ? ' tab--active' : ''}`}
            >
              {tab}
            </Tabs.Trigger>
          ))}
        </Tabs.List>

        <Tabs.Content value="Local">
          {documents.length === 0 && (
            <p className="screen__sub">
              No documents yet. Press + to import a PDF or EPUB
              {!isCompact ? ', or paste a URL above to download one' : ''}.
            </p>
          )}

          <div
            className={`library${
              windowClass === 'medium' ? ' library--two-pane' : ''
            }${windowClass === 'expanded' ? ' library--grid' : ''}`}
          >
            <ul className="doc-list">
              {documents.map((document) => (
                <li
                  key={document.id}
                  className={`doc${document.id === selected?.id ? ' doc--active' : ''}`}
                  onClick={() => open(document)}
                >
                  <span
                    className="cover"
                    style={{ background: tint(document), color: foreground(document) }}
                  >
                    {initial(document)}
                  </span>
                  <span className="doc__text">
                    <span className="doc__title">{document.title}</span>
                    <span className="doc__meta">{meta(document)}</span>
                  </span>
                  <button
                    className="icon-btn"
                    aria-label="Delete"
                    onClick={(event) => void remove(document, event)}
                  >
                    <span className="ms">delete</span>
                  </button>
                </li>
              ))}
            </ul>

            {windowClass === 'medium' && selected !== null && (
              <aside className="detail">
                <span
                  className="cover"
                  style={{
                    width: '120px',
                    height: '168px',
                    fontSize: '48px',
                    background: tint(selected),
                    color: foreground(selected),
                  }}
                >
                  {initial(selected)}
                </span>
                <span className="doc__title">{selected.title}</span>
                <span className="doc__meta">{meta(selected)}</span>
                <button className="btn btn--filled" onClick={() => open(selected)}>
                  Open
                </button>
              </aside>
            )}
          </div>
        </Tabs.Content>

        {(['Calibre', 'Zotero'] as const).map((sourceTab) => (
          <Tabs.Content key={sourceTab} value={sourceTab}>
            <div className="download-bar">
              {remotePage?.path && (
                <button className="icon-btn" aria-label="Back" onClick={remoteBack}>
                  <span className="ms">arrow_back</span>
                </button>
              )}
              <input
                className="text-field"
                placeholder="Search this library"
                value={remoteQuery}
                onChange={(event) => setRemoteQuery(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter') void searchRemote();
                }}
              />
              <button
                className="btn btn--tonal"
                disabled={remoteBusy}
                onClick={() => void searchRemote()}
              >
                Search
              </button>
              <button
                className="btn btn--outlined"
                disabled={remoteBusy}
                onClick={() => void browse(sourceForTab(activeTab), remotePath)}
              >
                Sync
              </button>
            </div>

            {remotePage && !remotePage.searchable && (
              <p className="screen__sub">This catalog does not offer search.</p>
            )}
            {remoteError !== null && (
              <p className="banner-error" role="alert">
                {remoteError}
              </p>
            )}

            <ul className="doc-list">
              {(remotePage?.items ?? []).map((item) => (
                <li key={item.remoteId} className="doc" onClick={() => void openRemote(item)}>
                  <span className="cover" style={{ background: 'var(--l-surface-high)' }}>
                    <span className="ms">{item.isCatalog ? 'folder' : 'menu_book'}</span>
                  </span>
                  <span className="doc__text">
                    <span className="doc__title">{item.title}</span>
                    <span className="doc__meta">{remoteMeta(item)}</span>
                  </span>
                  {item.downloaded ? (
                    <span className="ms" style={{ color: 'var(--l-primary)' }}>
                      check_circle
                    </span>
                  ) : (
                    <span className="ms" style={{ color: 'var(--l-on-surface-variant)' }}>
                      {item.isCatalog ? 'chevron_right' : 'download'}
                    </span>
                  )}
                </li>
              ))}
            </ul>

            {remoteBusy && <p className="screen__sub">Loading…</p>}
          </Tabs.Content>
        ))}
      </Tabs.Root>

      {activeTab === 'Local' && windowClass !== 'medium' && (
        <button className="fab" aria-label="Import" onClick={openFilePicker}>
          <span className="ms">add</span>
        </button>
      )}
    </section>
  );
}
