import * as Dialog from '@radix-ui/react-dialog';
import { useEffect, useRef, useState, type PointerEvent } from 'react';
import { Link, useParams, useSearchParams } from 'react-router';
import type { PDFDocumentLoadingTask, PDFDocumentProxy } from 'pdfjs-dist';
import type { Book as EpubBook, Rendition as EpubRendition } from 'epubjs';
import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import ChatPanel from '../components/chat-panel/chat-panel';
import { ApiError, api, type DocumentDto } from '../core/api';
import { useWindowClass } from '../core/layout';
import './reader.scss';

const PDF_SCALE = 1.4;

const SAMPLE_PARAGRAPHS = [
  'Begin the morning by saying to thyself, I shall meet with the busybody, the ungrateful, arrogant, deceitful, envious, unsocial. All these things happen to them by reason of their ignorance of what is good and evil.',
  'To act against one another then is contrary to nature; and it is acting against one another to be vexed and to turn away.',
  'Whatever this is that I am, it is a little flesh and breath, and the ruling part. Throw away thy books; no longer distract thyself: it is not allowed; but as if thou wast now dying, despise the flesh.',
];

interface PdfPageNode {
  index: number;
  container: HTMLDivElement;
  canvas: HTMLCanvasElement;
  text: HTMLDivElement;
  rendered: boolean;
}

interface CropRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * pdf.js v6 sizes the text layer's spans with `--total-scale-factor` (and older
 * builds with `--scale-factor`); without it the spans collapse and cannot be
 * selected. Set it on the page and its text layer.
 */
function applyScaleFactor(element: HTMLElement, scale: number): void {
  element.style.setProperty('--scale-factor', String(scale));
  element.style.setProperty('--total-scale-factor', String(scale));
  element.style.setProperty('--scale-round-x', '1px');
  element.style.setProperty('--scale-round-y', '1px');
}

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}

