/**
 * A tiny SSE reader for the API's named events (`delta`, `done`, `error`).
 * A pure parser keeps the streaming contract testable without a server.
 */
export interface SseEvent {
  readonly event: string;
  readonly data: unknown;
}

/** Parse one `event:`/`data:` block (the text between blank lines). */
export function parseSseEvent(raw: string): SseEvent | null {
  let event = 'message';
  const dataLines: string[] = [];

  for (const line of raw.split(/\r?\n/)) {
    if (line.startsWith(':')) continue;
    if (line.startsWith('event:')) event = line.slice(6).trim();
    else if (line.startsWith('data:')) dataLines.push(line.slice(5).trim());
  }

  if (dataLines.length === 0) return null;
  try {
    return { event, data: JSON.parse(dataLines.join('\n')) as unknown };
  } catch {
    return null;
  }
}
