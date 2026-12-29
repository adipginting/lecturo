import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  ApiError,
  api,
  type ConversationWithMessagesDto,
  type MessageDto,
  type SavedPromptDto,
} from '../../core/api';
import { isMathEnabled } from '../../core/storage';
import { renderMath, splitMath } from '../../core/math';
import './chat-panel.scss';

export interface QueuedTurn {
  id: number;
  content: string;
  imageId?: string | null;
  promptId?: string | null;
}

export interface ChatPanelProps {
  mode: 'draft' | 'conversation';
  conversationId: string | null;
  documentId: string | null;
  excerpt: string;
  imageId: string | null;
  provider?: string;
  /** Bumped by the reader when an excerpt was appended out of band, to reload. */
  reloadToken?: number;
  /** A turn handed in by the reader (an excerpt or screenshot for an open chat). */
  queuedTurn?: QueuedTurn | null;
  onQueuedTurnConsumed?: (turnId: number) => void;
  onConversationUpdated?: (conversation: ConversationWithMessagesDto) => void;
  onClose: () => void;
  onStarted: (conversationId: string) => void;
}

interface FailedTurn {
  content: string;
  promptId?: string;
  imageId?: string | null;
  partial: string;
  stopped: boolean;
  optimisticId: string | null;
}

type DeliveryState = 'sending' | 'sent' | 'failed';

interface ChatMessage extends MessageDto {
  delivery?: DeliveryState;
  localImageId?: string | null;
}

type MarkdownBlock =
  | { type: 'paragraph'; text: string }
  | { type: 'list'; ordered: boolean; items: string[] }
  | { type: 'code'; lang: string; code: string };

const UNORDERED_ITEM = /^\s*[-*+]\s+(.*)$/;
const ORDERED_ITEM = /^\s*\d+[.)]\s+(.*)$/;

/** Only absolute web and mail links are rendered as anchors. */
export function isSafeLinkUrl(url: string): boolean {
  return /^(https?:\/\/|mailto:)/i.test(url.trim());
}

/** Formats a message's timestamp as a compact local clock time. */
export function formatMessageTime(createdAt: string): string {
  const date = new Date(createdAt);
  if (Number.isNaN(date.getTime())) return '';
  const hours = String(date.getHours()).padStart(2, '0');
  const minutes = String(date.getMinutes()).padStart(2, '0');
  return `${hours}:${minutes}`;
}

/**
 * Splits an assistant reply into the small Markdown subset the panel renders.
 * Fenced code blocks, paragraphs, and ordered/unordered lists; anything else is
 * left as literal text.
 */
