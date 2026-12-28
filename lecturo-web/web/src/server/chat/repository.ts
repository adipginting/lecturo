import type { Conversation, ConversationWithMessages, DraftInput, Message } from './types';

/** Persistence port for conversations and messages. */
export interface ChatRepository {
  list(userId: string, status: string, documentId: string | null): Promise<Conversation[]>;
  createDraft(input: DraftInput): Promise<Conversation>;
  get(userId: string, id: string): Promise<ConversationWithMessages>;
  messages(userId: string, conversationId: string): Promise<Message[]>;
  activeMessages(userId: string, conversationId: string): Promise<Message[]>;
  rename(userId: string, id: string, name: string): Promise<Conversation>;
  switchProvider(
    userId: string,
    id: string,
    provider: string | null,
    model: string | null,
  ): Promise<Conversation>;
  delete(userId: string, id: string): Promise<void>;
  markSent(userId: string, id: string, firstMessage: string): Promise<Conversation>;
  appendMessage(
    userId: string,
    conversationId: string,
    role: 'user' | 'assistant',
    content: string,
  ): Promise<Message>;
  appendImageMessage(
    userId: string,
    conversationId: string,
    content: string,
    imageId: string,
  ): Promise<Message>;
  summarise(userId: string, conversationId: string, summary: string): Promise<Message>;
}
