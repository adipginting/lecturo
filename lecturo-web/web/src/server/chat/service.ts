import type { ChatRepository } from './repository';
import type { Conversation, ConversationWithMessages, DraftInput, Message } from './types';

/** Chat use cases: delegates to the repository port. */
export class ChatService {
  constructor(readonly repo: ChatRepository) {}

  list(userId: string, status: string, documentId: string | null): Promise<Conversation[]> {
    return this.repo.list(userId, status, documentId);
  }

  startDraft(input: DraftInput): Promise<Conversation> {
    return this.repo.createDraft(input);
  }

  get(userId: string, id: string): Promise<ConversationWithMessages> {
    return this.repo.get(userId, id);
  }

  messages(userId: string, id: string): Promise<Message[]> {
    return this.repo.messages(userId, id);
  }

  activeMessages(userId: string, id: string): Promise<Message[]> {
    return this.repo.activeMessages(userId, id);
  }

  rename(userId: string, id: string, name: string): Promise<Conversation> {
    return this.repo.rename(userId, id, name);
  }

  switchProvider(
    userId: string,
    id: string,
    provider: string | null,
    model: string | null,
  ): Promise<Conversation> {
    return this.repo.switchProvider(userId, id, provider, model);
  }

  delete(userId: string, id: string): Promise<void> {
    return this.repo.delete(userId, id);
  }

  markSent(userId: string, id: string, firstMessage: string): Promise<Conversation> {
    return this.repo.markSent(userId, id, firstMessage);
  }

  appendMessage(
    userId: string,
    conversationId: string,
    role: 'user' | 'assistant',
    content: string,
  ): Promise<Message> {
    return this.repo.appendMessage(userId, conversationId, role, content);
  }

  appendImageMessage(
    userId: string,
    conversationId: string,
    content: string,
    imageId: string,
  ): Promise<Message> {
    return this.repo.appendImageMessage(userId, conversationId, content, imageId);
  }

  /** Folds the active turns into a summary. */
  compact(userId: string, conversationId: string, summary: string): Promise<Message> {
    return this.repo.summarise(userId, conversationId, summary);
  }
}
