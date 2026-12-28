import * as Dialog from '@radix-ui/react-dialog';
import * as Tabs from '@radix-ui/react-tabs';
import { useEffect, useState, type FormEvent, type MouseEvent } from 'react';
import { useSearchParams } from 'react-router';
import ChatPanel from '../components/chat-panel/chat-panel';
import { ApiError, api, type ConversationDto } from '../core/api';
import { useWindowClass } from '../core/layout';
import './chats.scss';

type Tab = 'Drafts' | 'Conversations';

const TABS: Tab[] = ['Drafts', 'Conversations'];

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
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
  const [selectedId, setSelectedId] = useState<string | null>(() =>
    searchParams.get('conversation'),
  );
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [renameTarget, setRenameTarget] = useState<ConversationDto | null>(null);
  const [renameValue, setRenameValue] = useState('');

  const status = tab === 'Drafts' ? 'draft' : 'sent';
  const selected = conversations.find((conversation) => conversation.id === selectedId) ?? null;

  const load = async (statusToLoad: 'draft' | 'sent' = status): Promise<void> => {
    setBusy(true);
    try {
      const loaded = await api.listConversations({ status: statusToLoad });
      setConversations(loaded);
      setSelectedId((previous) => previous ?? loaded[0]?.id ?? null);
      setError(null);
    } catch (caught) {
      setError(message(caught, 'Could not load conversations.'));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    void load();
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
  };

  const submitRename = async (event: FormEvent<HTMLFormElement>): Promise<void> => {
    event.preventDefault();
    const title = renameValue.trim();
    if (!title || !renameTarget) return;
    try {
      const updated = await api.updateConversation(renameTarget.id, { title });
      setConversations((list) =>
        list.map((conversation) => (conversation.id === updated.id ? updated : conversation)),
      );
      setRenameTarget(null);
    } catch (caught) {
      setError(message(caught, 'Could not rename that conversation.'));
    }
  };

  const remove = async (conversation: ConversationDto): Promise<void> => {
    try {
      await api.deleteConversation(conversation.id);
      setConversations((list) => list.filter((item) => item.id !== conversation.id));
      setSelectedId((previous) => (previous === conversation.id ? null : previous));
    } catch (caught) {
      setError(message(caught, 'Could not delete that conversation.'));
    }
  };

  /** A draft that got its first reply is now a conversation: move it across. */
  const onSent = (): void => {
    if (tab === 'Drafts') void load();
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
    >
      <div className="chats__list">
        <div className="screen__bar">
          <h1 className="screen__title">Chats</h1>
        </div>

        <Tabs.Root value={tab} onValueChange={chooseTab}>
          <Tabs.List className="tabs">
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
            <p className="screen__sub">
              Drafts wait here until their first reply lands; then they become conversations.
            </p>
          </Tabs.Content>
          <Tabs.Content value="Conversations" />
        </Tabs.Root>

        {error !== null && (
          <p className="banner-error" role="alert">
            {error}
          </p>
        )}

        {conversations.length === 0 && !busy && (
          <p className="screen__sub" style={{ marginTop: 20 }}>
            Nothing here yet. Select a passage while reading and choose Ask AI.
          </p>
        )}

        <div className="stack" style={{ marginTop: 20 }}>
          {conversations.map((conversation) => (
            <article
              key={conversation.id}
              className={`card${conversation.id === selectedId ? ' card--active' : ''}`}
              style={{ cursor: 'pointer' }}
              onClick={() => select(conversation)}
            >
              <span className="card__title">{conversation.title}</span>
              <span className="card__meta">{conversation.excerpt || 'A screenshot'}</span>
              <span className="card__meta">
                {conversation.documentTitle || 'No document'} · {conversation.provider}
              </span>
              <div className="card__actions">
                {tab === 'Conversations' && (
                  <button
                    className="icon-btn"
                    aria-label="Rename"
                    onClick={(event: MouseEvent) => {
                      event.stopPropagation();
                      openRename(conversation);
                    }}
                  >
                    <span className="ms">edit</span>
                  </button>
                )}
                <button
                  className="icon-btn"
                  aria-label="Delete"
                  onClick={(event: MouseEvent) => {
                    event.stopPropagation();
                    void remove(conversation);
                  }}
                >
                  <span className="ms">delete</span>
                </button>
              </div>
            </article>
          ))}
        </div>
      </div>

      {selected &&
        (windowClass === 'compact' ? (
          <Dialog.Root
            open
            onOpenChange={(open) => {
              if (!open) closePanel();
            }}
          >
            <Dialog.Portal>
              <Dialog.Overlay className="dialog-overlay" />
              <Dialog.Content
                className="dialog-content chats-chat-dialog"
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
          if (!open) setRenameTarget(null);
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
                  value={renameValue}
                  onChange={(event) => setRenameValue(event.target.value)}
                />
              </label>
              <div className="dialog-actions">
                <button type="button" className="btn" onClick={() => setRenameTarget(null)}>
                  Cancel
                </button>
                <button type="submit" className="btn btn--filled">
                  Save
                </button>
              </div>
            </form>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </section>
  );
}