export function parseMarkdown(source: string): MarkdownBlock[] {
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  const blocks: MarkdownBlock[] = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index]!;
    const fence = /^\s*```\s*([\w-]*)\s*$/.exec(line);
    if (fence) {
      const code: string[] = [];
      index += 1;
      while (index < lines.length && !/^\s*```\s*$/.test(lines[index]!)) {
        code.push(lines[index]!);
        index += 1;
      }
      if (index < lines.length) index += 1;
      blocks.push({ type: 'code', lang: fence[1] ?? '', code: code.join('\n') });
      continue;
    }

    if (line.trim() === '') {
      index += 1;
      continue;
    }

    const unordered = UNORDERED_ITEM.exec(line);
    const ordered = unordered ? null : ORDERED_ITEM.exec(line);
    if (unordered || ordered) {
      const isOrdered = ordered !== null;
      const items: string[] = [];
      while (index < lines.length) {
        const current = lines[index]!;
        const match = isOrdered ? ORDERED_ITEM.exec(current) : UNORDERED_ITEM.exec(current);
        if (!match) break;
        items.push(match[1]!);
        index += 1;
      }
      blocks.push({ type: 'list', ordered: isOrdered, items });
      continue;
    }

    const paragraph: string[] = [];
    while (index < lines.length) {
      const current = lines[index]!;
      if (
        current.trim() === '' ||
        /^\s*```/.test(current) ||
        UNORDERED_ITEM.test(current) ||
        ORDERED_ITEM.test(current)
      ) {
        break;
      }
      paragraph.push(current);
      index += 1;
    }
    if (paragraph.length === 0) {
      index += 1;
      continue;
    }
    blocks.push({ type: 'paragraph', text: paragraph.join('\n') });
  }

  return blocks;
}

function isWordCharacter(value: string | undefined): boolean {
  return value !== undefined && /[A-Za-z0-9]/.test(value);
}

/**
 * Inline subset: bold, italic, inline code, safe links, and explicit line
 * breaks. Everything is returned as React nodes, so reply text is never parsed
 * as HTML.
 */
function renderInlineMarkdown(text: string, keyPrefix: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  let buffer = '';
  let index = 0;
  let key = 0;

  const flush = (): void => {
    if (buffer) {
      nodes.push(buffer);
      buffer = '';
    }
  };
  const push = (node: ReactNode): void => {
    flush();
    nodes.push(node);
  };

  while (index < text.length) {
    const char = text[index]!;

    if (char === '\n') {
      push(<br key={`${keyPrefix}-br-${key}`} />);
      key += 1;
      index += 1;
      continue;
    }

    if (char === '`') {
      const end = text.indexOf('`', index + 1);
      if (end > index + 1) {
        push(
          <code key={`${keyPrefix}-code-${key}`} className="chat__inline-code">
            {text.slice(index + 1, end)}
          </code>,
        );
        key += 1;
        index = end + 1;
        continue;
      }
    }

    if (char === '*' || char === '_') {
      const double = text.startsWith(char + char, index);
      const marker = double ? char + char : char;
      const opensAtBoundary = char !== '_' || !isWordCharacter(text[index - 1]);
      if (opensAtBoundary) {
        const start = index + marker.length;
        const end = text.indexOf(marker, start);
        if (end > start) {
          const inner = text.slice(start, end);
          const closesAtBoundary = char !== '_' || !isWordCharacter(text[end + marker.length]);
          const balanced = inner.trim().length > 0 && inner === inner.trim();
          if (closesAtBoundary && balanced) {
            const children = renderInlineMarkdown(inner, `${keyPrefix}-${key}`);
            push(
              double ? (
                <strong key={`${keyPrefix}-strong-${key}`}>{children}</strong>
              ) : (
                <em key={`${keyPrefix}-em-${key}`}>{children}</em>
              ),
            );
            key += 1;
            index = end + marker.length;
            continue;
          }
        }
      }
    }

    if (char === '[') {
      const closeLabel = text.indexOf(']', index + 1);
      if (closeLabel > index + 1 && text[closeLabel + 1] === '(') {
        const closeUrl = text.indexOf(')', closeLabel + 2);
        if (closeUrl > closeLabel + 2) {
          const label = text.slice(index + 1, closeLabel);
          const url = text.slice(closeLabel + 2, closeUrl).trim();
          if (isSafeLinkUrl(url)) {
            push(
              <a key={`${keyPrefix}-a-${key}`} href={url} target="_blank" rel="noopener noreferrer">
                {renderInlineMarkdown(label, `${keyPrefix}-a${key}`)}
              </a>,
            );
            key += 1;
            index = closeUrl + 1;
            continue;
          }
          // Unsafe link targets are never emitted as anchors; keep the label as prose.
          buffer += label;
          index = closeUrl + 1;
          continue;
        }
      }
    }

    buffer += char;
    index += 1;
  }

  flush();
  return nodes;
}

function renderInline(text: string, mathEnabled: boolean, keyPrefix: string): ReactNode[] {
  if (!mathEnabled) return renderInlineMarkdown(text, keyPrefix);

  const segments = splitMath(text);
  const nodes: ReactNode[] = [];
  segments.forEach((segment, index) => {
    if (segment.kind === 'math') {
      nodes.push(
        <span
          key={`${keyPrefix}-math-${index}`}
          className={segment.display ? 'chat__math chat__math--display' : 'chat__math'}
          dangerouslySetInnerHTML={{ __html: renderMath(segment.value, segment.display) }}
        />,
      );
    } else {
      nodes.push(...renderInlineMarkdown(segment.value, `${keyPrefix}-t${index}`));
    }
  });
  return nodes;
}

