import { describe, expect, it } from 'vitest';
import { parseSseEvent } from './sse';

describe('parseSseEvent', () => {
  it('parses named events with JSON data', () => {
    expect(parseSseEvent('event: delta\ndata: {"text":"Hel"}')).toEqual({
      event: 'delta',
      data: { text: 'Hel' },
    });
  });

  it('defaults the event name to message', () => {
    expect(parseSseEvent('data: {"ok":true}')).toEqual({
      event: 'message',
      data: { ok: true },
    });
  });

  it('joins multiple data lines with a newline', () => {
    expect(parseSseEvent('event: done\ndata: {"message":\ndata: {"id":"m1"}}')).toEqual({
      event: 'done',
      data: { message: { id: 'm1' } },
    });
  });

  it('handles CRLF line endings and comments', () => {
    expect(parseSseEvent(': keep-alive\r\nevent: error\r\ndata: {"error":{"code":"x"}}')).toEqual({
      event: 'error',
      data: { error: { code: 'x' } },
    });
  });

  it('rejects blocks without data or with invalid JSON', () => {
    expect(parseSseEvent('event: delta')).toBeNull();
    expect(parseSseEvent('event: delta\ndata: not json')).toBeNull();
    expect(parseSseEvent('')).toBeNull();
  });
});
