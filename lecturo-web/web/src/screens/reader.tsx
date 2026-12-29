import * as Dialog from '@radix-ui/react-dialog';
import { useEffect, useRef, useState, type PointerEvent } from 'react';
import { Link, useParams, useSearchParams } from 'react-router';
import type { PDFDocumentLoadingTask, PDFDocumentProxy } from 'pdfjs-dist';
import type { Book as EpubBook, Rendition as EpubRendition } from 'epubjs';
import pdfWorkerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import ChatPanel, { type QueuedTurn } from '../components/chat-panel/chat-panel';
import { ApiError, api, type DocumentDto } from '../core/api';
import { useWindowClass } from '../core/layout';
import { readStorage, writeStorage } from '../core/storage';
import './reader.scss';

const PDF_MAX_SCALE = 1.4;
const TOC_PAGE_SIZE = 120;
const PILL_WIDTH = 220;
const PILL_HEIGHT = 58;

export const WARM_PAGES_KEY = 'lecturo.reader.warmPages';

/** Warm parchment pages are the default; only an explicit "off" opts out. */
export function readWarmPagesPreference(): boolean {
  return readStorage(WARM_PAGES_KEY) !== 'false';
}

export function writeWarmPagesPreference(enabled: boolean): void {
  writeStorage(WARM_PAGES_KEY, String(enabled));
}

/**
 * Fits a PDF page to the usable width of its host, never growing past the
 * reading cap. A missing measurement (tests, pre-layout) keeps the cap.
 */
export function pdfFitScale(
  contentWidth: number,
  pageWidth: number,
  maxScale = PDF_MAX_SCALE,
): number {
  if (!(contentWidth > 0) || !(pageWidth > 0)) return maxScale;
  const fit = contentWidth / pageWidth;
  return Math.min(maxScale, fit);
}

export interface TocEntry {
  label: string;
  href: string;
  depth: number;
}

export interface EpubTocItem {
  label?: string;
  href?: string;
  subitems?: readonly EpubTocItem[];
}

/** Flattens an EPUB navigation tree while keeping each entry's depth. */
export function flattenTocEntries(
  items: readonly EpubTocItem[],
  depth = 0,
  collected: TocEntry[] = [],
): TocEntry[] {
  for (const item of items) {
    const label = item.label?.trim() ?? '';
    const href = item.href ?? '';
    if (label.length > 0) collected.push({ label, href, depth });
    if (item.subitems && item.subitems.length > 0) {
      flattenTocEntries(item.subitems, depth + 1, collected);
    }
  }
  return collected;
}

/** The document's most recently touched conversation, if it has one. */
export function latestConversationId(
  list: readonly { id: string; updatedAt?: string; createdAt?: string }[],
): string | null {
  if (list.length === 0) return null;
  const stamp = (value: string | undefined): number => {
    const parsed = value ? Date.parse(value) : 0;
    return Number.isFinite(parsed) ? parsed : 0;
  };
  return [...list].sort(
    (a, b) =>
      stamp(b.updatedAt) - stamp(a.updatedAt) ||
      stamp(b.createdAt) - stamp(a.createdAt) ||
      a.id.localeCompare(b.id),
  )[0]!.id;
}

const SAMPLE_PARAGRAPHS = [
  'Begin the morning by saying to thyself, I shall meet with the busybody, the ungrateful, arrogant, deceitful, envious, unsocial. All these things happen to them by reason of their ignorance of what is good and evil.',
  'To act against one another then is contrary to nature; and it is acting against one another to be vexed and to turn away.',
  'Whatever this is that I am, it is a little flesh and breath, and the ruling part. Throw away thy books; no longer distract thyself: it is not allowed; but as if thou wast now dying, despise the flesh.',
];

const SAMPLE_TOC: TocEntry[] = [
  { label: 'Book I', href: '', depth: 0 },
  { label: 'Book II', href: '', depth: 0 },
  { label: 'Book III', href: '', depth: 0 },
  { label: 'Book IV', href: '', depth: 0 },
];

interface PdfPageNode {
  index: number;
  container: HTMLDivElement;
  canvas: HTMLCanvasElement;
  text: HTMLDivElement;
  rendered: boolean;
  baseWidth: number;
  baseHeight: number;
}

interface CropRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface CropNotice {
  kind: 'alert' | 'status';
  text: string;
}

export interface SelectionRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

/**
 * The parchment theme applied to EPUB content so the ebook matches the reading
 * page instead of showing inside an unthemed iframe.
 */
export const EPUB_PARCHMENT_THEME = {
  body: {
    'background-color': '#f4e8cf',
    color: '#2a1b12',
    'font-family': '"Source Serif 4", Georgia, "Times New Roman", serif',
    'line-height': '1.6',
    padding: '28px 32px',
  },
  'p, li': {
    color: '#2a1b12',
    'line-height': '1.6',
  },
  a: { color: '#7a2e2a' },
  '::selection': { background: '#e2c891', color: '#1c130c' },
  'code, pre': { 'background-color': '#efe0bf', color: '#2a1b12' },
  img: { 'max-width': '100%', height: 'auto' },
} as const;