/** Renders the sanitized Markdown subset used for assistant replies. */
export function MarkdownText({ text, mathEnabled }: { text: string; mathEnabled: boolean }) {
  const blocks = parseMarkdown(text);
  return (
    <>
      {blocks.map((block, blockKey) => {
        if (block.type === 'code') {
          return (
            <pre
              key={`b-${blockKey}`}
              className="chat__code-block"
              data-lang={block.lang || undefined}
            >
              <code>{block.code}</code>
            </pre>
          );
        }
        if (block.type === 'list') {
          const items = block.items.map((item, itemKey) => (
            <li key={`i-${itemKey}`}>
              {renderInline(item, mathEnabled, `b${blockKey}-i${itemKey}`)}
            </li>
          ));
          return block.ordered ? (
            <ol key={`b-${blockKey}`} className="chat__list chat__list--ordered">
              {items}
            </ol>
          ) : (
            <ul key={`b-${blockKey}`} className="chat__list chat__list--unordered">
              {items}
            </ul>
          );
        }
        return (
          <p key={`b-${blockKey}`} className="chat__paragraph">
            {renderInline(block.text, mathEnabled, `b${blockKey}`)}
          </p>
        );
      })}
    </>
  );
}

function MessageText({ text, mathEnabled }: { text: string; mathEnabled: boolean }) {
  if (!mathEnabled) return <>{text}</>;

  const segments = splitMath(text);
  return (
    <>
      {segments.map((segment, index) =>
        segment.kind === 'math' ? (
          <span
            key={index}
            dangerouslySetInnerHTML={{ __html: renderMath(segment.value, segment.display) }}
          />
        ) : (
          <span key={index}>{segment.value}</span>
        ),
      )}
    </>
  );
}

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}

function isAbortError(caught: unknown): boolean {
  return (
    typeof caught === 'object' &&
    caught !== null &&
    'name' in caught &&
    (caught as { name?: unknown }).name === 'AbortError'
  );
}

