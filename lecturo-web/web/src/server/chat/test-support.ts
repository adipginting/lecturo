import { UNTITLED } from '../../domain/conversation-title';
import { ChatNotFoundError } from './errors';
import type { ChatRepository } from './repository';
import { isDraft, renameConversation, sendConversation } from './rules';
import type { Conversation, ConversationWithMessages, DraftInput, Message } from './types';

interface StoredConversation {
  readonly userId: string;
  conversation: Conversation;
  model: string | null;
}

interface StoredMessage {
  readonly userId: string;
  message: Message;
}

function cloneConversation(conversation: Conversation): Conversation {
  return { ...conversation, excerpt: { ...conversation.excerpt } };
}

function cloneMessage(message: Message): Message {
  return { ...message };
}

/**
 * An in-memory ChatRepository with the same user scoping and draft/send/
 * compaction rules as the Postgres implementation. Test-only support.
 */
export class MemoryChatRepository implements ChatRepository {
  private readonly conversations = new Map<string, StoredConversation>();
  private readonly messageRows: StoredMessage[] = [];
  private sequence = 0;
  private clock = Date.UTC(2026, 0, 1);

  private now(): Date {
    this.clock += 1000;
    return new Date(this.clock);
  }

  private nextId(prefix: string): string {
    this.sequence += 1;
    return `${prefix}-${String(this.sequence).padStart(6, '0')}`;
  }

  private find(userId: string, id: string): StoredConversation {
    const stored = this.conversations.get(id);
    if (!stored || stored.userId !== userId) throw new ChatNotFoundError();
    return stored;
  }

  async list(userId: string, status: string, documentId: string | null): Promise<Conversation[]> {
    return [...this.conversations.values()]
      .filter((stored) => stored.userId === userId)
      .filter((stored) => documentId === null || stored.conversation.documentId === documentId)
      .filter((stored) => {
        if (status === '') return true;
        if (status === 'draft') return stored.conversation.sentAt === null;
        if (status === 'sent') return stored.conversation.sentAt !== null;
        return false;
      })
      .sort(
        (left, right) =>
          right.conversation.updatedAt.getTime() - left.conversation.updatedAt.getTime(),
      )
      .map((stored) => cloneConversation(stored.conversation));
  }

  async createDraft(input: DraftInput): Promise<Conversation> {
    const now = this.now();
    const conversation: Conversation = {
      id: this.nextId('conv'),
      title: UNTITLED,
      provider: input.provider,
      excerpt: { ...input.excerpt },
      documentId: input.documentId,
      documentTitle: input.documentTitle,
      documentLocator: input.documentLocator,
      // This in-memory row does not store prompt_id.
      promptId: null,
      sentAt: null,
      createdAt: now,
      updatedAt: now,
    };
    this.conversations.set(conversation.id, {
      userId: input.userId,
      conversation,
      model: null,
    });
    return cloneConversation(conversation);
  }

  async get(userId: string, id: string): Promise<ConversationWithMessages> {
    const stored = this.find(userId, id);
    return {
      conversation: cloneConversation(stored.conversation),
      messages: await this.messages(userId, id),
    };
  }

  async messages(userId: string, conversationId: string): Promise<Message[]> {
    return this.messageRows
      .filter((row) => row.userId === userId && row.message.conversationId === conversationId)
      .map((row) => cloneMessage(row.message));
  }

  async activeMessages(userId: string, conversationId: string): Promise<Message[]> {
    return (await this.messages(userId, conversationId)).filter((message) => !message.superseded);
  }

  async rename(userId: string, id: string, name: string): Promise<Conversation> {
    const stored = this.find(userId, id);
    const renamed = renameConversation(stored.conversation, name);
    stored.conversation = { ...renamed, updatedAt: this.now() };
    return cloneConversation(stored.conversation);
  }

  /** Test seam: attach a saved prompt to an existing conversation. */
  assignPrompt(userId: string, id: string, promptId: string | null): void {
    const stored = this.find(userId, id);
    stored.conversation = { ...stored.conversation, promptId };
  }

  async switchProvider(
    userId: string,
    id: string,
    provider: string | null,
    model: string | null,
  ): Promise<Conversation> {
    const stored = this.find(userId, id);
    stored.conversation = {
      ...stored.conversation,
      provider: provider ?? stored.conversation.provider,
      updatedAt: this.now(),
    };
    if (model !== null) stored.model = model;
    return cloneConversation(stored.conversation);
  }

  async delete(userId: string, id: string): Promise<void> {
    this.find(userId, id);
    this.conversations.delete(id);
    for (let index = this.messageRows.length - 1; index >= 0; index -= 1) {
      const row = this.messageRows[index] as StoredMessage;
      if (row.message.conversationId === id) this.messageRows.splice(index, 1);
    }
  }

  async markSent(userId: string, id: string, firstMessage: string): Promise<Conversation> {
    const stored = this.find(userId, id);
    if (!isDraft(stored.conversation)) return cloneConversation(stored.conversation);
    const sent = sendConversation(stored.conversation, firstMessage, this.now());
    stored.conversation = { ...sent, updatedAt: this.now() };
    return cloneConversation(stored.conversation);
  }

  private append(
    userId: string,
    conversationId: string,
    role: 'user' | 'assistant',
    content: string,
    imageId: string | null,
  ): Message {
    const stored = this.find(userId, conversationId);
    const message: Message = {
      id: this.nextId('msg'),
      conversationId,
      role,
      content,
      imageId,
      isSummary: false,
      superseded: false,
      createdAt: this.now(),
    };
    this.messageRows.push({ userId, message });
    stored.conversation = { ...stored.conversation, updatedAt: message.createdAt };
    return cloneMessage(message);
  }

  async appendMessage(
    userId: string,
    conversationId: string,
    role: 'user' | 'assistant',
    content: string,
  ): Promise<Message> {
    return this.append(userId, conversationId, role, content, null);
  }

  async appendImageMessage(
    userId: string,
    conversationId: string,
    content: string,
    imageId: string,
  ): Promise<Message> {
    return this.append(userId, conversationId, 'user', content, imageId);
  }

  async summarise(userId: string, conversationId: string, summary: string): Promise<Message> {
    const stored = this.find(userId, conversationId);
    for (const row of this.messageRows) {
      if (
        row.userId === userId &&
        row.message.conversationId === conversationId &&
        !row.message.superseded &&
        !row.message.isSummary
      ) {
        row.message = { ...row.message, superseded: true };
      }
    }
    const createdAt = this.now();
    const message: Message = {
      id: this.nextId('msg'),
      conversationId,
      role: 'assistant',
      content: summary,
      imageId: null,
      isSummary: true,
      superseded: false,
      createdAt,
    };
    this.messageRows.push({ userId, message });
    stored.conversation = { ...stored.conversation, updatedAt: createdAt };
    return cloneMessage(message);
  }
}
