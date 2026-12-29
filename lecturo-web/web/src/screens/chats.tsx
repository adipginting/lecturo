import * as Dialog from '@radix-ui/react-dialog';
import * as Tabs from '@radix-ui/react-tabs';
import { useEffect, useState, type FormEvent } from 'react';
import { useSearchParams } from 'react-router';
import ChatPanel from '../components/chat-panel/chat-panel';
import ConfirmDialog from '../components/confirm-dialog';
import { ApiError, api, type ConversationDto } from '../core/api';
import { useWindowClass } from '../core/layout';
import { findProvider } from '../domain/providers';
import './chats.scss';

type Tab = 'Drafts' | 'Conversations';

type LoadState = 'loading' | 'ready' | 'error';

const TABS: Tab[] = ['Drafts', 'Conversations'];

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}

function conversationName(conversation: ConversationDto): string {
  return conversation.title.trim() === '' ? 'Untitled conversation' : conversation.title;
}

function providerLabel(provider: string): string {
  return findProvider(provider)?.label ?? provider;
}

/**
 * One surface, two tabs: Drafts (a conversation with no sentAt) and
 * Conversations (sent once their first reply landed).
 */
export default function ChatsScreen() {
  const windowClass = useWindowClass();
  const [searchParams] = useSearchParams();
  const [tab, setTab] = useState<Tab>('Conversations');
  const [conversations, setConversations] = useState<ConversationDto[]>([]);
  const [loadState, setLoadState] = useState<LoadState>('loading');
  const [selectedId, setSelectedId] = useState<string | null>(() =>
    searchParams.get('conversation'),
  );
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [renameTarget, setRenameTarget] = useState<ConversationDto | null>(null);
  const [renameValue, setRenameValue] = useState('');
  const [renameError, setRenameError] = useState<string | null>(null);
  const [renaming, setRenaming] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<ConversationDto | null>(null);
  const [deleting, setDeleting] = useState(false);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const status = tab === 'Drafts' ? 'draft' : 'sent';
  const selected = conversations.find((conversation) => conversation.id === selectedId) ?? null;

  const load = async (statusToLoad: 'draft' | 'sent' = status, initial = false): Promise<void> => {
    if (initial) setLoadState('loading');
    setBusy(true);
    try {
      const loaded = await api.listConversations({ status: statusToLoad });
      setConversations(loaded);
      setSelectedId((previous) => {
        if (previous !== null) {
          return loaded.some((conversation) => conversation.id === previous) ? previous : null;
        }
        return windowClass === 'expanded' ? (loaded[0]?.id ?? null) : null;
      });
      setError(null);
      setLoadState('ready');
    } catch (caught) {
      setError(message(caught, 'Could not load conversations.'));
      if (initial) setLoadState('error');
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    void load(status, true);
    // Reload when the active tab changes; the function reads the current status.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab]);

  const chooseTab = (value: string): void => {
    const next = value as Tab;
    if (next === tab) return;
    setTab(next);
    setSelectedId(null);
  };

  const select = (conversation: ConversationDto): void => {
    setSelectedId(conversation.id);
  };

  const openRename = (conversation: ConversationDto): void => {
    setRenameTarget(conversation);
    setRenameValue(conversation.title ?? '');
    setRenameError(null);
  };

  const closeRename = (): void => {
    if (renaming) return;
    setRenameTarget(null);
    setRenameError(null);
  };

  const submitRename = async (event: FormEvent<HTMLFormElement>): Promise<void> => {
    event.preventDefault();
    const title = renameValue.trim();
    if (!renameTarget || renaming) return;
    if (!title) {
      setRenameError('Enter a title to save.');
      return;
    }
    setRenaming(true);
    setRenameError(null);
    try {
      const updated = await api.updateConversation(renameTarget.id, { title });
      setConversations((list) =>
        list.map((conversation) => (conversation.id === updated.id ? updated : conversation)),
      );
      setRenameTarget(null);
    } catch (caught) {
      setRenameError(message(caught, 'Could not rename that conversation.'));
    } finally {
      setRenaming(false);
    }
  };

  const openDelete = (conversation: ConversationDto): void => {
    setDeleteError(null);
    setDeleteTarget(conversation);
  };

  const cancelDelete = (): void => {
    if (deleting) return;
    setDeleteTarget(null);
    setDeleteError(null);
  };

  const confirmDelete = async (): Promise<void> => {
    if (!deleteTarget) return;
    const conversation = deleteTarget;
    setDeleting(true);
    setDeleteError(null);
    try {
      await api.deleteConversation(conversation.id);
      setDeleteTarget(null);
      setConversations((list) => list.filter((item) => item.id !== conversation.id));
      setSelectedId((previous) => (previous === conversation.id ? null : previous));
    } catch (caught) {
      setDeleteError(message(caught, 'Could not delete that conversation.'));
    } finally {
      setDeleting(false);
    }
  };

  /** A draft that got its first reply is now a conversation: move it across. */
  const onSent = (): void => {
    if (tab === 'Drafts') void load('draft');
  };

  const closePanel = (): void => {
    setSelectedId(null);
  };

  const panel = selected ? (
    <ChatPanel
      mode={selected.isDraft ? 'draft' : 'conversation'}
      conversationId={selected.id}
      documentId={selected.documentId ?? null}
      excerpt={selected.excerpt}
      imageId={selected.contextImageId ?? null}
      provider={selected.provider}
      onClose={closePanel}
      onStarted={onSent}
    />
  ) : null;

  return (
    <section
      className={`chats${windowClass === 'expanded' && selected ? ' chats--split' : ''}`}
      data-window={windowClass}
      aria-busy={busy}
    >
      <div className="chats__list">
        <div className="screen__bar">
          <h1 className="screen__title">Chats</h1>
        </div>

        <Tabs.Root value={tab} onValueChange={chooseTab}>
          <Tabs.List className="tabs" aria-label="Chat lists">
            {TABS.map((item) => (
              <Tabs.Trigger
                key={item}
                value={item}
                className={`tab${item === tab ? ' tab--active' : ''}`}
              >
                {item}
              </Tabs.Trigger>
            ))}
          </Tabs.List>
          <Tabs.Content value="Drafts">
            <p className="screen__sub desk-note">
              Drafts wait here until their first reply lands; then they become conversations.
            </p>
          </Tabs.Content>
          <Tabs.Content value="Conversations" />
        </Tabs.Root>

        {error !== null && loadState !== 'error' && (
          <p className="banner-error" role="alert">
            {error}
          </p>
        )}

        {loadState === 'loading' && (
          <div className="library-loading" role="status" aria-live="polite">
            <span className="sr-only">Loading conversations…</span>
            <div className="skeleton-list" aria-hidden="true">
              {[0, 1].map((item) => (
                <div className="skeleton-doc" key={item}>
                  <span className="skeleton-doc__lines">
                    <span className="skeleton skeleton--line skeleton--title" />
                    <span className="skeleton skeleton--line skeleton--meta" />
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
              forum
            </span>
            <p className="empty-state__title">Could not load conversations</p>
            <p className="empty-state__text">{error ?? 'Check your connection and try again.'}</p>
            <button className="btn btn--tonal" onClick={() => void load(status, true)}>
              Retry
            </button>
          </div>
        )}

        {loadState === 'ready' && conversations.length === 0 && (
          <div className="empty-state">
            <span className="empty-state__icon ms" aria-hidden="true">
              forum
            </span>
            <p className="empty-state__title">Nothing here yet</p>
            <p className="empty-state__text">Select a passage while reading and choose Ask AI.</p>
          </div>
        )}

        {loadState === 'ready' && conversations.length > 0 && (
          <div className="stack chats__stack">
            {conversations.map((conversation) => {
              const name = conversationName(conversation);
              const active = conversation.id === selectedId;
              return (
                <article
                  key={conversation.id}
                  className={`card chat-card${active ? ' card--active' : ''}`}
                >
                  <button
                    type="button"
                    className="chat-card__open"
                    aria-label={`Open ${name}`}
                    aria-pressed={active}
                    onClick={() => select(conversation)}
                  >
                    <span className="card__title">{name}</span>
                    <span className="card__meta">{conversation.excerpt || 'A screenshot'}</span>
                    <span className="card__meta">
                      {conversation.documentTitle || 'No document'} ·{' '}
                      {providerLabel(conversation.provider)}
                    </span>
                  </button>
                  <div className="card__actions">
                    {tab === 'Conversations' && (
                      <button
                        type="button"
                        className="icon-btn"
                        aria-label={`Rename ${name}`}
                        onClick={() => openRename(conversation)}
                      >
                        <span className="ms" aria-hidden="true">
                          edit
                        </span>
                      </button>
                    )}
                    <button
                      type="button"
                      className="icon-btn"
                      aria-label={`Delete ${name}`}
                      disabled={deleting}
                      onClick={() => openDelete(conversation)}
                    >
                      <span className="ms" aria-hidden="true">
                        delete
                      </span>
                    </button>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>

      {selected &&
        (windowClass !== 'expanded' ? (
          <Dialog.Root
            open
            onOpenChange={(open) => {
              if (!open) closePanel();
            }}
          >
            <Dialog.Portal>
              <Dialog.Overlay className="dialog-overlay" />
              <Dialog.Content
                className={`dialog-content chats-chat-dialog${
                  windowClass === 'medium' ? ' chats-chat-dialog--drawer' : ''
                }`}
                aria-describedby={undefined}
              >
                <Dialog.Title className="sr-only">{selected.title || 'Chat'}</Dialog.Title>
                {panel}
              </Dialog.Content>
            </Dialog.Portal>
          </Dialog.Root>
        ) : (
          <div className="chats__panel">{panel}</div>
        ))}

      <Dialog.Root
        open={renameTarget !== null}
        onOpenChange={(open) => {
          if (!open) closeRename();
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="dialog-overlay" />
          <Dialog.Content className="dialog-content rename-dialog" aria-describedby={undefined}>
            <Dialog.Title className="dialog-title">Rename conversation</Dialog.Title>
            <form onSubmit={(event) => void submitRename(event)}>
              <label className="field">
                <span>Conversation title</span>
                <input
                  className="text-field"
                  autoFocus
                  aria-invalid={renameError !== null || renameValue.trim() === ''}
                  aria-describedby="rename-error"
                  value={renameValue}
                  onChange={(event) => {
                    setRenameValue(event.target.value);
                    if (renameError !== null) setRenameError(null);
                  }}
                />
              </label>
              <p
                className={renameError !== null ? 'field-error' : 'field-hint'}
                id="rename-error"
                role={renameError !== null ? 'alert' : undefined}
              >
                {renameError ?? (renameValue.trim() === '' ? 'A title is required to save.' : '')}
              </p>
              <div className="dialog-actions">
                <button type="button" className="btn" disabled={renaming} onClick={closeRename}>
                  Cancel
                </button>
                <button
                  type="submit"
                  className="btn btn--filled"
                  disabled={renaming || renameValue.trim() === ''}
                >
                  {renaming ? 'Saving…' : 'Save'}
                </button>
              </div>
            </form>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>

      <ConfirmDialog
        open={deleteTarget !== null}
        title="Delete conversation?"
        description={
          deleteTarget
            ? `“${conversationName(deleteTarget)}” and its messages will be permanently deleted.`
            : ''
        }
        confirmLabel={deleting ? 'Deleting…' : 'Delete conversation'}
        busy={deleting}
        error={deleteError}
        onCancel={cancelDelete}
        onConfirm={() => void confirmDelete()}
      />
    </section>
  );
}