export default function ChatPanel({
  conversationId,
  documentId,
  excerpt,
  imageId,
  provider = '',
  reloadToken = 0,
  queuedTurn = null,
  onQueuedTurnConsumed,
  onConversationUpdated,
  onClose,
  onStarted,
}: ChatPanelProps) {
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [prompts, setPrompts] = useState<SavedPromptDto[]>([]);
  const [composer, setComposer] = useState('');
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [streamingText, setStreamingText] = useState('');
  const [failedTurn, setFailedTurn] = useState<FailedTurn | null>(null);
  const [conversationTitle, setConversationTitle] = useState('');
  const [historyLoading, setHistoryLoading] = useState(conversationId !== null);
  const [historyError, setHistoryError] = useState<string | null>(null);
  const [loadNonce, setLoadNonce] = useState(0);
  const [seedExcerpt, setSeedExcerpt] = useState(excerpt);
  const [seedImageId, setSeedImageId] = useState<string | null>(imageId);
  const [announcement, setAnnouncement] = useState('');
  const [mathEnabled] = useState(() => isMathEnabled());

  const loadedConversation = useRef<string | null>(null);
  const loadedToken = useRef(-1);
  const activeConversationRef = useRef<string | null>(conversationId);
  const streamingConversationRef = useRef<string | null>(null);
  const generationRef = useRef(0);
  const reconciliationRef = useRef(0);
  const handledQueuedRef = useRef<number | null>(null);
  const isDraftRef = useRef(false);
  const bodyRef = useRef<HTMLDivElement>(null);
  const composerRef = useRef<HTMLTextAreaElement>(null);
  const pinnedToBottom = useRef(true);
  const streamingRef = useRef('');
  const abortRef = useRef<AbortController | null>(null);
  const localIdRef = useRef(0);

  const destination = provider ? (provider === 'lecturo' ? 'Lecturo relay' : 'Your key') : '';
  const imageSrc = seedImageId ? api.imageUrl(seedImageId) : null;
  const placeholder = seedExcerpt ? 'Ask about this excerpt' : 'Ask about this page';
  const title = conversationId ? conversationTitle || 'Chat' : 'New chat';
  const historyBusy = historyLoading || historyError !== null;
  const composerDisabled = historyBusy;

  useEffect(() => {
    let active = true;
    api
      .listPrompts()
      .then((list) => {
        if (active) setPrompts(list);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    return () => {
      generationRef.current += 1;
      abortRef.current?.abort();
    };
  }, []);

  // Drafts follow the seed the reader hands over; a conversation keeps its own.
  useEffect(() => {
    if (conversationId === null) {
      setSeedExcerpt(excerpt);
      setSeedImageId(imageId);
    }
  }, [conversationId, excerpt, imageId]);

  // Switching conversations aborts the old stream and clears its state so the
  // previous thread can never leak into the next one.
  useEffect(() => {
    const previous = activeConversationRef.current;
    if (previous === conversationId) return;
    const ownStream =
      conversationId !== null && streamingConversationRef.current === conversationId;
    activeConversationRef.current = conversationId;
    if (ownStream) return;

    generationRef.current += 1;
    reconciliationRef.current += 1;
    abortRef.current?.abort();
    abortRef.current = null;
    streamingRef.current = '';
    streamingConversationRef.current = null;
    setStreamingText('');
    setSending(false);
    setFailedTurn(null);
    setError(null);
    setConversationTitle('');
    setHistoryError(null);
    setAnnouncement('');
    isDraftRef.current = false;
    setMessages([]);
    loadedConversation.current = null;
    loadedToken.current = -1;
    if (conversationId === null) {
      setHistoryLoading(false);
    } else {
      setHistoryLoading(true);
      setSeedExcerpt('');
      setSeedImageId(null);
    }
  }, [conversationId]);

  useEffect(() => {
    if (!conversationId) return;
    if (loadedConversation.current === conversationId && loadedToken.current === reloadToken) {
      return;
    }
    if (
      streamingConversationRef.current === conversationId &&
      loadedConversation.current === conversationId
    ) {
      return;
    }
    let active = true;
    const generation = generationRef.current;
    setHistoryError(null);
    setHistoryLoading(true);
    api
      .getConversation(conversationId)
      .then((conversation) => {
        if (!active || generation !== generationRef.current) return;
        loadedConversation.current = conversationId;
        loadedToken.current = reloadToken;
        setConversationTitle(conversation.title ?? '');
        setMessages(conversation.messages);
        setSeedExcerpt(conversation.excerpt ?? '');
        setSeedImageId(conversation.contextImageId ?? null);
        isDraftRef.current = Boolean(conversation.isDraft);
        setHistoryError(null);
        setHistoryLoading(false);
      })
      .catch((caught: unknown) => {
        if (!active || generation !== generationRef.current) return;
        setHistoryError(message(caught, 'Could not load this conversation.'));
        setHistoryLoading(false);
      });
    return () => {
      active = false;
    };
  }, [conversationId, reloadToken, loadNonce]);

  const scrollToBottomIfPinned = (): void => {
    const body = bodyRef.current;
    if (!body || !pinnedToBottom.current) return;
    body.scrollTop = body.scrollHeight;
  };

  useEffect(() => {
    scrollToBottomIfPinned();
    // Follow the transcript as it grows unless the reader scrolled away.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [messages, streamingText, failedTurn, historyLoading]);

  useEffect(() => {
    const input = composerRef.current;
    if (!input) return;
    input.style.height = 'auto';
    const next = input.scrollHeight;
    input.style.height = next > 0 ? `${Math.min(next, 168)}px` : '';
  }, [composer]);

  const onBodyScroll = (): void => {
    const body = bodyRef.current;
    if (!body) return;
    pinnedToBottom.current = body.scrollHeight - body.scrollTop - body.clientHeight <= 32;
  };

  const refreshAfterReply = (
    id: string,
    reply: MessageDto,
    generation: number,
    reconciliation: number,
  ): void => {
    void api
      .getConversation(id)
      .then((conversation) => {
        if (generation !== generationRef.current || activeConversationRef.current !== id) return;
        setConversationTitle(conversation.title ?? '');
        setSeedExcerpt(conversation.excerpt ?? '');
        setSeedImageId(conversation.contextImageId ?? null);
        if (reconciliation === reconciliationRef.current) {
          setMessages((previous) => {
            const server = conversation.messages as ChatMessage[];
            const hasReply = server.some((item) => item.id === reply.id);
            const merged = hasReply ? [...server] : [...server, { ...reply }];
            const ids = new Set(merged.map((item) => item.id));
            const pending = previous.filter(
              (item) =>
                item.id.startsWith('local-') && item.delivery === 'sending' && !ids.has(item.id),
            );
            return [...merged, ...pending];
          });
          loadedConversation.current = id;
          loadedToken.current = reloadToken;
        }
        onConversationUpdated?.(conversation);
      })
      .catch(() => {
        /* Metadata refresh is best-effort; the transcript already has the reply. */
      });
  };

  const send = async (text?: string, promptId?: string, imageIdArg?: string): Promise<void> => {
    const fromComposer = text === undefined;
    const content = (text ?? composer).trim();
    if ((!content && !imageIdArg) || sending || historyBusy) return;

    const generation = generationRef.current;
    reconciliationRef.current += 1;
    const reconciliation = reconciliationRef.current;
    const controller = new AbortController();
    abortRef.current = controller;
    streamingRef.current = '';
    pinnedToBottom.current = true;

    setSending(true);
    setError(null);
    setFailedTurn(null);
    setStreamingText('');
    setAnnouncement('Generating reply…');
    setComposer((current) => {
      if (fromComposer || current.trim() === content) return '';
      return current;
    });

    localIdRef.current += 1;
    const optimisticId = `local-${Date.now()}-${localIdRef.current}`;
    const optimistic: ChatMessage = {
      id: optimisticId,
      conversationId: conversationId ?? '',
      role: 'user',
      content,
      isSummary: false,
      superseded: false,
      createdAt: new Date().toISOString(),
      delivery: 'sending',
      localImageId: imageIdArg ?? null,
    };
    setMessages((previous) => [...previous, optimistic]);

    let targetId = conversationId;

    try {
      if (!targetId) {
        const created = await api.createConversation({
          excerpt: excerpt || content,
          documentId,
          promptId: promptId ?? null,
          ...(imageIdArg ? { imageId: imageIdArg } : {}),
        });
        if (generation !== generationRef.current) return;
        targetId = created.id;
        // The optimistic turn and the stream cover this conversation; do not
        // reload it over the top from the effect when the parent sets the id.
        streamingConversationRef.current = created.id;
        loadedConversation.current = created.id;
        loadedToken.current = reloadToken;
        isDraftRef.current = true;
        setConversationTitle(created.title ?? '');
        setSeedExcerpt(created.excerpt ?? excerpt);
        setSeedImageId(created.contextImageId ?? imageIdArg ?? null);
        onStarted(created.id);
      } else {
        streamingConversationRef.current = targetId;
      }
      setMessages((previous) =>
        previous.map((item) =>
          item.id === optimisticId ? { ...item, conversationId: targetId ?? '' } : item,
        ),
      );

      const reply = await api.streamMessage(
        targetId,
        content,
        (delta) => {
          if (generation !== generationRef.current) return;
          streamingRef.current += delta;
          setStreamingText(streamingRef.current);
        },
        controller.signal,
        imageIdArg,
      );
      if (generation !== generationRef.current) return;

      streamingRef.current = '';
      setStreamingText('');
      setMessages((previous) => [
        ...previous.map((item) =>
          item.id === optimisticId ? { ...item, delivery: 'sent' as const } : item,
        ),
        { ...reply },
      ]);
      setFailedTurn(null);
      setAnnouncement('Reply complete.');
      if (isDraftRef.current) {
        isDraftRef.current = false;
        // First reply landed: the draft is now a conversation. The parent uses
        // this notification to refresh titles and Drafts/Conversations lists.
        onStarted(targetId);
      }
      setComposer((current) =>
        fromComposer && content !== '' && current.trim() === '' ? '' : current,
      );
      refreshAfterReply(targetId, reply, generation, reconciliation);
    } catch (caught) {
      if (generation !== generationRef.current) return;
      const stopped = controller.signal.aborted || isAbortError(caught);
      const partial = streamingRef.current;
      streamingRef.current = '';
      setStreamingText('');
      if (stopped) {
        setMessages((previous) =>
          previous.map((item) =>
            item.id === optimisticId ? { ...item, delivery: 'sent' as const } : item,
          ),
        );
        setAnnouncement('Reply stopped.');
        setFailedTurn({
          content,
          promptId,
          imageId: imageIdArg,
          partial,
          stopped: true,
          optimisticId,
        });
      } else {
        setMessages((previous) =>
          previous.map((item) =>
            item.id === optimisticId ? { ...item, delivery: 'failed' as const } : item,
          ),
        );
        setAnnouncement('Reply failed.');
        const failureMessage = message(caught, 'The model could not be reached.');
        setFailedTurn({
          content,
          promptId,
          imageId: imageIdArg,
          partial,
          stopped: false,
          optimisticId,
        });
        setError(failureMessage);
        if (fromComposer) {
          setComposer((current) => (current === '' ? content : current));
        }
      }
    } finally {
      if (generation === generationRef.current) {
        if (abortRef.current === controller) abortRef.current = null;
        setSending(false);
      }
      if (streamingConversationRef.current === targetId) streamingConversationRef.current = null;
    }
  };

  // A turn handed in by the reader streams once the thread is ready.
  useEffect(() => {
    const turn = queuedTurn;
    if (!turn) return;
    if (handledQueuedRef.current === turn.id) return;
    if (sending || historyBusy) return;
    if (conversationId !== null && loadedConversation.current !== conversationId) return;
    if (turn.content.trim() === '' && !turn.imageId) return;
    handledQueuedRef.current = turn.id;
    onQueuedTurnConsumed?.(turn.id);
    void send(turn.content, turn.promptId ?? undefined, turn.imageId ?? undefined);
    // send reads the current composer/conversation props; the turn and ready state are the triggers.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [queuedTurn, sending, historyBusy, conversationId]);

  const stop = (): void => {
    abortRef.current?.abort();
  };

  const retry = (): void => {
    const failed = failedTurn;
    if (!failed || sending || historyBusy) return;
    if (failed.optimisticId) {
      setMessages((previous) => previous.filter((item) => item.id !== failed.optimisticId));
    }
    setFailedTurn(null);
    void send(failed.content, failed.promptId, failed.imageId ?? undefined);
  };

  const usePrompt = (prompt: SavedPromptDto): void => {
    void send(prompt.body, prompt.id);
  };

  const messageContent = (item: ChatMessage): ReactNode => {
    if (item.role === 'user') {
      if (!item.content) {
        return item.localImageId ? <span className="bubble__caption">Screenshot</span> : null;
      }
      return <MessageText text={item.content} mathEnabled={mathEnabled} />;
    }
    return <MarkdownText text={item.content} mathEnabled={mathEnabled} />;
  };

  return (
    <section className="chat">
      <header className="chat__head">
        <button className="icon-btn" aria-label="Close" title="Close chat" onClick={onClose}>
          <span className="ms" aria-hidden="true">
            arrow_back
          </span>
        </button>
        <span className="chat__title chat__title--thread" title={title}>
          {title}
        </span>
        <span className="chat__meta-right">
          {provider}
          {provider && destination ? ` · ${destination}` : ''}
          {sending ? ' · Streaming…' : ''}
        </span>
      </header>

      <p className="sr-only" role="status" aria-live="polite" aria-atomic="true">
        {announcement}
      </p>

      <div className="chat__body" ref={bodyRef} onScroll={onBodyScroll}>
        {imageSrc && (
          <article className="excerpt">
            <span className="excerpt__label">Original screenshot</span>
            <img className="excerpt__image" src={imageSrc} alt="Captured passage" />
          </article>
        )}
        {seedExcerpt && (
          <article className="excerpt">
            <span className="excerpt__label">Original excerpt</span>
            <span className="excerpt__text">{seedExcerpt}</span>
          </article>
        )}

        <div
          className="chat__transcript"
          role="log"
          aria-live="off"
          aria-label="Conversation"
          aria-busy={sending || historyLoading}
        >
          {historyLoading && messages.length === 0 && (
            <div className="chat__loading" role="status" aria-label="Loading conversation">
              <span className="skeleton skeleton--line" />
              <span className="skeleton skeleton--line chat__loading-short" />
              <span className="skeleton skeleton--line" />
              <span className="sr-only">Loading conversation…</span>
            </div>
          )}
          {historyError !== null && (
            <div className="banner-error chat__load-error" role="alert">
              <span>{historyError}</span>
              <button
                className="btn btn--outlined chat__retry"
                onClick={() => setLoadNonce((count) => count + 1)}
              >
                Retry
              </button>
            </div>
          )}
          {historyError === null &&
            messages.map((item) => {
              const delivery = item.delivery ?? 'sent';
              const time = formatMessageTime(item.createdAt);
              return (
                <div
                  key={item.id}
                  className={`bubble-row${
                    item.role === 'user' ? ' bubble-row--user' : ' bubble-row--assistant'
                  }`}
                >
                  <div
                    className={`bubble${
                      item.role === 'user' ? ' bubble--user' : ' bubble--assistant'
                    }${delivery === 'failed' ? ' bubble--failed' : ''}`}
                  >
                    {item.localImageId && (
                      <img
                        className="bubble__image"
                        src={api.imageUrl(item.localImageId)}
                        alt="Captured passage"
                      />
                    )}
                    {messageContent(item)}
                  </div>
                  <div className="bubble__meta">
                    {time !== '' && <time dateTime={item.createdAt}>{time}</time>}
                    {item.role === 'user' && (
                      <span className={`bubble__status bubble__status--${delivery}`}>
                        {delivery === 'sending'
                          ? 'Sending…'
                          : delivery === 'failed'
                            ? 'Not sent'
                            : 'Delivered'}
                      </span>
                    )}
                  </div>
                </div>
              );
            })}
          {historyError === null && streamingText !== '' && (
            <div className="bubble bubble--assistant bubble--streaming">
              <MarkdownText text={streamingText} mathEnabled={mathEnabled} />
            </div>
          )}
          {historyError === null && failedTurn && (
            <div className="chat__failed" role="group" aria-label="Failed reply">
              {failedTurn.partial !== '' && (
                <div className="bubble bubble--assistant bubble--partial">
                  <MarkdownText text={failedTurn.partial} mathEnabled={mathEnabled} />
                </div>
              )}
              <div className="chat__failed-note">
                <span>{failedTurn.stopped ? 'Reply stopped.' : 'Reply failed.'}</span>
                <button
                  className="btn btn--outlined chat__retry"
                  disabled={sending || historyBusy}
                  onClick={retry}
                >
                  Retry
                </button>
              </div>
            </div>
          )}
        </div>
      </div>

      {prompts.length > 0 && (
        <div className="chips chat__prompts" role="group" aria-label="Saved prompts">
          {prompts.map((prompt) => (
            <button
              key={prompt.id}
              className="chip"
              disabled={sending || composerDisabled}
              onClick={() => usePrompt(prompt)}
            >
              {prompt.title}
            </button>
          ))}
        </div>
      )}

      {error !== null && (
        <p className="banner-error chat__composer-error" role="alert">
          {error}
        </p>
      )}

      <footer className="composer">
        <textarea
          ref={composerRef}
          className="composer__input"
          rows={1}
          placeholder={placeholder}
          aria-label={placeholder}
          value={composer}
          disabled={composerDisabled}
          onChange={(event) => setComposer(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
              event.preventDefault();
              void send();
            }
          }}
        />
        {sending ? (
          <button className="icon-btn composer__stop" aria-label="Stop" title="Stop" onClick={stop}>
            <span className="ms" aria-hidden="true">
              stop
            </span>
          </button>
        ) : (
          <button
            className="icon-btn composer__send"
            aria-label="Send"
            title="Send"
            disabled={!composer.trim() || composerDisabled}
            onClick={() => void send()}
          >
            <span className="ms" aria-hidden="true">
              send
            </span>
          </button>
        )}
      </footer>
    </section>
  );
}