/** Builds a compact page excerpt for the "Ask about this page" fallback. */
export function excerptFromText(text: string, limit = 1200): string {
  const cleaned = text
    .replace(/\r\n?/g, '\n')
    .split('\n')
    .map((line) => line.replace(/[ \t]+/g, ' ').trim())
    .join('\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  if (cleaned.length <= limit) return cleaned;
  return `${cleaned.slice(0, limit).trimEnd()}…`;
}

/**
 * Places the selection pill next to the selected text, clamped inside the
 * viewport. It flips below the selection when there is no room above it.
 */
export function selectionPillPosition(
  rect: SelectionRect | null,
  viewport: { width: number; height: number },
): { left: number; top: number } {
  const half = PILL_WIDTH / 2;
  const minLeft = Math.min(half + 8, viewport.width / 2);
  const maxLeft = Math.max(viewport.width - half - 8, viewport.width / 2);
  const centre = rect ? rect.left + rect.width / 2 : viewport.width / 2;
  const left = Math.min(Math.max(centre, minLeft), maxLeft);

  let top = 72;
  if (rect) {
    top = rect.top - PILL_HEIGHT - 12;
    if (top < 8) top = rect.bottom + 12;
  }
  top = Math.min(Math.max(top, 8), Math.max(8, viewport.height - PILL_HEIGHT - 8));
  return { left, top };
}

/** A DOMRect-like snapshot of a range, or null where ranges cannot be measured. */
function selectionRectForRange(range: Range): SelectionRect | null {
  if (typeof range.getBoundingClientRect !== 'function') return null;
  const bounds = range.getBoundingClientRect();
  return {
    left: bounds.left,
    top: bounds.top,
    right: bounds.right,
    bottom: bounds.bottom,
    width: bounds.width,
    height: bounds.height,
  };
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

function viewportSnapshot(): { width: number; height: number } {
  return typeof window === 'undefined'
    ? { width: 1024, height: 768 }
    : { width: window.innerWidth, height: window.innerHeight };
}

export default function ReaderScreen() {
  const params = useParams<{ id?: string }>();
  const id = params.id;
  const [searchParams, setSearchParams] = useSearchParams();
  const windowClass = useWindowClass();
  const isCompact = windowClass === 'compact';
  const isExpanded = windowClass === 'expanded';

  const requestedChat = searchParams.get('chat');
  const [phase, setPhase] = useState<'loading' | 'ready' | 'error' | 'sample'>(() =>
    id ? 'loading' : 'sample',
  );
  const [doc, setDoc] = useState<DocumentDto | null>(null);
  const [fileData, setFileData] = useState<ArrayBuffer | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [renderError, setRenderError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  const [tocEntries, setTocEntries] = useState<TocEntry[]>(() => (id ? [] : SAMPLE_TOC));
  const [chapter, setChapter] = useState(() => (id ? '' : 'Book II'));

  const [pdfPages, setPdfPages] = useState(0);
  const [pdfPage, setPdfPage] = useState(1);
  const [saving, setSaving] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [cropNotice, setCropNotice] = useState<CropNotice | null>(null);

  const [chatOpen, setChatOpen] = useState(
    requestedChat === 'draft' || requestedChat === 'conversation',
  );
  const [chatMode, setChatMode] = useState<'draft' | 'conversation'>(
    requestedChat === 'conversation' || searchParams.get('conversation') ? 'conversation' : 'draft',
  );
  const [conversationId, setConversationId] = useState<string | null>(
    searchParams.get('conversation'),
  );
  const [conversationRestoreDone, setConversationRestoreDone] = useState(id === undefined);
  const [queuedTurn, setQueuedTurn] = useState<QueuedTurn | null>(null);
  const [contextImageId, setContextImageId] = useState<string | null>(null);
  const [excerpt, setExcerpt] = useState('');

  const [cropping, setCropping] = useState(false);
  const [cropRect, setCropRect] = useState<CropRect | null>(null);

  const [selectionText, setSelectionText] = useState<string | null>(null);
  const [selectionLocator, setSelectionLocator] = useState('');
  const [selectionRect, setSelectionRect] = useState<SelectionRect | null>(null);
  const [contentsOpen, setContentsOpen] = useState(false);
  const [tocQuery, setTocQuery] = useState('');
  const [tocExpanded, setTocExpanded] = useState(false);
  const [overflowOpen, setOverflowOpen] = useState(false);
  const [warmPages, setWarmPages] = useState(() => readWarmPagesPreference());
  const [viewport, setViewport] = useState(viewportSnapshot);

  const isPdf = doc?.format === 'pdf';

  const pdfHostRef = useRef<HTMLDivElement>(null);
  const pdfPagesHostRef = useRef<HTMLDivElement>(null);
  const epubHostRef = useRef<HTMLDivElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const cropAnchorRef = useRef<{ x: number; y: number } | null>(null);
  const cropPageButtonRef = useRef<HTMLButtonElement>(null);
  const overflowRef = useRef<HTMLDivElement>(null);
  const overflowMenuRef = useRef<HTMLDivElement>(null);
  const tocListRef = useRef<HTMLDivElement>(null);
  const selectionRangeRef = useRef<{ range: Range; frame: Element | null } | null>(null);
  const conversationTouchedRef = useRef(false);
  const queuedIdRef = useRef(0);

  const pdfDocumentRef = useRef<PDFDocumentProxy | null>(null);
  const pdfLoadingTaskRef = useRef<PDFDocumentLoadingTask | null>(null);
  const pdfObserverRef = useRef<IntersectionObserver | null>(null);
  const pdfResizeObserverRef = useRef<ResizeObserver | null>(null);
  const pdfWindowResizeRef = useRef<(() => void) | null>(null);
  const pdfPagesRef = useRef<PdfPageNode[]>([]);
  const pdfPageRef = useRef(1);
  const pdfScaleRef = useRef(PDF_MAX_SCALE);
  const pdfBaseWidthRef = useRef(0);
  const epubBookRef = useRef<EpubBook | null>(null);
  const epubRenditionRef = useRef<EpubRendition | null>(null);

  // ---- reset the reader and restore the document's conversation ----
  useEffect(() => {
    const urlConversation = searchParams.get('conversation');
    const chatParam = searchParams.get('chat');

    setDoc(null);
    setFileData(null);
    setLoadError(null);
    setRenderError(null);
    setPhase(id ? 'loading' : 'sample');
    setActionError(null);
    setCropNotice(null);
    setCropping(false);
    setCropRect(null);
    setSelectionText(null);
    setSelectionLocator('');
    setSelectionRect(null);
    selectionRangeRef.current = null;
    setContentsOpen(false);
    setTocQuery('');
    setTocExpanded(false);
    setOverflowOpen(false);
    setConversationId(urlConversation);
    setChatMode(urlConversation || chatParam === 'conversation' ? 'conversation' : 'draft');
    setChatOpen(chatParam === 'draft' || chatParam === 'conversation');
    setConversationRestoreDone(id === undefined);
    conversationTouchedRef.current = false;
    setContextImageId(null);
    setExcerpt('');
    setQueuedTurn(null);
    setPdfPages(0);
    setPdfPage(1);
    pdfPageRef.current = 1;
    setChapter(id ? '' : 'Book II');

    if (!id) {
      setTocEntries(SAMPLE_TOC);
      return () => {};
    }

    setTocEntries([]);
    let cancelled = false;
    void api
      .listConversations({ documentId: id })
      .then((list) => {
        if (cancelled) return;
        if (!conversationTouchedRef.current) {
          let chosen = urlConversation;
          if (urlConversation) {
            if (list.length > 0 && !list.some((item) => item.id === urlConversation)) {
              chosen = latestConversationId(list);
            }
          } else {
            chosen = latestConversationId(list);
          }
          if (chosen) {
            setConversationId(chosen);
            setChatMode('conversation');
          }
        }
        setConversationRestoreDone(true);
      })
      .catch(() => {
        if (cancelled) return;
        setConversationRestoreDone(true);
      });
    return () => {
      cancelled = true;
    };
    // The URL is captured once per document; later search-param edits are ours.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id]);

  // ---- fetch the document metadata and bytes ----
  useEffect(() => {
    if (!id) return;
    let cancelled = false;
    setDoc(null);
    setFileData(null);
    setLoadError(null);
    setRenderError(null);
    setPhase('loading');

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
        setPhase('ready');
      } catch (caught) {
        if (cancelled) return;
        setDoc(null);
        setFileData(null);
        setLoadError(message(caught, 'Could not open that document.'));
        setPhase('error');
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [id, reloadKey]);

  // ---- render PDF pages with an observer, or the EPUB rendition ----
  useEffect(() => {
    if (!doc || !fileData) return;
    let cancelled = false;
    const isCancelled = () => cancelled;
    setRenderError(null);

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
    pdfResizeObserverRef.current?.disconnect();
    pdfResizeObserverRef.current = null;
    if (pdfWindowResizeRef.current) {
      window.removeEventListener('resize', pdfWindowResizeRef.current);
      pdfWindowResizeRef.current = null;
    }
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

  /** Usable width inside the PDF host's padding and border. */
  function measurePdfContentWidth(): number {
    const host = pdfHostRef.current;
    if (!host) return 0;
    const width = host.clientWidth || scrollRef.current?.clientWidth || 0;
    if (!(width > 0)) return 0;
    let chrome = 0;
    try {
      const style = window.getComputedStyle(host);
      chrome = [
        style.paddingLeft,
        style.paddingRight,
        style.borderLeftWidth,
        style.borderRightWidth,
      ].reduce((sum, value) => {
        const parsed = Number.parseFloat(value);
        return sum + (Number.isFinite(parsed) ? parsed : 0);
      }, 0);
    } catch {
      chrome = 0;
    }
    return Math.max(0, width - chrome);
  }

  function computePdfScale(): number {
    if (!(pdfBaseWidthRef.current > 0)) return PDF_MAX_SCALE;
    return pdfFitScale(measurePdfContentWidth(), pdfBaseWidthRef.current);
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
      setTocEntries(
        Array.from({ length: pdfDocument.numPages }, (_, index) => ({
          label: `Page ${index + 1}`,
          href: `page-${index + 1}`,
          depth: 0,
        })),
      );
      setChapter(`Page ${pdfPageRef.current}`);
      await buildPdfPages(pdfDocument, isCancelled);
      if (isCancelled()) return;
      observePdfResize(isCancelled);
      scrollToPage(pdfPageRef.current);
    } catch (caught) {
      if (isCancelled()) return;
      console.error('pdf', caught);
      setRenderError('That PDF could not be rendered.');
    }
  }

  /** Lays out every page at the fit-width scale and renders each as it scrolls in. */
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

    const dimensions: { index: number; baseWidth: number; baseHeight: number }[] = [];
    for (let index = 1; index <= pdfDocument.numPages; index += 1) {
      const page = await pdfDocument.getPage(index);
      if (isCancelled() || pdfDocumentRef.current !== pdfDocument) return;
      const base = page.getViewport({ scale: 1 });
      dimensions.push({ index, baseWidth: base.width, baseHeight: base.height });
    }
    const maxBaseWidth = Math.max(1, ...dimensions.map((item) => item.baseWidth));
    pdfBaseWidthRef.current = maxBaseWidth;
    const scale = computePdfScale();
    pdfScaleRef.current = scale;

    const observer =
      typeof IntersectionObserver === 'undefined'
        ? null
        : new IntersectionObserver(
            (entries) => {
              for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                const index = Number((entry.target as HTMLElement).dataset['page']);
                void renderPdfPage(index);
              }
            },
            { root: scroll ?? null, rootMargin: '800px 0px' },
          );
    pdfObserverRef.current = observer;

    for (const dimension of dimensions) {
      const width = dimension.baseWidth * scale;
      const height = dimension.baseHeight * scale;
      const container = window.document.createElement('div');
      container.className = 'pdf-page';
      container.dataset['page'] = String(dimension.index);
      container.style.width = `${width}px`;
      container.style.height = `${height}px`;
      applyScaleFactor(container, scale);

      const canvas = window.document.createElement('canvas');
      canvas.className = 'pdf-canvas';
      const text = window.document.createElement('div');
      text.className = 'textLayer';
      container.append(canvas, text);
      host.appendChild(container);

      pdfPagesRef.current.push({
        index: dimension.index,
        container,
        canvas,
        text,
        rendered: false,
        baseWidth: dimension.baseWidth,
        baseHeight: dimension.baseHeight,
      });
      observer?.observe(container);
    }
  }

  /** Re-lays out every page when the host width changes (resize / panel toggle). */
  function layoutPdfPages(scale: number): void {
    const scroll = scrollRef.current;
    const ratio = scroll && scroll.scrollHeight > 0 ? scroll.scrollTop / scroll.scrollHeight : 0;
    pdfScaleRef.current = scale;
    for (const node of pdfPagesRef.current) {
      const width = node.baseWidth * scale;
      const height = node.baseHeight * scale;
      node.container.style.width = `${width}px`;
      node.container.style.height = `${height}px`;
      applyScaleFactor(node.container, scale);
      node.canvas.style.width = `${width}px`;
      node.canvas.style.height = `${height}px`;
      node.text.replaceChildren();
      node.rendered = false;
      pdfObserverRef.current?.unobserve(node.container);
      pdfObserverRef.current?.observe(node.container);
    }
    if (scroll && ratio > 0) scroll.scrollTop = ratio * scroll.scrollHeight;
  }

  function observePdfResize(isCancelled: () => boolean): void {
    pdfResizeObserverRef.current?.disconnect();
    pdfResizeObserverRef.current = null;
    if (pdfWindowResizeRef.current) {
      window.removeEventListener('resize', pdfWindowResizeRef.current);
      pdfWindowResizeRef.current = null;
    }
    const target = scrollRef.current ?? pdfHostRef.current;
    const relayout = (): void => {
      if (isCancelled()) return;
      const next = computePdfScale();
      if (Math.abs(next - pdfScaleRef.current) > 0.001) layoutPdfPages(next);
    };
    if (target && typeof ResizeObserver !== 'undefined') {
      const observer = new ResizeObserver(() => relayout());
      observer.observe(target);
      pdfResizeObserverRef.current = observer;
    }
    window.addEventListener('resize', relayout);
    pdfWindowResizeRef.current = relayout;
  }

  async function renderPdfPage(pageNumber: number): Promise<void> {
    const node = pdfPagesRef.current[pageNumber - 1];
    const pdfDocument = pdfDocumentRef.current;
    if (!node || node.rendered || !pdfDocument) return;
    node.rendered = true;

    try {
      const page = await pdfDocument.getPage(pageNumber);
      const scale = pdfScaleRef.current;
      const viewport = page.getViewport({ scale });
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
    const changed = pageNumber !== pdfPageRef.current;
    pdfPageRef.current = pageNumber;
    if (changed) setPdfPage(pageNumber);
    setChapter(`Page ${pageNumber}`);
    if (changed && doc) {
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
      rendition.themes.register('parchment', EPUB_PARCHMENT_THEME);
      rendition.themes.select('parchment');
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
        const entries = flattenTocEntries(navigation?.toc ?? []);
        setTocEntries(entries.length > 0 ? entries : [{ label: 'Start', href: '', depth: 0 }]);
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
        const selection = contents.window.getSelection();
        const text = selection?.toString()?.trim();
        if (!text || !selection || selection.rangeCount === 0) return;
        const range = selection.getRangeAt(0);
        const bounds = selectionRectForRange(range);
        const frame = contents.window.frameElement;
        const frameBounds = frame ? frame.getBoundingClientRect() : null;
        const left = frameBounds?.left ?? 0;
        const top = frameBounds?.top ?? 0;
        const rect = bounds
          ? {
              left: bounds.left + left,
              top: bounds.top + top,
              right: bounds.right + left,
              bottom: bounds.bottom + top,
              width: bounds.width,
              height: bounds.height,
            }
          : null;
        capture(text, cfiRange, rect, { range, frame });
      });
    } catch (caught) {
      if (isCancelled()) return;
      console.error('epub', caught);
      setRenderError('That EPUB could not be rendered.');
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

  function capture(
    text: string,
    locator: string,
    rect: SelectionRect | null,
    range: { range: Range; frame: Element | null } | null = null,
  ): void {
    setSelectionText(text);
    setSelectionLocator(locator);
    setSelectionRect(rect);
    selectionRangeRef.current = range;
  }

  function dismissSelection(): void {
    setSelectionText(null);
    setSelectionLocator('');
    setSelectionRect(null);
    selectionRangeRef.current = null;
    window.getSelection()?.removeAllRanges();
  }

  /** Keeps the pill attached while the page scrolls, or dismisses it when gone. */
  function refreshSelectionPill(): void {
    const stored = selectionRangeRef.current;
    if (!stored) return;
    const bounds = selectionRectForRange(stored.range);
    if (!bounds) {
      dismissSelection();
      return;
    }
    const frameBounds = stored.frame ? stored.frame.getBoundingClientRect() : null;
    const left = frameBounds?.left ?? 0;
    const top = frameBounds?.top ?? 0;
    const next: SelectionRect = {
      left: bounds.left + left,
      top: bounds.top + top,
      right: bounds.right + left,
      bottom: bounds.bottom + top,
      width: bounds.width,
      height: bounds.height,
    };
    if (!(next.width > 0) || !(next.height > 0)) {
      dismissSelection();
      return;
    }
    const height = typeof window === 'undefined' ? 768 : window.innerHeight;
    if (next.bottom < 0 || next.top > height) {
      dismissSelection();
      return;
    }
    setSelectionRect(next);
  }

  // Selections can be made with a mouse, a finger, or the keyboard. Listen to
  // all of them; EPUB selections arrive through epubjs' own `selected` event.
  useEffect(() => {
    const readSelection = (): void => {
      const selection = window.getSelection();
      if (!selection || selection.rangeCount === 0) return;
      const selected = selection.toString().trim();
      if (!selected) return;
      const range = selection.getRangeAt(0);
      const container = scrollRef.current;
      if (container && !container.contains(range.commonAncestorContainer)) return;
      capture(
        selected,
        isPdf ? String(pdfPageRef.current) : chapter,
        selectionRectForRange(range),
        { range, frame: null },
      );
    };
    const onSelectionChange = (): void => {
      readSelection();
    };

    document.addEventListener('selectionchange', onSelectionChange);
    document.addEventListener('pointerup', onSelectionChange);
    document.addEventListener('mouseup', onSelectionChange);
    document.addEventListener('touchend', onSelectionChange);
    document.addEventListener('keyup', onSelectionChange);
    return () => {
      document.removeEventListener('selectionchange', onSelectionChange);
      document.removeEventListener('pointerup', onSelectionChange);
      document.removeEventListener('mouseup', onSelectionChange);
      document.removeEventListener('touchend', onSelectionChange);
      document.removeEventListener('keyup', onSelectionChange);
    };
    // Re-register when the locator inputs change so a new selection carries the
    // current page or chapter.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [isPdf, chapter]);

  useEffect(() => {
    const onResize = (): void => {
      setViewport(viewportSnapshot());
      refreshSelectionPill();
    };
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
    // refreshSelectionPill only reads refs and setters.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // ---- screenshot crop ----
  const startCrop = (): void => {
    setCropNotice(null);
    if (!isPdf) {
      setCropNotice({ kind: 'status', text: 'Screenshots are available for PDFs for now.' });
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

  function enqueueTurn(content: string, imageIdArg: string | null = null): void {
    queuedIdRef.current += 1;
    setQueuedTurn({ id: queuedIdRef.current, content, imageId: imageIdArg });
    setChatOpen(true);
  }

  async function confirmCrop(rectOverride?: CropRect | null): Promise<void> {
    const rect = rectOverride === undefined ? cropRect : rectOverride;
    const host = pdfHostRef.current;
    setCropping(false);
    setCropRect(null);
    cropAnchorRef.current = null;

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
      if (conversationId) {
        conversationTouchedRef.current = true;
        enqueueTurn('', image.id);
        setChatMode('conversation');
        dismissSelection();
        return;
      }

      const conversation = await api.createConversation({
        excerpt: '',
        documentId: doc?.id ?? null,
        imageId: image.id,
      });
      conversationTouchedRef.current = true;
      setConversationId(conversation.id);
      setContextImageId(image.id);
      setExcerpt('');
      setChatMode('conversation');
      setChatOpen(true);
      dismissSelection();
    } catch {
      setCropNotice({ kind: 'alert', text: 'Could not capture that region.' });
    } finally {
      setSaving(false);
      setCropRect(null);
    }
  }

  function captureWholePage(): void {
    const node = pdfPagesRef.current[pdfPageRef.current - 1];
    const host = pdfHostRef.current;
    if (!node || !host) return;
    const hostBounds = host.getBoundingClientRect();
    const pageBounds = node.container.getBoundingClientRect();
    if (pageBounds.width < 8 || pageBounds.height < 8) return;
    void confirmCrop({
      x: pageBounds.left - hostBounds.left,
      y: pageBounds.top - hostBounds.top,
      w: pageBounds.width,
      h: pageBounds.height,
    });
  }

  useEffect(() => {
    if (cropping) cropPageButtonRef.current?.focus();
  }, [cropping]);

  /** Text of the page (or EPUB section) currently in view, for the page fallback. */
  function collectPageText(): string {
    if (phase === 'sample') return SAMPLE_PARAGRAPHS.join('\n\n');
    if (phase !== 'ready') return '';
    if (isPdf) {
      const readNode = (node: PdfPageNode | undefined): string =>
        (node?.text.textContent ?? '').replace(/\s+/g, ' ').trim();
      const currentPage = readNode(pdfPagesRef.current[pdfPageRef.current - 1]);
      if (currentPage) return currentPage;
      for (const node of pdfPagesRef.current) {
        const rendered = readNode(node);
        if (rendered) return rendered;
      }
      return '';
    }
    if (doc) {
      const contents = epubRenditionRef.current?.getContents?.() as unknown;
      const list = Array.isArray(contents) ? contents : contents ? [contents] : [];
      return list
        .map((content) => {
          const body = (content as { document?: Document }).document?.body;
          return body?.textContent ?? '';
        })
        .join('\n\n');
    }
    return '';
  }

  /** Always-available fallback: open the chat with an excerpt from this page. */
  function askAboutPage(): void {
    const pageText = excerptFromText(collectPageText()) || chapter;
    if (conversationId) {
      if (pageText) enqueueTurn(pageText);
      setChatMode('conversation');
      setChatOpen(true);
    } else {
      setExcerpt(pageText);
      setContextImageId(null);
      setChatMode('draft');
      setChatOpen(true);
    }
    dismissSelection();
  }

  async function askAi(): Promise<void> {
    const text = selectionText ?? '';
    if (!text) {
      askAboutPage();
      return;
    }

    // While a conversation is open for this document, the excerpt joins it rather
    // than starting another (ADR 0003).
    if (conversationId) {
      enqueueTurn(text);
      setChatMode('conversation');
      dismissSelection();
      return;
    }

    setSaving(true);
    setActionError(null);
    setCropNotice(null);
    try {
      const conversation = await api.createConversation({
        excerpt: text,
        documentId: doc?.id ?? null,
        locator: selectionLocator || null,
      });
      conversationTouchedRef.current = true;
      setConversationId(conversation.id);
      setContextImageId(null);
      setExcerpt(text);
      setChatMode('conversation');
      setChatOpen(true);
      dismissSelection();
    } catch {
      setActionError('Could not start a chat.');
    } finally {
      setSaving(false);
    }
  }

  function openChat(): void {
    if (conversationId) {
      setChatMode('conversation');
    } else {
      const seed = selectionText ?? '';
      setExcerpt(seed);
      setContextImageId(null);
      setChatMode('draft');
    }
    setChatOpen(true);
    dismissSelection();
  }

  function toggleWarmPages(): void {
    setWarmPages((value) => {
      const next = !value;
      writeWarmPagesPreference(next);
      return next;
    });
  }

  function jumpToChapter(entry: TocEntry): void {
    setContentsOpen(false);
    if (isPdf) {
      const page = Number(entry.label.replace(/^Page\s+/, ''));
      if (Number.isFinite(page) && page > 0) scrollToPage(page);
      return;
    }
    if (entry.href) {
      void epubRenditionRef.current?.display?.(entry.href);
      return;
    }
    setChapter(entry.label);
  }

  useEffect(() => {
    if (!overflowOpen) return;
    const firstItem = overflowMenuRef.current?.querySelector<HTMLElement>('[role^="menuitem"]');
    firstItem?.focus();
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') setOverflowOpen(false);
    };
    const onPointerDown = (event: globalThis.PointerEvent): void => {
      if (!overflowRef.current?.contains(event.target as Node)) setOverflowOpen(false);
    };
    document.addEventListener('keydown', onKeyDown);
    document.addEventListener('pointerdown', onPointerDown);
    return () => {
      document.removeEventListener('keydown', onKeyDown);
      document.removeEventListener('pointerdown', onPointerDown);
    };
  }, [overflowOpen]);

  useEffect(() => {
    if (contentsOpen) {
      setTocQuery('');
      const currentIndex = tocEntries.findIndex((entry) => entry.label === chapter);
      setTocExpanded(currentIndex >= TOC_PAGE_SIZE);
    }
    // Opening the dialog resets the filter and reveals a far-down current item.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [contentsOpen]);

  useEffect(() => {
    if (!contentsOpen) return;
    const current = tocListRef.current?.querySelector<HTMLElement>('.toc-item--current');
    current?.scrollIntoView?.({ block: 'center' });
  }, [contentsOpen, tocQuery, tocExpanded, chapter, tocEntries]);

  // Keep the conversation id and open panel in the URL for refresh/re-entry.
  useEffect(() => {
    const next = new URLSearchParams(searchParams);
    if (conversationId) next.set('conversation', conversationId);
    else next.delete('conversation');
    if (chatOpen) {
      if (conversationId) next.set('chat', 'conversation');
      else if (!conversationRestoreDone && searchParams.get('chat') === 'conversation') {
        next.set('chat', 'conversation');
      } else next.set('chat', 'draft');
    } else {
      next.delete('chat');
    }
    const nextString = next.toString();
    if (nextString === searchParams.toString()) return;
    setSearchParams(next, { replace: true });
  }, [conversationId, chatOpen, conversationRestoreDone, searchParams, setSearchParams]);

  const normalizedTocQuery = tocQuery.trim().toLowerCase();
  const filteredChapters =
    normalizedTocQuery === ''
      ? tocEntries
      : tocEntries.filter((entry) => entry.label.toLowerCase().includes(normalizedTocQuery));
  const visibleChapters = tocExpanded ? filteredChapters : filteredChapters.slice(0, TOC_PAGE_SIZE);
  const cropValid = cropRect !== null && cropRect.w >= 8 && cropRect.h >= 8;
  const pillStyle =
    !isCompact && selectionRect ? selectionPillPosition(selectionRect, viewport) : undefined;
  const headingTitle =
    phase === 'sample'
      ? 'Sample reading'
      : phase === 'error'
        ? 'Document unavailable'
        : phase === 'loading'
          ? 'Opening document…'
          : doc?.title || 'Untitled document';

  const onReaderScroll = (): void => {
    onPdfScroll();
    refreshSelectionPill();
  };

  const chatPanel = (
    <ChatPanel
      mode={chatMode}
      conversationId={conversationId}
      documentId={doc?.id ?? null}
      excerpt={excerpt}
      imageId={contextImageId}
      queuedTurn={queuedTurn}
      onQueuedTurnConsumed={(turnId) =>
        setQueuedTurn((turn) => (turn && turn.id === turnId ? null : turn))
      }
      onConversationUpdated={(updated) => {
        conversationTouchedRef.current = true;
        setConversationId(updated.id);
      }}
      onClose={() => {
        setChatOpen(false);
        setQueuedTurn(null);
      }}
      onStarted={(next) => {
        conversationTouchedRef.current = true;
        setConversationId(next);
        setChatMode('conversation');
      }}
    />
  );

  return (
    <section
      className={`reader${chatOpen && isExpanded ? ' reader--chat' : ''}`}
      data-window={windowClass}
    >
      <div className="reader__main">
        <header className="reader__bar">
          <Link className="icon-btn" to="/library" aria-label="Back" title="Back to library">
            <span className="ms" aria-hidden="true">
              arrow_back
            </span>
          </Link>
          <div className="reader__titles">
            <h1 className="reader__title" title={headingTitle}>
              {headingTitle}
            </h1>
            {chapter && phase !== 'loading' && phase !== 'error' && (
              <span className="reader__sub">{chapter}</span>
            )}
          </div>
          <div className="reader__actions">
            <button
              className="btn btn--filled reader__ask"
              aria-label="Ask AI"
              title="Ask AI"
              aria-describedby="reader-ask-hint"
              disabled={saving || phase === 'loading' || phase === 'error'}
              onClick={() => void askAi()}
            >
              <span className="ms" aria-hidden="true">
                chat_bubble
              </span>
              <span className="reader__ask-label">Ask AI</span>
            </button>
            <button
              className="icon-btn"
              aria-label="Contents"
              title="Contents"
              onClick={() => setContentsOpen(true)}
            >
              <span className="ms" aria-hidden="true">
                list
              </span>
            </button>
            <div className="reader__overflow" ref={overflowRef}>
              <button
                className="icon-btn"
                aria-label="More reader actions"
                title="More reader actions"
                aria-haspopup="menu"
                aria-expanded={overflowOpen}
                aria-controls="reader-actions-menu"
                onClick={() => setOverflowOpen((value) => !value)}
              >
                <span className="ms" aria-hidden="true">
                  more_vert
                </span>
              </button>
              {overflowOpen && (
                <div
                  className="reader__menu"
                  id="reader-actions-menu"
                  role="menu"
                  aria-label="Reader actions"
                  ref={overflowMenuRef}
                >
                  <button
                    type="button"
                    role="menuitem"
                    className="reader__menu-item"
                    onClick={() => {
                      setOverflowOpen(false);
                      startCrop();
                    }}
                  >
                    <span className="ms" aria-hidden="true">
                      photo_camera
                    </span>
                    <span>Screenshot a passage</span>
                  </button>
                  {isPdf && (
                    <button
                      type="button"
                      role="menuitemcheckbox"
                      aria-checked={warmPages}
                      className="reader__menu-item"
                      onClick={toggleWarmPages}
                    >
                      <span className="ms" aria-hidden="true">
                        {warmPages ? 'check_box' : 'check_box_outline_blank'}
                      </span>
                      <span>Warm pages</span>
                    </button>
                  )}
                  <button
                    type="button"
                    role="menuitem"
                    className="reader__menu-item"
                    onClick={() => {
                      setOverflowOpen(false);
                      openChat();
                    }}
                  >
                    <span className="ms" aria-hidden="true">
                      forum
                    </span>
                    <span>{conversationId ? 'Open conversation' : 'Chat'}</span>
                  </button>
                </div>
              )}
            </div>
          </div>
        </header>

        <p className="reader__ask-hint" id="reader-ask-hint">
          {selectionText
            ? 'Selection ready — Ask AI quotes it.'
            : 'Select text for a precise excerpt — Ask AI uses this page when nothing is selected.'}
        </p>

        {actionError !== null && (
          <p className="banner-error" role="alert">
            {actionError}
          </p>
        )}
        {cropNotice !== null && (
          <p
            className={cropNotice.kind === 'alert' ? 'banner-error' : 'desk-note'}
            role={cropNotice.kind === 'alert' ? 'alert' : 'status'}
          >
            {cropNotice.text}
          </p>
        )}

        {cropping && (
          <div className="crop-bar" role="group" aria-label="Screenshot capture">
            <span>Drag a rectangle, or capture the whole page.</span>
            <button
              className="btn btn--filled"
              disabled={saving || !cropValid}
              onClick={() => void confirmCrop()}
            >
              Capture selection
            </button>
            <button
              className="btn"
              ref={cropPageButtonRef}
              disabled={saving}
              onClick={captureWholePage}
            >
              Capture whole page
            </button>
            <button className="btn" onClick={cancelCrop}>
              Cancel
            </button>
          </div>
        )}

        {selectionText && (
          <div
            className="selection-action"
            role="group"
            aria-label="Selection actions"
            style={pillStyle}
            onMouseDown={(event) => event.preventDefault()}
            onPointerDown={(event) => event.preventDefault()}
          >
            <button className="btn btn--filled" disabled={saving} onClick={() => void askAi()}>
              Ask AI
            </button>
            <button className="btn" onClick={dismissSelection}>
              Dismiss
            </button>
          </div>
        )}

        <div
          className={`reader__scroll${warmPages && isPdf ? ' reader__scroll--warm' : ''}`}
          ref={scrollRef}
          onScroll={onReaderScroll}
        >
          {phase === 'loading' && (
            <div className="reader-skeleton" role="status" aria-label="Opening document">
              <span className="skeleton skeleton--title" />
              <span className="skeleton skeleton--line" />
              <span className="skeleton skeleton--line" />
              <span className="skeleton skeleton--line reader-skeleton__short" />
              <span className="skeleton skeleton--line reader-skeleton__short" />
              <span className="sr-only">Opening document…</span>
            </div>
          )}

          {phase === 'error' && (
            <div className="reader-error" role="alert">
              <span className="ms" aria-hidden="true">
                error_outline
              </span>
              <p>{loadError ?? 'Could not open that document.'}</p>
              <button
                className="btn btn--filled"
                onClick={() => setReloadKey((count) => count + 1)}
              >
                Retry
              </button>
            </div>
          )}

          {phase === 'ready' && renderError !== null && (
            <div className="reader-error" role="alert">
              <span className="ms" aria-hidden="true">
                error_outline
              </span>
              <p>{renderError}</p>
              <button
                className="btn btn--filled"
                onClick={() => setReloadKey((count) => count + 1)}
              >
                Retry
              </button>
            </div>
          )}

          {phase === 'ready' &&
            renderError === null &&
            (isPdf ? (
              <div className="pdf-host" ref={pdfHostRef}>
                <div className="pdf-pages" ref={pdfPagesHostRef} />
                {cropping && (
                  <div
                    className="crop-overlay"
                    role="group"
                    aria-label="Crop area"
                    tabIndex={0}
                    onKeyDown={(event) => {
                      if (event.key === 'Escape') cancelCrop();
                    }}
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
            ))}

          {phase === 'sample' && (
            <article className="reading">
              <p className="reading__sample-label">
                Sample text — open a document to read your own.
              </p>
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
          <span className="reader__chapter" title={chapter}>
            {chapter}
          </span>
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
              if (!open) {
                setChatOpen(false);
                setQueuedTurn(null);
              }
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
                  {conversationId ? 'Chat' : 'New chat'}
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
            <div className="contents-dialog__head">
              <Dialog.Title className="dialog-title">Contents</Dialog.Title>
              <Dialog.Close asChild>
                <button className="icon-btn" aria-label="Close contents" title="Close contents">
                  <span className="ms" aria-hidden="true">
                    close
                  </span>
                </button>
              </Dialog.Close>
            </div>
            {tocEntries.length > 0 && (
              <input
                className="contents-filter"
                type="search"
                aria-label="Filter contents"
                placeholder="Filter contents"
                value={tocQuery}
                onChange={(event) => {
                  setTocQuery(event.target.value);
                  setTocExpanded(false);
                }}
              />
            )}
            <div className="toc-list" role="list" ref={tocListRef}>
              {tocEntries.length === 0 && <p className="screen__sub">No contents yet.</p>}
              {tocEntries.length > 0 && filteredChapters.length === 0 && (
                <p className="screen__sub">No matching chapters.</p>
              )}
              {visibleChapters.map((entry, index) => {
                const current = entry.label === chapter;
                const depth = Math.min(entry.depth, 8);
                return (
                  <div
                    key={`${entry.label}-${entry.href}-${index}`}
                    className="toc-row"
                    role="listitem"
                  >
                    <button
                      className={`toc-item${current ? ' toc-item--current' : ''}`}
                      style={{ paddingInlineStart: `${12 + depth * 18}px` }}
                      data-depth={depth}
                      aria-current={current ? 'true' : undefined}
                      onClick={() => jumpToChapter(entry)}
                    >
                      {entry.label}
                    </button>
                  </div>
                );
              })}
              {!tocExpanded && filteredChapters.length > TOC_PAGE_SIZE && (
                <button className="btn btn--text toc-more" onClick={() => setTocExpanded(true)}>
                  Show all {filteredChapters.length} entries
                </button>
              )}
            </div>
          </Dialog.Content>
        </Dialog.Portal>
      </Dialog.Root>
    </section>
  );
}
