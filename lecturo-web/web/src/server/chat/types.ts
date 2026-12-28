import type { MessageRole } from '../../domain/message-roles';

/** What a conversation is about: a passage, a crop, or both. Frozen at capture. */
export interface Excerpt {
  readonly text: string | null;
  readonly imageId: string | null;
}

/**
 * A conversation seeded by an excerpt. Until its first reply lands it is a
 * draft (no `sentAt`).
 */
export interface Conversation {
  readonly id: string;
  readonly title: string;
  readonly provider: string;
  readonly excerpt: Excerpt;
  readonly documentId: string | null;
  readonly documentTitle: string | null;
  readonly documentLocator: string | null;
  readonly promptId: string | null;
  readonly sentAt: Date | null;
  readonly createdAt: Date;
  readonly updatedAt: Date;
}

/** One turn in a conversation; a compaction summary is an assistant message. */
export interface Message {
  readonly id: string;
  readonly conversationId: string;
  readonly role: MessageRole;
  readonly content: string;
  readonly imageId: string | null;
  readonly isSummary: boolean;
  readonly superseded: boolean;
  readonly createdAt: Date;
}

/** Input to start a new draft. */
export interface DraftInput {
  readonly userId: string;
  readonly provider: string;
  readonly excerpt: Excerpt;
  readonly documentId: string | null;
  readonly documentTitle: string | null;
  readonly documentLocator: string | null;
  readonly promptId: string | null;
}

export interface ConversationWithMessages {
  readonly conversation: Conversation;
  readonly messages: readonly Message[];
}
