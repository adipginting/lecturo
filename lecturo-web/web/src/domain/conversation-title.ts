/**
 * Conversation naming and renaming rules.
 *
 * Pinned by `spec/fixtures/conversation-title.json`.
 */

/** What a conversation is called until someone or something names it. */
export const UNTITLED = 'New conversation';
/** The longest stored conversation name, in Unicode scalar values. */
export const MAX_LENGTH = 60;
/** The longest name taken from a first message, in Unicode scalar values. */
export const FROM_MESSAGE_LENGTH = 40;

// Unicode White_Space (the same notion Rust's `split_whitespace` uses), so
// whitespace collapsing matches the other clients.
const WHITESPACE = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/u;

/**
 * Collapse whitespace, trim, bound, trim trailing whitespace, and return
 * `null` when nothing remains. Length is counted in Unicode scalar values so
 * an emoji is never split.
 */
function shorten(input: string, maxLength: number): string | null {
  const words = input.split(WHITESPACE).filter((part) => part.length > 0);
  if (words.length === 0) return null;

  const collapsed = words.join(' ');
  const bounded = Array.from(collapsed).slice(0, maxLength).join('').trimEnd();
  return bounded.length > 0 ? bounded : null;
}

/** A name typed by the reader, bounded to {@link MAX_LENGTH}. */
export function normalizeTitle(input: string | null | undefined): string | null {
  return shorten(input ?? '', MAX_LENGTH);
}

/** The name a conversation takes from its first message, bounded to {@link FROM_MESSAGE_LENGTH}. */
export function titleFromMessage(message: string | null | undefined): string | null {
  return shorten(message ?? '', FROM_MESSAGE_LENGTH);
}