export default function ReaderScreen() {
  const params = useParams<{ id?: string }>();
  const id = params.id;
  const [searchParams] = useSearchParams();
  const windowClass = useWindowClass();
  const isCompact = windowClass === 'compact';
  const isExpanded = windowClass === 'expanded';

  const requestedChat = searchParams.get('chat');
  const [doc, setDoc] = useState<DocumentDto | null>(null);
  const [status, setStatus] = useState('');
  const [error, setError] = useState<string | null>(null);

  const [chapters, setChapters] = useState<string[]>([]);
  const [chapter, setChapter] = useState('Book II');

  const [pdfPages, setPdfPages] = useState(0);
  const [pdfPage, setPdfPage] = useState(1);
  const [saving, setSaving] = useState(false);
  const [savedNotice, setSavedNotice] = useState<string | null>(null);

  const [chatOpen, setChatOpen] = useState(
    requestedChat === 'draft' || requestedChat === 'conversation',
  );
  const [chatMode, setChatMode] = useState<'draft' | 'conversation'>(
    requestedChat === 'conversation' ? 'conversation' : 'draft',
  );
  const [conversationId, setConversationId] = useState<string | null>(null);
  const [contextImageId, setContextImageId] = useState<string | null>(null);
  const [excerpt, setExcerpt] = useState('');
  /** Bumped when an excerpt is appended out of band, to reload the chat panel. */
  const [chatReload, setChatReload] = useState(0);

  const [cropping, setCropping] = useState(false);
  const [cropRect, setCropRect] = useState<CropRect | null>(null);
  const [cropNotice, setCropNotice] = useState<string | null>(null);

  const [selectionText, setSelectionText] = useState<string | null>(null);
  const [selectionLocator, setSelectionLocator] = useState('');
  const [contentsOpen, setContentsOpen] = useState(false);

  const [fileData, setFileData] = useState<ArrayBuffer | null>(null);

  const isPdf = doc?.format === 'pdf';
  const hasDocument = doc !== null;

  const pdfHostRef = useRef<HTMLDivElement>(null);
  const pdfPagesHostRef = useRef<HTMLDivElement>(null);
  const epubHostRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const cropAnchorRef = useRef<{ x: number; y: number } | null>(null);

  const pdfDocumentRef = useRef<PDFDocumentProxy | null>(null);
  const pdfLoadingTaskRef = useRef<PDFDocumentLoadingTask | null>(null);
  const pdfObserverRef = useRef<IntersectionObserver | null>(null);
  const pdfPagesRef = useRef<PdfPageNode[]>([]);
  const pdfPageRef = useRef(1);
  const epubBookRef = useRef<EpubBook | null>(null);
  const epubRenditionRef = useRef<EpubRendition | null>(null);
  const epubTocRef = useRef<Map<string, string>>(new Map());

  // ---- load the document (or show the sample text) ----
  useEffect(() => {
    let cancelled = false;

    setError(null);
    setSavedNotice(null);
    setCropNotice(null);
    setCropping(false);
    setCropRect(null);
    setSelectionText(null);
    setContentsOpen(false);
    setConversationId(null);
    setContextImageId(null);
    setExcerpt('');
    setChatReload(0);
    setChapters([]);
    setChapter('Book II');
    setPdfPages(0);
    setPdfPage(1);
    pdfPageRef.current = 1;
    setDoc(null);
    setFileData(null);

    if (!id) {
      setChapters(['Book I', 'Book II', 'Book III', 'Book IV']);
      setStatus('');
      return () => {
        cancelled = true;
      };
    }

    setStatus('Opening…');
    void (async () => {
      try {
        const document = await api.getDocument(id);
        if (cancelled) return;
        setDoc(document);
        if (document.locator && document.format === 'pdf') {
          const page = Number(document.locator) || 1;
          setPdfPage(page);
          pdfPageRef.current = page;
        }

        const response = await fetch(api.documentFileUrl(id), { credentials: 'include' });
        if (!response.ok) throw new Error(`file ${response.status}`);
        const file = await response.arrayBuffer();
        if (cancelled) return;
        setFileData(file);
      } catch (caught) {
        if (cancelled) return;
        setDoc(null);
        setError(message(caught, 'Could not open that document.'));
        setStatus('');
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [id]);

  // ---- render PDF pages with an observer, or the EPUB rendition ----
  useEffect(() => {
    if (!doc || !fileData) return;
    let cancelled = false;
    const isCancelled = () => cancelled;
    setStatus('');

    if (doc.format === 'pdf') {
      void renderPdf(fileData.slice(0), isCancelled);
    } else {
      void renderEpub(fileData.slice(0), isCancelled);
    }

    return () => {
      cancelled = true;
      cleanupViewer();
    };
    // renderPdf/renderEpub are recreated each render; the document and its
    // bytes are the real inputs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [doc, fileData]);

  function cleanupViewer(): void {
    pdfObserverRef.current?.disconnect();
    pdfObserverRef.current = null;
    pdfPagesRef.current = [];
    pdfPagesHostRef.current?.replaceChildren();
    void pdfLoadingTaskRef.current?.destroy();
    pdfLoadingTaskRef.current = null;
    pdfDocumentRef.current = null;
    epubRenditionRef.current?.destroy();
    epubRenditionRef.current = null;
    epubBookRef.current?.destroy();
    epubBookRef.current = null;
  }

  async function renderPdf(data: ArrayBuffer, isCancelled: () => boolean): Promise<void> {
    try {
      const pdfjs = await import('pdfjs-dist');
      pdfjs.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;
      const loadingTask = pdfjs.getDocument({ data });
      pdfLoadingTaskRef.current = loadingTask;
      const pdfDocument = await loadingTask.promise;
      if (isCancelled()) {
        void loadingTask.destroy();
        return;
      }

      pdfDocumentRef.current = pdfDocument;
      setPdfPages(pdfDocument.numPages);
      setChapters(Array.from({ length: pdfDocument.numPages }, (_, index) => `Page ${index + 1}`));
      await buildPdfPages(pdfDocument, isCancelled);
      if (!isCancelled()) scrollToPage(pdfPageRef.current);
    } catch (caught) {
      if (isCancelled()) return;
      console.error('pdf', caught);
      setError('That PDF could not be rendered.');
    }
  }

  /** Lays out every page as a placeholder and renders each as it scrolls in. */
  async function buildPdfPages(
    pdfDocument: PDFDocumentProxy,
    isCancelled: () => boolean,
  ): Promise<void> {
    const host = pdfPagesHostRef.current;
    const scroll = scrollRef.current;
    if (!host) return;

    pdfObserverRef.current?.disconnect();
    pdfPagesRef.current = [];
    host.querySelectorAll('.pdf-page').forEach((node) => node.remove());

    pdfObserverRef.current = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          const index = Number((entry.target as HTMLElement).dataset['page']);
          void renderPdfPage(index);
        }
      },
      { root: scroll ?? null, rootMargin: '800px 0px' },
    );

    for (let index = 1; index <= pdfDocument.numPages; index += 1) {
      const page = await pdfDocument.getPage(index);
      if (isCancelled() || pdfDocumentRef.current !== pdfDocument) return;
      const viewport = page.getViewport({ scale: PDF_SCALE });

      const container = window.document.createElement('div');
      container.className = 'pdf-page';
      container.dataset['page'] = String(index);
      container.style.width = `${viewport.width}px`;
      container.style.height = `${viewport.height}px`;
      applyScaleFactor(container, PDF_SCALE);

      const canvas = window.document.createElement('canvas');
      canvas.className = 'pdf-canvas';
      const text = window.document.createElement('div');
      text.className = 'textLayer';
      container.append(canvas, text);
      host.appendChild(container);

      pdfPagesRef.current.push({ index, container, canvas, text, rendered: false });
      pdfObserverRef.current.observe(container);
    }
  }

  async function renderPdfPage(pageNumber: number): Promise<void> {
    const node = pdfPagesRef.current[pageNumber - 1];
    const pdfDocument = pdfDocumentRef.current;
    if (!node || node.rendered || !pdfDocument) return;
    node.rendered = true;

    try {
      const page = await pdfDocument.getPage(pageNumber);
      const viewport = page.getViewport({ scale: PDF_SCALE });
      const ratio = window.devicePixelRatio || 1;
      const context = node.canvas.getContext('2d');
      if (!context) return;

      node.canvas.width = viewport.width * ratio;
      node.canvas.height = viewport.height * ratio;
      node.canvas.style.width = `${viewport.width}px`;
      node.canvas.style.height = `${viewport.height}px`;

      await page.render({
        canvas: node.canvas,
        viewport,
        transform: ratio === 1 ? undefined : [ratio, 0, 0, ratio, 0, 0],
      }).promise;

      await renderPdfTextLayer(page, viewport, node.text);
    } catch (caught) {
      node.rendered = false;
      console.error('pdf page', pageNumber, caught);
    }
  }

  async function renderPdfTextLayer(
    page: Awaited<ReturnType<PDFDocumentProxy['getPage']>>,
    viewport: ReturnType<Awaited<ReturnType<PDFDocumentProxy['getPage']>>['getViewport']>,
    host: HTMLElement,
  ): Promise<void> {
    host.replaceChildren();
    host.style.width = `${viewport.width}px`;
    host.style.height = `${viewport.height}px`;
    applyScaleFactor(host, viewport.scale);

    try {
      const pdfjs = await import('pdfjs-dist');
      const textLayer = new pdfjs.TextLayer({
        textContentSource: page.streamTextContent(),
        container: host,
        viewport,
      });
      await textLayer.render();
    } catch {
      /* selection is a nicety; rendering is not */
    }
  }

  /** Scrolls a page into view and records it as the reader's position. */
  function scrollToPage(pageNumber: number): void {
    const node = pdfPagesRef.current[pageNumber - 1];
    const scroll = scrollRef.current;
    if (!node || !scroll) return;
    scroll.scrollTop = Math.max(0, node.container.offsetTop - 8);
    setCurrentPdfPage(pageNumber);
  }

  function setCurrentPdfPage(pageNumber: number): void {
    if (pageNumber === pdfPageRef.current) return;
    pdfPageRef.current = pageNumber;
    setPdfPage(pageNumber);
    setChapter(`Page ${pageNumber}`);
    if (doc) {
      void api.savePosition(doc.id, String(pageNumber)).catch(() => {});
    }
  }

  /** While scrolling, the page nearest the top of the viewport is current. */
  function onPdfScroll(): void {
    if (!isPdf || pdfPagesRef.current.length === 0) return;
    const scroll = scrollRef.current;
    if (!scroll) return;
    const top = scroll.scrollTop + 60;
    let current = 1;
    for (const node of pdfPagesRef.current) {
      if (node.container.offsetTop <= top) current = node.index;
      else break;
    }
    setCurrentPdfPage(current);
  }

  async function renderEpub(data: ArrayBuffer, isCancelled: () => boolean): Promise<void> {
    const host = epubHostRef.current;
    if (!host) return;

    try {
      const ePub = (await import('epubjs')).default;
      const book = ePub(data);
      const rendition = book.renderTo(host, { width: '100%', height: '100%', spread: 'none' });
      await rendition.display(doc?.locator || undefined);
      if (isCancelled()) {
        rendition.destroy();
        book.destroy();
        return;
      }

      epubBookRef.current = book;
      epubRenditionRef.current = rendition;

      void book.loaded.navigation.then((navigation) => {
        if (isCancelled()) return;
        const entries = (navigation?.toc ?? [])
          .map((item) => ({ label: item.label?.trim() ?? '', href: item.href ?? '' }))
          .filter((entry) => entry.label.length > 0);
        epubTocRef.current = new Map(entries.map((entry) => [entry.label, entry.href]));
        setChapters(entries.length > 0 ? entries.map((entry) => entry.label) : ['Start']);
      });

      rendition.on('relocated', (location: { start?: { href?: string; cfi?: string } }) => {
        const href = location?.start?.href;
        const label = href ? book.navigation?.get(href)?.label : undefined;
        setChapter(String(label ?? href ?? ''));
        if (doc && location?.start?.cfi) {
          void api.savePosition(doc.id, location.start.cfi).catch(() => {});
        }
      });

      rendition.on('selected', (cfiRange: string, contents: { window: Window }) => {
        const text = contents.window.getSelection()?.toString()?.trim();
        if (text) capture(text, cfiRange);
      });
    } catch (caught) {
      if (isCancelled()) return;
      console.error('epub', caught);
      setError('That EPUB could not be rendered.');
    }
  }

  const pdfNext = (): void => {
    if (pdfPageRef.current < pdfPages) scrollToPage(pdfPageRef.current + 1);
  };

  const pdfPrev = (): void => {
    if (pdfPageRef.current > 1) scrollToPage(pdfPageRef.current - 1);
  };

  const step = (delta: number): void => {
    if (isPdf) {
      if (delta > 0) pdfNext();
      else pdfPrev();
    } else if (delta > 0) {
      void epubRenditionRef.current?.next?.();
    } else {
      void epubRenditionRef.current?.prev?.();
    }
  };

  const capture = (text: string, locator: string): void => {
    setSelectionText(text);
    setSelectionLocator(locator);
  };

  const onSelectionEnd = (): void => {
    const selected = window.getSelection()?.toString()?.trim();
    if (selected && selected.length > 0) {
      const locator = isPdf ? String(pdfPageRef.current) : chapter;
      capture(selected, locator);
    }
  };

  // ---- screenshot crop ----
  const startCrop = (): void => {
    setCropNotice(null);
    if (!isPdf) {
      setCropNotice('Screenshots are available for PDFs for now.');
      return;
    }
    setCropRect(null);
    setCropping(true);
  };

  const cancelCrop = (): void => {
    setCropping(false);
    setCropRect(null);
    cropAnchorRef.current = null;
  };

  const onCropDown = (event: PointerEvent<HTMLDivElement>): void => {
    const host = event.currentTarget;
    host.setPointerCapture(event.pointerId);
    const bounds = host.getBoundingClientRect();
    const anchor = { x: event.clientX - bounds.left, y: event.clientY - bounds.top };
    cropAnchorRef.current = anchor;
    setCropRect({ ...anchor, w: 0, h: 0 });
  };

  const onCropMove = (event: PointerEvent<HTMLDivElement>): void => {
    const anchor = cropAnchorRef.current;
    if (!anchor) return;
    const bounds = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - bounds.left;
    const y = event.clientY - bounds.top;
    setCropRect({
      x: Math.min(anchor.x, x),
      y: Math.min(anchor.y, y),
      w: Math.abs(x - anchor.x),
      h: Math.abs(y - anchor.y),
    });
  };

  const onCropUp = (): void => {
    cropAnchorRef.current = null;
  };

  const confirmCrop = async (): Promise<void> => {
    const rect = cropRect;
    const host = pdfHostRef.current;
    setCropping(false);

    if (!rect || !host || rect.w < 8 || rect.h < 8) {
      setCropRect(null);
      return;
    }

    setSaving(true);
    setCropNotice(null);
    try {
      const ratio = window.devicePixelRatio || 1;
      const hostBounds = host.getBoundingClientRect();
      const offscreen = window.document.createElement('canvas');
      offscreen.width = Math.max(1, Math.round(rect.w * ratio));
      offscreen.height = Math.max(1, Math.round(rect.h * ratio));
      const context = offscreen.getContext('2d');
      if (!context) throw new Error('no 2d context');

      // Composite the pages under the rectangle into one crop.
      for (const node of pdfPagesRef.current) {
        const bounds = node.canvas.getBoundingClientRect();
        if (bounds.width === 0) continue;

        const pageX = bounds.left - hostBounds.left;
        const pageY = bounds.top - hostBounds.top;
        const left = Math.max(pageX, rect.x);
        const top = Math.max(pageY, rect.y);
        const right = Math.min(pageX + bounds.width, rect.x + rect.w);
        const bottom = Math.min(pageY + bounds.height, rect.y + rect.h);
        if (right <= left || bottom <= top) continue;

        const scale = node.canvas.width / bounds.width;
        context.drawImage(
          node.canvas,
          (left - pageX) * scale,
          (top - pageY) * scale,
          (right - left) * scale,
          (bottom - top) * scale,
          (left - rect.x) * ratio,
          (top - rect.y) * ratio,
          (right - left) * ratio,
          (bottom - top) * ratio,
        );
      }

      const blob = await new Promise<Blob | null>((resolve) =>
        offscreen.toBlob(resolve, 'image/png'),
      );
      if (!blob) throw new Error('no image');

      const image = await api.uploadImage(blob);

      // A conversation already open for this document takes the screenshot
      // instead of starting another (ADR 0003).
      const open = chatMode === 'conversation' ? conversationId : null;
      if (open) {
        await api.sendMessage(open, '', image.id);
        setContextImageId(image.id);
        setChatOpen(true);
        setChatReload((count) => count + 1);
        return;
      }

      const conversation = await api.createConversation({
        excerpt: '',
        documentId: doc?.id ?? null,
        imageId: image.id,
      });
      setConversationId(conversation.id);
      setContextImageId(image.id);
      setExcerpt('');
      setChatMode('draft');
      setChatOpen(true);
    } catch {
      setCropNotice('Could not capture that region.');
    } finally {
      setSaving(false);
      setCropRect(null);
    }
  };

  const askAi = async (): Promise<void> => {
    const text = selectionText ?? '';
    if (!text) return;

    // While a conversation is open for this document, the excerpt joins it rather
    // than starting another (ADR 0003). With nothing open, it makes a draft.
    const open = chatMode === 'conversation' ? conversationId : null;

    setSaving(true);
    try {
      if (open) {
        await api.sendMessage(open, text);
        setExcerpt(text);
        setChatOpen(true);
        setChatReload((count) => count + 1);
        return;
      }

      const conversation = await api.createConversation({
        excerpt: text,
        documentId: doc?.id ?? null,
        locator: selectionLocator || null,
      });
      setConversationId(conversation.id);
      setContextImageId(null);
      setExcerpt(text);
      setChatMode('draft');
      setChatOpen(true);
    } catch {
      setSavedNotice('Could not start a chat.');
    } finally {
      setSaving(false);
    }
  };

  const openChat = (mode: 'draft' | 'conversation'): void => {
    setExcerpt(selectionText ?? '');
    setChatMode(mode);
    setChatOpen(true);
  };

  const dismissSelection = (): void => {
    setSelectionText(null);
    window.getSelection()?.removeAllRanges();
  };

  const jumpToChapter = (label: string): void => {
    setContentsOpen(false);
    if (isPdf) {
      const page = Number(label.replace(/^Page\s+/, ''));
      if (Number.isFinite(page) && page > 0) scrollToPage(page);
      return;
    }
    const href = epubTocRef.current.get(label);
    if (href) {
      void epubRenditionRef.current?.display?.(href);
      return;
    }
    setChapter(label);
  };

  const chatPanel = (
    <ChatPanel
      mode={chatMode}
      conversationId={conversationId}
      documentId={doc?.id ?? null}
      excerpt={excerpt}
      imageId={contextImageId}
      reloadToken={chatReload}
      onClose={() => setChatOpen(false)}
      onStarted={(next) => setConversationId(next)}
    />
  );

  return (
    <section
      className={`reader${chatOpen && isExpanded ? ' reader--chat' : ''}`}
      data-window={windowClass}
    >
      <div className="reader__main">
        <header className="reader__bar">
          <Link className="icon-btn" to="/library" aria-label="Back">
            <span className="ms">arrow_back</span>
          </Link>
          <div className="reader__titles">
            <span className="reader__title">
              {doc?.title ?? 'marcus-aurelius_meditations_george-long'}
            </span>
            <span className="reader__sub">{chapter}</span>
          </div>
          <div className="reader__actions">
            <button className="icon-btn" aria-label="Screenshot a passage" onClick={startCrop}>
              <span className="ms">photo_camera</span>
            </button>
            <button
              className="icon-btn"
              aria-label="Ask AI"
              disabled={!selectionText}
              onClick={() => void askAi()}
            >
              <span className="ms">chat_bubble</span>
            </button>
            {isCompact && (
              <button
                className="icon-btn"
                aria-label="Contents"
                onClick={() => setContentsOpen(true)}
              >
                <span className="ms">list</span>
              </button>
            )}
          </div>
        </header>

        {error !== null && (
          <p className="banner-error" role="alert">
            {error}
          </p>
        )}
        {savedNotice !== null && <p className="screen__sub">{savedNotice}</p>}
        {cropNotice !== null && <p className="banner-error">{cropNotice}</p>}

        {cropping && (
          <div className="crop-bar">
            <span>Drag a rectangle, then capture.</span>
            <button
              className="btn btn--filled"
              disabled={saving}
              onClick={() => void confirmCrop()}
            >
              Capture
            </button>
            <button className="btn" onClick={cancelCrop}>
              Cancel
            </button>
          </div>
        )}

        {selectionText && (
          <div className="selection-action">
            <button className="btn btn--filled" disabled={saving} onClick={() => void askAi()}>
              Ask AI
            </button>
            <button className="btn" style={{ marginLeft: 8 }} onClick={dismissSelection}>
              Dismiss
            </button>
          </div>
        )}

        <div
          className="reader__scroll"
          ref={scrollRef}
          onMouseUp={onSelectionEnd}
          onScroll={onPdfScroll}
        >
          {status !== '' && <p className="reader__status">{status}</p>}

          {hasDocument ? (
            isPdf ? (
              <div className="pdf-host" ref={pdfHostRef}>
                <div className="pdf-pages" ref={pdfPagesHostRef} />
                {cropping && (
                  <div
                    className="crop-overlay"
                    onPointerDown={onCropDown}
                    onPointerMove={onCropMove}
                    onPointerUp={onCropUp}
                    onPointerCancel={onCropUp}
                  >
                    {cropRect && (
                      <div
                        className="crop-rect"
                        style={{
                          left: cropRect.x,
                          top: cropRect.y,
                          width: cropRect.w,
                          height: cropRect.h,
                        }}
                      />
                    )}
                  </div>
                )}
              </div>
            ) : (
              <div ref={epubHostRef} className="epub-host" />
            )
          ) : (
            <article className="reading">
              <h2 className="reading__heading">{chapter}</h2>
              {SAMPLE_PARAGRAPHS.map((paragraph) => (
                <p key={paragraph} className="reading__p">
                  {paragraph}
                </p>
              ))}
            </article>
          )}
        </div>

        <footer className="reader__footer">
          <button className="btn btn--tonal" onClick={() => step(-1)}>
            Previous
          </button>
          <button className="btn btn--tonal reader__contents" onClick={() => openChat('draft')}>
            {chapter}
            <span className="ms">expand_more</span>
          </button>
          <button className="btn btn--tonal" onClick={() => step(1)}>
            Next
          </button>
        </footer>
      </div>

      {chatOpen &&
        (isExpanded ? (
          <div className="reader__chat">{chatPanel}</div>
        ) : (
          <Dialog.Root
            open
            onOpenChange={(open) => {
              if (!open) setChatOpen(false);
            }}
          >
            <Dialog.Portal>
              <Dialog.Overlay className="dialog-overlay" />
              <Dialog.Content
                className="dialog-content reader-chat-dialog"
                data-window={windowClass}
                aria-describedby={undefined}
              >
                <Dialog.Title className="sr-only">
                  {chatMode === 'draft' ? 'New chat' : 'Chat'}
                </Dialog.Title>
                {chatPanel}
              </Dialog.Content>
            </Dialog.Portal>
          </Dialog.Root>
        ))}

      <Dialog.Root
        open={contentsOpen}
        onOpenChange={(open) => {
          if (!open) setContentsOpen(false);
        }}
      >
        <Dialog.Portal>
          <Dialog.Overlay className="dialog-overlay" />
          <Dialog.Content className="dialog-content contents-dialog" aria-describedby={undefined}>
            <Dialog.Title className="dialog-title">Contents</Dialog.Title>
            <div className="toc-list">
              {chapters.length === 0 && <p className="screen__sub">No contents yet.</p>}
              {chapters.map((label) => (
                <button key={label} className="toc-item" onClick={() => jumpToChapter(label)}>
                  {label}
                </button>
              ))}
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </section>
  );
}
