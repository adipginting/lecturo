import {
  FROM_MESSAGE_LENGTH,
  UNTITLED,
  normalizeTitle,
  titleFromMessage,
} from '../../domain/conversation-title';
import type { Conversation, Excerpt } from './types';

/**
 * Conversation rules, using the shared title and role/budget rules in
 * `src/domain`.
 */

export function isDraft(conversation: Pick<Conversation, 'sentAt'>): boolean {
  return conversation.sentAt === null;
}

/**
 * Names a draft from its first message and marks it sent. A conversation that
 * is already sent is returned unchanged: a draft is sent once.
 */
export function sendConversation(
  conversation: Conversation,
  firstMessage: string,
  at: Date,
): Conversation {
  if (!isDraft(conversation)) return conversation;
  const title = titleFromMessage(firstMessage) ?? UNTITLED;
  return { ...conversation, title, sentAt: at };
}

/** A user-typed name; a blank name leaves the old title untouched. */
export function renameConversation(conversation: Conversation, name: string): Conversation {
  const normalized = normalizeTitle(name);
  return normalized === null ? conversation : { ...conversation, title: normalized };
}

/** Builds the frozen excerpt: trimmed text (null when blank) and optional crop id. */
export function buildExcerpt(text: string, imageId?: string | null): Excerpt {
  const trimmed = text.trim();
  return {
    text: trimmed === '' ? null : trimmed,
    imageId: imageId ?? null,
  };
}

export function excerptIsEmpty(excerpt: Excerpt): boolean {
  return excerpt.text === null && excerpt.imageId === null;
}

/**
 * Token estimate at four UTF-8 bytes per token, rounded up.
 */
export function estimateTokens(text: string): number {
  if (text === '') return 0;
  return Math.ceil(Buffer.byteLength(text, 'utf8') / 4);
}

export { FROM_MESSAGE_LENGTH, UNTITLED };
