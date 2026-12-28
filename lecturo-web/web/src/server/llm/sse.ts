/**
 * Server-Sent Events parsing and encoding.
 *
 * `SseParser` is a line-oriented parser: `data:` and
 * `event:` lines accumulate, comments are ignored, a blank line flushes, and
 * data lines are joined with newlines. It is incremental so a stream can be
 * parsed chunk by chunk.
 */

export interface SseEvent {
  readonly event: string;
  readonly data: string;
}

export class SseParser {
  private buffer = '';
  private event: string[] = [];
  private data: string[] = [];

  /** Feeds decoded text; returns every event completed by this chunk. */
  push(text: string): SseEvent[] {
    const events: SseEvent[] = [];
    this.buffer += text;

    for (;;) {
      const newline = this.buffer.indexOf('\n');
      if (newline < 0) break;
      let line = this.buffer.slice(0, newline);
      this.buffer = this.buffer.slice(newline + 1);
      if (line.endsWith('\r')) line = line.slice(0, -1);
      const event = this.processLine(line);
      if (event) events.push(event);
    }
    return events;
  }

  /**
   * Processes a trailing unterminated line and flushes any pending event at
   * EOF. No events may follow.
   */
  finish(): SseEvent[] {
    const events: SseEvent[] = [];
    if (this.buffer !== '') {
      let line = this.buffer;
      this.buffer = '';
      if (line.endsWith('\r')) line = line.slice(0, -1);
      const event = this.processLine(line);
      if (event) events.push(event);
    }
    const flushed = this.flush();
    if (flushed) events.push(flushed);
    return events;
  }

  private processLine(line: string): SseEvent | null {
    if (line === '') return this.flush();
    if (line.startsWith(':')) return null;
    if (line.startsWith('event:')) {
      this.event.push(line.slice('event:'.length).trim());
      return null;
    }
    if (line.startsWith('data:')) {
      this.data.push(line.slice('data:'.length).trim());
      return null;
    }
    return null;
  }

  private flush(): SseEvent | null {
    if (this.event.length === 0 && this.data.length === 0) return null;
    const event: SseEvent = {
      event: this.event.join('\n'),
      data: this.data.join('\n'),
    };
    this.event = [];
    this.data = [];
    return event;
  }
}

/** Parses a complete SSE text (all events), flushing the trailing event. */
export function parseSseText(text: string): SseEvent[] {
  const parser = new SseParser();
  return [...parser.push(text), ...parser.finish()];
}

/**
 * Reads a `text/event-stream` response body, invoking `onEvent` for each event
 * in order. An error thrown by `onEvent` cancels the body and propagates.
 */
export async function readSse(
  body: ReadableStream<Uint8Array> | null,
  onEvent: (event: SseEvent) => void | Promise<void>,
): Promise<void> {
  if (!body) return;
  const reader = body.getReader();
  const decoder = new TextDecoder();
  const parser = new SseParser();
  let finished = false;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (!value) continue;
      const events = parser.push(decoder.decode(value, { stream: true }));
      for (const event of events) await onEvent(event);
    }
    finished = true;
    const tail = decoder.decode();
    const events = [...parser.push(tail), ...parser.finish()];
    for (const event of events) await onEvent(event);
  } catch (error) {
    try {
      await reader.cancel();
    } catch {
      /* the stream may already be closed */
    }
    throw error;
  } finally {
    if (!finished) {
      try {
        reader.releaseLock();
      } catch {
        /* ignore */
      }
    }
  }
  reader.releaseLock();
}

/** Encodes one named SSE event as `event: <name>\ndata: <json>\n\n`. */
export function encodeSseEvent(event: string, payload: unknown): string {
  return `event: ${event}\ndata: ${JSON.stringify(payload)}\n\n`;
}
