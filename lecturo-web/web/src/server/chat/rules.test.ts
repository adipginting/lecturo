import { describe, expect, it } from 'vitest';
import type { Conversation } from './types';
import {
  buildExcerpt,
  estimateTokens,
  excerptIsEmpty,
  isDraft,
  renameConversation,
  sendConversation,
} from './rules';

function draft(overrides: Partial<Conversation> = {}): Conversation {
  return {
    id: 'c1',
    title: 'New conversation',
    provider: 'deepseek',
    excerpt: { text: 'Throw away thy books.', imageId: null },
    documentId: null,
    documentTitle: null,
    documentLocator: null,
    promptId: null,
    sentAt: null,
    createdAt: new Date(0),
    updatedAt: new Date(0),
    ...overrides,
  };
}

describe('conversation rules', () => {
  it('sends a draft once, naming it from the first message', () => {
    expect(isDraft(draft())).toBe(true);
    const at = new Date(1000);
    const sent = sendConversation(draft(), 'Why throw away the books?', at);
    expect(isDraft(sent)).toBe(false);
    expect(sent.title).toBe('Why throw away the books?');
    expect(sent.sentAt).toEqual(at);

    const again = sendConversation(sent, 'second', new Date(2000));
    expect(again.title).toBe(sent.title);
    expect(again.sentAt).toEqual(at);
  });

  it('falls back to Untitled for a blank first message and truncates at 40 scalars', () => {
    expect(sendConversation(draft(), '   ', new Date(1)).title).toBe('New conversation');
    const long = 'a'.repeat(59) + '😀' + 'bbbbb';
    const sent = sendConversation(draft(), long, new Date(1));
    expect(sent.title).toBe('a'.repeat(40));
    expect(Array.from(sent.title)).toHaveLength(40);
  });

  it('renames with whitespace collapsing and leaves a blank rename untouched', () => {
    const sent = sendConversation(draft(), 'first', new Date(1));
    expect(renameConversation(sent, '   ').title).toBe('first');
    expect(renameConversation(sent, '  Benjamin   Franklin  ').title).toBe('Benjamin Franklin');
    expect(renameConversation(sent, 'a'.repeat(100)).title).toHaveLength(60);
  });

  it('builds trimmed excerpts and treats an empty draft as empty', () => {
    expect(buildExcerpt('  hi  ', null)).toEqual({ text: 'hi', imageId: null });
    expect(buildExcerpt('   ', null)).toEqual({ text: null, imageId: null });
    expect(excerptIsEmpty(buildExcerpt('   ', null))).toBe(true);
    expect(excerptIsEmpty(buildExcerpt('   ', 'img-1'))).toBe(false);
    expect(excerptIsEmpty(buildExcerpt('text', 'img-1'))).toBe(false);
  });

  it('estimates tokens at four bytes per token, rounded up', () => {
    expect(estimateTokens('')).toBe(0);
    expect(estimateTokens('abcd')).toBe(1);
    expect(estimateTokens('abcde')).toBe(2);
    expect(estimateTokens('abcdefgh')).toBe(2);
    // Token counts are based on UTF-8 bytes, so one emoji is a whole token.
    expect(estimateTokens('😀')).toBe(1);
    expect(estimateTokens('😀😀')).toBe(2);
    expect(estimateTokens('é')).toBe(1);
  });
});
