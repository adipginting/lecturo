import * as Tabs from '@radix-ui/react-tabs';
import { useEffect, useRef, useState, type ChangeEvent } from 'react';
import { Link, useNavigate } from 'react-router';
import ConfirmDialog from '../components/confirm-dialog';
import {
  ApiError,
  api,
  type DocumentDto,
  type RemoteItemDto,
  type RemotePageDto,
} from '../core/api';
import { useWindowClass } from '../core/layout';

type Tab = 'Local' | 'Calibre' | 'Zotero';

type LoadState = 'loading' | 'ready' | 'error';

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

// Tooled leather covers with gilt or ink lettering, drawn from the Antiquarian palette.
const TINTS = ['#8A3A34', '#3F5B48', '#7B4A2F', '#D9B46A'];
const FOREGROUNDS = ['#F6EAD2', '#F6EAD2', '#F6EAD2', '#3A2415'];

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
  const position = positionLabel(document);
  if (position) parts.push(position);
  if (document.source) parts.push(document.source);
  return parts.join(' · ');
}

/** Only show a position the reader can actually use; stored CFIs are internal. */
function positionLabel(document: DocumentDto): string | null {
  const locator = document.locator?.trim();
  if (!locator) return null;
  if (document.format === 'pdf') {
    const page = Number(locator);
    return Number.isInteger(page) && page > 0 ? `p. ${page}` : null;
  }
  if (/^epubcfi\(/i.test(locator)) return null;
  return null;
}

function remoteMeta(item: RemoteItemDto): string {
  if (item.isCatalog) return 'Catalog';
  return [item.format?.toUpperCase(), item.author].filter(Boolean).join(' · ');
}

function remoteFolderLabel(path: string | undefined): string {
  if (!path) return 'All books';
  const trimmed = path.replace(/\/+$/, '');
  const segment = trimmed.slice(trimmed.lastIndexOf('/') + 1);
  if (!segment) return 'All books';
  try {
    return decodeURIComponent(segment);
  } catch {
    return segment;
  }
}

interface UploadProgress {
  current: number;
  completed: number;
  total: number;
  name: string;
}

interface UploadFailure {
  name: string;
  message: string;
}

export default function LibraryScreen() {
  const navigate = useNavigate();
  const windowClass = useWindowClass();
  const isCompact = windowClass === 'compact';
  const isMedium = windowClass === 'medium';

  const [activeTab, setActiveTab] = useState<Tab>('Local');
  const [documents, setDocuments] = useState<DocumentDto[]>([]);
  const [selected, setSelected] = useState<DocumentDto | null>(null);
  const [loadState, setLoadState] = useState<LoadState>('loading');
  const [refreshing, setRefreshing] = useState(false);
  const [uploading, setUploading] = useState<UploadProgress | null>(null);
  const [uploadFailures, setUploadFailures] = useState<UploadFailure[]>([]);
  const [downloading, setDownloading] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<DocumentDto | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState('');
  const [error, setError] = useState<string | null>(null);
  const [importUrl, setImportUrl] = useState('');

  const [remotePage, setRemotePage] = useState<RemotePageDto | null>(null);
  const [remotePath, setRemotePath] = useState<string | undefined>(undefined);
  const [remoteQuery, setRemoteQuery] = useState('');
  const [remoteBusy, setRemoteBusy] = useState(false);
  const [remoteError, setRemoteError] = useState<string | null>(null);

  const pickerRef = useRef<HTMLInputElement>(null);

  const busy = refreshing || uploading !== null || downloading || deleting;

  const loadDocuments = async (initial: boolean): Promise<void> => {
    if (initial) setLoadState('loading');
    else setRefreshing(true);
    setError(null);
    try {
      const loaded = await api.listDocuments();
      setDocuments(loaded);
      setSelected((previous) => {
        if (!previous) return loaded[0] ?? null;
        return loaded.find((candidate) => candidate.id === previous.id) ?? loaded[0] ?? null;
      });
      setLoadState('ready');
      if (!initial) setAnnouncement('Library refreshed.');
    } catch (caught) {
      setError(message(caught, 'Could not load your library.'));
      if (initial) setLoadState('error');
    } finally {
      setRefreshing(false);
    }
  };

  useEffect(() => {
    void loadDocuments(true);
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
    if (files.length === 0 || uploading !== null) return;

    setError(null);
    setUploadFailures([]);
    const uploadedIds: string[] = [];
    const failures: UploadFailure[] = [];
    try {
      for (const [index, file] of files.entries()) {
        setUploading({
          current: index + 1,
          completed: index,
          total: files.length,
          name: file.name,
        });
        setAnnouncement(`Importing ${file.name}, file ${index + 1} of ${files.length}.`);
        try {
          const document = await api.uploadDocument(file);
          uploadedIds.push(document.id);
          setAnnouncement(`Imported ${file.name}.`);
        } catch (caught) {
          failures.push({
            name: file.name,
            message: message(caught, 'Could not import that file.'),
          });
          setAnnouncement(`Could not import ${file.name}.`);
        }
      }
    } finally {
      setUploading(null);
    }

    if (uploadedIds.length > 0) {
      await loadDocuments(false);
    }
    if (failures.length > 0) {
      setUploadFailures(failures);
      setAnnouncement(
        `${uploadedIds.length} of ${files.length} files imported. ${failures.length} failed: ${failures
          .map((failure) => failure.name)
          .join(', ')}.`,
      );
      return;
    }
    if (uploadedIds.length > 0) {
      await navigate(`/reader/${uploadedIds[0]}`);
    }
  };

  const download = async (): Promise<void> => {
    const url = importUrl.trim();
    if (!url || downloading || deleting || uploading !== null) return;

    setDownloading(true);
    setError(null);
    try {
      const document = await api.importDocument(url);
      setImportUrl('');
      setAnnouncement(`Downloaded ${document.title}.`);
      await navigate(`/reader/${document.id}`);
    } catch (caught) {
      setError(message(caught, 'Could not download that URL.'));
    } finally {
      setDownloading(false);
    }
  };

  const openDelete = (document: DocumentDto): void => {
    setDeleteError(null);
    setDeleteTarget(document);
  };

  const cancelDelete = (): void => {
    if (deleting) return;
    setDeleteTarget(null);
    setDeleteError(null);
  };

  const confirmDelete = async (): Promise<void> => {
    if (!deleteTarget) return;
    const document = deleteTarget;
    setDeleting(true);
    setDeleteError(null);
    try {
      await api.deleteDocument(document.id);
      setDeleteTarget(null);
      setDocuments((current) => {
        const next = current.filter((item) => item.id !== document.id);
        setSelected((previous) => (previous?.id === document.id ? (next[0] ?? null) : previous));
        return next;
      });
      setAnnouncement(`Deleted ${document.title}.`);
    } catch (caught) {
      setDeleteError(message(caught, 'Could not delete that document.'));
    } finally {
      setDeleting(false);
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
    if (uploading !== null) return;
    pickerRef.current?.click();
  };

  return (
    <section className="screen library" aria-busy={busy}>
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
          <button
            className="icon-btn"
            aria-label="Import"
            disabled={uploading !== null}
            onClick={openFilePicker}
          >
            <span className="ms" aria-hidden="true">
              add
            </span>
          </button>
          <button
            className="icon-btn"
            aria-label="Refresh"
            aria-busy={loadState === 'loading' || refreshing}
            disabled={loadState === 'loading' || refreshing}
            onClick={() => void loadDocuments(loadState === 'error')}
          >
            <span className={`ms${refreshing ? ' spin' : ''}`} aria-hidden="true">
              refresh
            </span>
          </button>
          <Link className="icon-btn" to="/settings" aria-label="Settings">
            <span className="ms" aria-hidden="true">
              settings
            </span>
          </Link>
        </div>
      </div>

      {error !== null && loadState !== 'error' && (
        <p className="banner-error" role="alert">
          {error}
        </p>
      )}

      {uploadFailures.length > 0 && (
        <div className="banner-error upload-failures" role="alert">
          <p className="upload-failures__title">
            {uploadFailures.length === 1
              ? 'One file could not be imported:'
              : `${uploadFailures.length} files could not be imported:`}
          </p>
          <ul className="upload-failures__list">
            {uploadFailures.map((failure, index) => (
              <li key={`${failure.name}-${index}`}>
                {failure.name}: {failure.message}
              </li>
            ))}
          </ul>
        </div>
      )}

      {uploading !== null ? (
        <div className="library-progress" role="status" aria-live="polite">
          <span className="ms" aria-hidden="true">
            upload_file
          </span>
          <span className="library-progress__text">
            Importing file {uploading.current} of {uploading.total}: {uploading.name}
          </span>
          <progress
            aria-label="File upload progress"
            max={uploading.total}
            value={uploading.completed}
          />
        </div>
      ) : refreshing ? (
        <div className="library-progress" role="status" aria-live="polite">
          <span className="ms spin" aria-hidden="true">
            refresh
          </span>
          <span className="library-progress__text">Refreshing library…</span>
        </div>
      ) : (
        announcement !== '' && (
          <p className="sr-only" role="status" aria-live="polite">
            {announcement}
          </p>
        )
      )}

      {!isCompact && activeTab === 'Local' && (
        <div className="download-bar">
          <input
            className="text-field"
            aria-label="Import from URL"
            placeholder="https://example.com/book.epub"
            value={importUrl}
            onChange={(event) => setImportUrl(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === 'Enter') void download();
            }}
          />
          <button
            className="btn btn--tonal"
            disabled={busy || importUrl.trim() === ''}
            onClick={() => void download()}
          >
            {downloading ? 'Downloading…' : 'Download'}
          </button>
        </div>
      )}

      <Tabs.Root value={activeTab} onValueChange={selectTab}>
        <Tabs.List className="tabs" aria-label="Library sources">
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
          {loadState === 'loading' && (
            <div className="library-loading" role="status" aria-live="polite">
              <span className="sr-only">Loading library…</span>
              <div className="skeleton-list" aria-hidden="true">
                {[0, 1, 2].map((item) => (
                  <div className="skeleton-doc" key={item}>
                    <span className="skeleton skeleton--cover" />
                    <span className="skeleton-doc__lines">
                      <span className="skeleton skeleton--line skeleton--title" />
                      <span className="skeleton skeleton--line skeleton--meta" />
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {loadState === 'error' && (
            <div className="empty-state empty-state--error" role="alert">
              <span className="empty-state__icon ms" aria-hidden="true">
                cloud_off
              </span>
              <p className="empty-state__title">Could not load your library</p>
              <p className="empty-state__text">{error ?? 'Check your connection and try again.'}</p>
              <button className="btn btn--tonal" onClick={() => void loadDocuments(true)}>
                Retry
              </button>
            </div>
          )}

          {loadState === 'ready' && documents.length === 0 && (
            <div className="empty-state">
              <span className="empty-state__icon ms" aria-hidden="true">
                auto_stories
              </span>
              <p className="empty-state__title">No documents yet</p>
              <p className="empty-state__text">
                Press + to import a PDF or EPUB
                {!isCompact ? ', or paste a URL above to download one' : ''}.
              </p>
            </div>
          )}

          <div
            className={`library${
              windowClass === 'medium' ? ' library--two-pane' : ''
            }${windowClass === 'expanded' ? ' library--grid' : ''}`}
          >
            {loadState === 'ready' && documents.length > 0 && (
              <ul className="doc-list">
                {documents.map((document) => {
                  const active = document.id === selected?.id;
                  const row = (
                    <>
                      <span
                        className="cover"
                        aria-hidden="true"
                        style={{ background: tint(document), color: foreground(document) }}
                      >
                        {initial(document)}
                      </span>
                      <span className="doc__text">
                        <span className="doc__title">{document.title}</span>
                        <span className="doc__meta">{meta(document)}</span>
                      </span>
                    </>
                  );
                  return (
                    <li key={document.id} className={`doc${active ? ' doc--active' : ''}`}>
                      {isMedium ? (
                        <button
                          type="button"
                          className="doc__open"
                          aria-label={`Select ${document.title}`}
                          aria-pressed={active}
                          onClick={() => setSelected(document)}
                        >
                          {row}
                        </button>
                      ) : (
                        <Link
                          className="doc__open"
                          to={`/reader/${document.id}`}
                          aria-label={`Open ${document.title}`}
                        >
                          {row}
                        </Link>
                      )}
                      <button
                        type="button"
                        className="icon-btn doc__delete"
                        aria-label={`Delete ${document.title}`}
                        disabled={deleting}
                        onClick={() => openDelete(document)}
                      >
                        <span className="ms" aria-hidden="true">
                          delete
                        </span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            )}

            {windowClass === 'medium' && selected !== null && (
              <aside className="detail">
                <span
                  className="cover"
                  aria-hidden="true"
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
                <Link className="btn btn--filled" to={`/reader/${selected.id}`}>
                  Open
                </Link>
              </aside>
            )}
          </div>
        </Tabs.Content>

        {(['Calibre', 'Zotero'] as const).map((sourceTab) => (
          <Tabs.Content key={sourceTab} value={sourceTab}>
            {(() => {
              const query = remoteQuery.trim();
              const folderPath =
                remotePath ??
                (remotePage?.path && remotePage.path !== '/' ? remotePage.path : undefined);
              const folderLabel = remotePage?.title?.trim() || remoteFolderLabel(folderPath);
              return (
                <div className="remote-header">
                  <nav className="remote-breadcrumb" aria-label="Folder path">
                    <span className="remote-breadcrumb__source">{sourceTab}</span>
                    <span className="remote-breadcrumb__sep" aria-hidden="true">
                      /
                    </span>
                    {query !== '' ? (
                      <span className="remote-breadcrumb__current">Search “{query}”</span>
                    ) : folderPath ? (
                      <span className="remote-breadcrumb__current" title={folderPath}>
                        {folderLabel}
                      </span>
                    ) : (
                      <span className="remote-breadcrumb__current">All books</span>
                    )}
                  </nav>
                  {(folderPath || query !== '') && (
                    <button
                      type="button"
                      className="btn btn--text remote-back"
                      onClick={remoteBack}
                    >
                      <span className="ms" aria-hidden="true">
                        arrow_back
                      </span>
                      Back
                    </button>
                  )}
                </div>
              );
            })()}
            <div className="download-bar">
              <input
                className="text-field"
                aria-label={`Search ${sourceTab}`}
                placeholder="Search this library"
                value={remoteQuery}
                onChange={(event) => setRemoteQuery(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === 'Enter') void searchRemote();
                }}
              />
              <button
                className="btn btn--tonal"
                disabled={remoteBusy || remoteQuery.trim() === ''}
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
              <p className="screen__sub desk-note">This catalog does not offer search.</p>
            )}
            {remoteError !== null && (
              <p className="banner-error" role="alert">
                {remoteError}
              </p>
            )}

            <ul className="doc-list" aria-busy={remoteBusy}>
              {(remotePage?.items ?? []).map((item) => (
                <li key={item.remoteId} className="doc">
                  <button
                    type="button"
                    className="doc__open"
                    disabled={remoteBusy}
                    onClick={() => void openRemote(item)}
                  >
                    <span
                      className="cover"
                      aria-hidden="true"
                      style={{ background: 'var(--l-surface-high)' }}
                    >
                      <span className="ms">{item.isCatalog ? 'folder' : 'menu_book'}</span>
                    </span>
                    <span className="doc__text">
                      <span className="doc__title">{item.title}</span>
                      <span className="doc__meta">{remoteMeta(item)}</span>
                    </span>
                  </button>
                  <span className="sr-only">
                    {item.downloaded
                      ? 'Downloaded'
                      : item.isCatalog
                        ? 'Folder'
                        : 'Available to download'}
                  </span>
                  <span className="ms doc__state" aria-hidden="true">
                    {item.downloaded
                      ? 'check_circle'
                      : item.isCatalog
                        ? 'chevron_right'
                        : 'download'}
                  </span>
                </li>
              ))}
            </ul>

            {remotePage !== null &&
              !remoteBusy &&
              remoteError === null &&
              remotePage.items.length === 0 && (
                <div className="empty-state">
                  <span className="empty-state__icon ms" aria-hidden="true">
                    {remoteQuery.trim() !== '' ? 'search_off' : 'folder_open'}
                  </span>
                  <p className="empty-state__title">
                    {remoteQuery.trim() !== ''
                      ? `No results for “${remoteQuery.trim()}”`
                      : 'This folder is empty'}
                  </p>
                  <p className="empty-state__text">
                    {remoteQuery.trim() !== ''
                      ? 'Try a different search.'
                      : remotePath
                        ? 'There are no books in this folder.'
                        : 'This library has no books yet.'}
                  </p>
                  {remoteQuery.trim() !== '' ? (
                    <button
                      type="button"
                      className="btn btn--tonal"
                      onClick={() => {
                        setRemoteQuery('');
                        void browse(sourceForTab(activeTab), remotePath);
                      }}
                    >
                      Clear search
                    </button>
                  ) : remotePath ? (
                    <button type="button" className="btn btn--tonal" onClick={remoteBack}>
                      Back to library
                    </button>
                  ) : null}
                </div>
              )}

            {remoteBusy && (
              <p className="screen__sub desk-note" role="status">
                Loading…
              </p>
            )}
          </Tabs.Content>
        ))}
      </Tabs.Root>

      {activeTab === 'Local' && windowClass !== 'medium' && (
        <button
          className="fab"
          aria-label="Import"
          disabled={uploading !== null}
          onClick={openFilePicker}
        >
          <span className="ms" aria-hidden="true">
            add
          </span>
        </button>
      )}

      <ConfirmDialog
        open={deleteTarget !== null}
        title="Delete document?"
        description={
          deleteTarget
            ? `“${deleteTarget.title}” will be removed from your library and reader. This cannot be undone.`
            : ''
        }
        confirmLabel={deleting ? 'Deleting…' : 'Delete document'}
        busy={deleting}
        error={deleteError}
        onCancel={cancelDelete}
        onConfirm={() => void confirmDelete()}
      />
    </section>
  );
}
