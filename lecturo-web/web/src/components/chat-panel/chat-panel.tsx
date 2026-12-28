import { useEffect, useRef, useState } from 'react';
import { ApiError, api, type MessageDto, type SavedPromptDto } from '../../core/api';
import { isMathEnabled } from '../../core/storage';
import { renderMath, splitMath } from '../../core/math';
import './chat-panel.scss';

export interface ChatPanelProps {
  mode: 'draft' | 'conversation';
  conversationId: string | null;
  documentId: string | null;
  excerpt: string;
  imageId: string | null;
  provider?: string;
  /** Bumped by the reader when an excerpt was appended out of band, to reload. */
  reloadToken?: number;
  onClose: () => void;
  onStarted: (conversationId: string) => void;
}

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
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

export default function ChatPanel({
  mode,
  conversationId,
  documentId,
  excerpt,
  imageId,
  provider = '',
  reloadToken = 0,
  onClose,
  onStarted,
}: ChatPanelProps) {
  const [messages, setMessages] = useState<MessageDto[]>([]);
  const [prompts, setPrompts] = useState<SavedPromptDto[]>([]);
  const [composer, setComposer] = useState('');
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [streamingText, setStreamingText] = useState('');
  const [mathEnabled] = useState(() => isMathEnabled());

  const loadedConversation = useRef<string | null>(null);
  const loadedToken = useRef(-1);

  const destination = provider ? (provider === 'lecturo' ? 'Lecturo relay' : 'Your key') : '';
  const imageSrc = imageId ? api.imageUrl(imageId) : null;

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
    if (!conversationId) return;
    if (conversationId === loadedConversation.current && reloadToken === loadedToken.current) {
      return;
    }

    loadedConversation.current = conversationId;
    loadedToken.current = reloadToken;
    let active = true;
    api
      .getConversation(conversationId)
      .then((conversation) => {
        if (active) setMessages(conversation.messages);
      })
      .catch((caught: unknown) => {
        if (active) setError(message(caught, 'Could not load this conversation.'));
      });
    return () => {
      active = false;
    };
  }, [conversationId, reloadToken]);

  const send = async (text?: string, promptId?: string): Promise<void> => {
    const content = (text ?? composer).trim();
    if (!content || sending) return;

    setSending(true);
    setError(null);
    setComposer('');
    setStreamingText('');

    try {
      let targetId = conversationId;
      if (!targetId) {
        const created = await api.createConversation({
          excerpt: excerpt || content,
          documentId,
          promptId: promptId ?? null,
        });
        targetId = created.id;
        // The optimistic turn and the stream cover this conversation; do not
        // reload it over the top from the effect when the parent sets the id.
        loadedConversation.current = created.id;
        loadedToken.current = reloadToken;
        onStarted(created.id);
      }

      const optimistic: MessageDto = {
        id: `local-${Date.now()}`,
        conversationId: targetId,
        role: 'user',
        content,
        isSummary: false,
        superseded: false,
        createdAt: new Date().toISOString(),
      };
      setMessages((previous) => [...previous, optimistic]);

      const reply = await api.streamMessage(targetId, content, (delta) => {
        setStreamingText((value) => value + delta);
      });
      setStreamingText('');
      setMessages((previous) => [...previous, reply]);
    } catch (caught) {
      setStreamingText('');
      setError(message(caught, 'The model could not be reached.'));
    } finally {
      setSending(false);
    }
  };

  const usePrompt = (prompt: SavedPromptDto): void => {
    void send(prompt.body, prompt.id);
  };

  return (
    <section className="chat">
      <header className="chat__head">
        <button className="icon-btn" aria-label="Close" onClick={onClose}>
          <span className="ms">arrow_back</span>
        </button>
        <span className="chat__title">{mode === 'draft' ? 'New chat' : 'Chat'}</span>
        <span className="chat__meta-right">
          {provider}
          {provider && destination ? ` · ${destination}` : ''}
          {sending ? ' · Streaming…' : ''}
        </span>
      </header>

      <div className="chat__body">
        {imageSrc && (
          <article className="excerpt">
            <span className="excerpt__label">Screenshot</span>
            <img className="excerpt__image" src={imageSrc} alt="Captured passage" />
          </article>
        )}
        {excerpt && (
          <article className="excerpt">
            <span className="excerpt__label">Original excerpt</span>
            <span className="excerpt__text">{excerpt}</span>
          </article>
        )}

        {messages.map((item) => (
          <div
            key={item.id}
            className={`bubble${item.role === 'user' ? ' bubble--user' : ' bubble--assistant'}`}
          >
            <MessageText text={item.content} mathEnabled={mathEnabled} />
          </div>
        ))}
        {streamingText && (
          <div className="bubble bubble--assistant">
            <MessageText text={streamingText} mathEnabled={mathEnabled} />
          </div>
        )}

        {messages.length === 0 && !streamingText && prompts.length > 0 && (
          <div className="chips">
            {prompts.map((prompt) => (
              <button
                key={prompt.id}
                className="chip"
                disabled={sending}
                onClick={() => usePrompt(prompt)}
              >
                {prompt.title}
              </button>
            ))}
          </div>
        )}

        {error !== null && (
          <p className="banner-error" role="alert">
            {error}
          </p>
        )}
      </div>

      <footer className="composer">
        <input
          className="composer__input"
          placeholder="Ask about this excerpt"
          value={composer}
          disabled={sending}
          onChange={(event) => setComposer(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey) {
              event.preventDefault();
              void send();
            }
          }}
        />
        <button
          className="icon-btn composer__send"
          aria-label="Send"
          disabled={sending}
          onClick={() => void send()}
        >
          <span className="ms">send</span>
        </button>
      </footer>
    </section>
  );
}
