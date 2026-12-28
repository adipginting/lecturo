/**
 * Stored message roles, the compaction summary flag, and provider mapping.
 *
 * Pinned by `spec/fixtures/message-roles.json`.
 */

/** The only two stored roles. A compaction summary is an assistant message with
 * `isSummary: true`, never a third role. */
export const MESSAGE_ROLES = ['user', 'assistant'] as const;

export type MessageRole = (typeof MESSAGE_ROLES)[number];

/** The flags that make an assistant message a compaction summary. */
export const COMPACT_SUMMARY = {
  role: 'assistant',
  isSummary: true,
  superseded: false,
} as const satisfies MessageRoleFlags;

/** A message folded into a summary. */
export const SUPERSEDED_MESSAGE = { superseded: true } as const;

/** Provider-visible roles. There is no separate provider role for summaries. */
export const PROVIDER_ROLES = {
  user: 'user',
  assistant: 'assistant',
  summary: 'assistant',
} as const satisfies Record<'user' | 'assistant' | 'summary', MessageRole>;

export interface MessageRoleFlags {
  readonly role: MessageRole;
  readonly isSummary?: boolean;
  readonly superseded?: boolean;
}

/** Only stored roles are allowed; a "summary" role is never stored. */
export function isMessageRole(value: string): value is MessageRole {
  return (MESSAGE_ROLES as readonly string[]).includes(value);
}

/** A compaction summary is an assistant message flagged `isSummary`. */
export function isSummaryMessage(message: MessageRoleFlags): boolean {
  return message.role === 'assistant' && message.isSummary === true;
}

/** A message is active iff it has not been folded into a summary. */
export function isActiveMessage(message: Pick<MessageRoleFlags, 'superseded'>): boolean {
  return message.superseded !== true;
}

/** Superseded messages are never sent to the provider. */
export function isSentToProvider(message: Pick<MessageRoleFlags, 'superseded'>): boolean {
  return isActiveMessage(message);
}

/** The provider-visible role. A summary remains an assistant message. */
export function providerRoleFor(role: MessageRole | 'summary'): MessageRole {
  return role === 'user' ? 'user' : 'assistant';
}
