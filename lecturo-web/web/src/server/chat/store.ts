import type { Pool, PoolClient } from 'pg';
import { UNTITLED } from '../../domain/conversation-title';
import { ChatNotFoundError } from './errors';
import type { ChatRepository } from './repository';
import { isDraft, renameConversation, sendConversation } from './rules';
import type { Conversation, ConversationWithMessages, DraftInput, Message } from './types';

const CONVERSATION_COLUMNS = `id::text, title, provider, excerpt, context_image_id::text,
  document_id::text, doc_title, locator, prompt_id::text,
  sent_at, created_at, updated_at`;

const MESSAGE_COLUMNS = `id::text, conversation_id::text, role, content, image_id::text,
  is_summary, superseded, created_at`;

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function toDate(value: unknown): Date {
  if (value instanceof Date) return value;
  if (typeof value === 'string' || typeof value === 'number') return new Date(value);
  return new Date(0);
}

function stringOrNull(value: unknown): string | null {
  if (value === null || value === undefined) return null;
  return typeof value === 'string' ? value : String(value);
}

function scanConversation(row: Record<string, unknown>): Conversation {
  const excerpt = row['excerpt'];
  return {
    id: String(row['id']),
    title: String(row['title']),
    provider: String(row['provider']),
    excerpt: {
      text: typeof excerpt === 'string' && excerpt !== '' ? excerpt : null,
      imageId: stringOrNull(row['context_image_id']),
    },
    documentId: stringOrNull(row['document_id']),
    documentTitle: stringOrNull(row['doc_title']),
    documentLocator: stringOrNull(row['locator']),
    promptId: stringOrNull(row['prompt_id']),
    sentAt: row['sent_at'] == null ? null : toDate(row['sent_at']),
    createdAt: toDate(row['created_at']),
    updatedAt: toDate(row['updated_at']),
  };
}

function scanMessage(row: Record<string, unknown>): Message {
  const role = row['role'];
  if (role !== 'user' && role !== 'assistant') {
    throw new Error(`chat: unexpected message role ${String(role)}`);
  }
  return {
    id: String(row['id']),
    conversationId: String(row['conversation_id']),
    role,
    content: String(row['content']),
    imageId: stringOrNull(row['image_id']),
    isSummary: row['is_summary'] === true,
    superseded: row['superseded'] === true,
    createdAt: toDate(row['created_at']),
  };
}

function nullIfEmpty(value: string): string | null {
  return value === '' ? null : value;
}

/**
 * Postgres persistence for conversations and messages. Every query is scoped
 * by `user_id`.
 */
export class PostgresChatRepository implements ChatRepository {
  constructor(private readonly pool: Pool) {}

  async list(userId: string, status: string, documentId: string | null): Promise<Conversation[]> {
    let result;
    try {
      result = await this.pool.query(
        `select ${CONVERSATION_COLUMNS}
         from conversations
         where user_id = $1
           and ($2::uuid is null or document_id = $2::uuid)
           and ($3::text is null
                or ($3 = 'draft' and sent_at is null)
                or ($3 = 'sent' and sent_at is not null))
         order by updated_at desc`,
        [userId, documentId, nullIfEmpty(status)],
      );
    } catch (error) {
      throw new Error(`chat: list: ${errorMessage(error)}`, { cause: error });
    }
    return result.rows.map((row) => scanConversation(row as Record<string, unknown>));
  }

  async createDraft(input: DraftInput): Promise<Conversation> {
    let result;
    try {
      result = await this.pool.query(
        `insert into conversations
           (user_id, document_id, title, excerpt, locator, context_image_id,
            provider, doc_title, sent_at, created_at, updated_at)
         values ($1, $2, $3, $4, $5, $6, $7, $8, null, now(), now())
         returning ${CONVERSATION_COLUMNS}`,
        [
          input.userId,
          input.documentId,
          UNTITLED,
          input.excerpt.text ?? '',
          input.documentLocator,
          input.excerpt.imageId,
          input.provider,
          input.documentTitle,
        ],
      );
    } catch (error) {
      throw new Error(`chat: create draft: ${errorMessage(error)}`, { cause: error });
    }
    const row = result.rows[0];
    if (!row) throw new Error('chat: create draft: no row returned');
    return scanConversation(row as Record<string, unknown>);
  }

  async get(userId: string, id: string): Promise<ConversationWithMessages> {
    let result;
    try {
      result = await this.pool.query(
        `select ${CONVERSATION_COLUMNS}
         from conversations where user_id = $1 and id = $2`,
        [userId, id],
      );
    } catch (error) {
      throw new Error(`chat: get: ${errorMessage(error)}`, { cause: error });
    }
    const row = result.rows[0];
    if (!row) throw new ChatNotFoundError();
    const conversation = scanConversation(row as Record<string, unknown>);
    const messages = await this.messages(userId, id);
    return { conversation, messages };
  }

  async messages(userId: string, conversationId: string): Promise<Message[]> {
    let result;
    try {
      result = await this.pool.query(
        `select ${MESSAGE_COLUMNS}
         from messages
         where user_id = $1 and conversation_id = $2
         order by created_at`,
        [userId, conversationId],
      );
    } catch (error) {
      throw new Error(`chat: messages: ${errorMessage(error)}`, { cause: error });
    }
    return result.rows.map((row) => scanMessage(row as Record<string, unknown>));
  }

  async activeMessages(userId: string, conversationId: string): Promise<Message[]> {
    const all = await this.messages(userId, conversationId);
    return all.filter((message) => !message.superseded);
  }

  async rename(userId: string, id: string, name: string): Promise<Conversation> {
    let result;
    try {
      result = await this.pool.query(
        `select ${CONVERSATION_COLUMNS}
         from conversations where user_id = $1 and id = $2`,
        [userId, id],
      );
    } catch (error) {
      throw new Error(`chat: rename: ${errorMessage(error)}`, { cause: error });
    }
    const row = result.rows[0];
    if (!row) throw new ChatNotFoundError();
    const current = scanConversation(row as Record<string, unknown>);
    const renamed = renameConversation(current, name);
    let updated;
    try {
      updated = await this.pool.query(
        `update conversations set title = $3, updated_at = now()
         where user_id = $1 and id = $2`,
        [userId, id, renamed.title],
      );
    } catch (error) {
      throw new Error(`chat: rename: ${errorMessage(error)}`, { cause: error });
    }
    if ((updated.rowCount ?? 0) === 0) throw new ChatNotFoundError();
    return { ...renamed, updatedAt: new Date() };
  }

  async switchProvider(
    userId: string,
    id: string,
    provider: string | null,
    model: string | null,
  ): Promise<Conversation> {
    let result;
    try {
      result = await this.pool.query(
        `update conversations
         set provider = coalesce($3::text, provider),
             model = coalesce($4::text, model),
             updated_at = now()
         where user_id = $1 and id = $2
         returning ${CONVERSATION_COLUMNS}`,
        [userId, id, provider, model],
      );
    } catch (error) {
      throw new Error(`chat: provider: ${errorMessage(error)}`, { cause: error });
    }
    const row = result.rows[0];
    if (!row) throw new ChatNotFoundError();
    return scanConversation(row as Record<string, unknown>);
  }

  async markSent(userId: string, id: string, firstMessage: string): Promise<Conversation> {
    let result;
    try {
      result = await this.pool.query(
        `select ${CONVERSATION_COLUMNS}
         from conversations where user_id = $1 and id = $2`,
        [userId, id],
      );
    } catch (error) {
      throw new Error(`chat: mark sent: ${errorMessage(error)}`, { cause: error });
    }
    const row = result.rows[0];
    if (!row) throw new ChatNotFoundError();
    const current = scanConversation(row as Record<string, unknown>);
    if (!isDraft(current)) return current;

    const sent = sendConversation(current, firstMessage, new Date());
    try {
      await this.pool.query(
        `update conversations set title = $3, sent_at = $4, updated_at = now()
         where user_id = $1 and id = $2`,
        [userId, id, sent.title, sent.sentAt],
      );
    } catch (error) {
      throw new Error(`chat: mark sent: ${errorMessage(error)}`, { cause: error });
    }
    return { ...sent, updatedAt: new Date() };
  }

  async delete(userId: string, id: string): Promise<void> {
    let result;
    try {
      result = await this.pool.query('delete from conversations where user_id = $1 and id = $2', [
        userId,
        id,
      ]);
    } catch (error) {
      throw new Error(`chat: delete: ${errorMessage(error)}`, { cause: error });
    }
    if ((result.rowCount ?? 0) === 0) throw new ChatNotFoundError();
  }

  async appendMessage(
    userId: string,
    conversationId: string,
    role: 'user' | 'assistant',
    content: string,
  ): Promise<Message> {
    try {
      return await this.transaction(async (client) => {
        const inserted = await client.query(
          `insert into messages (user_id, conversation_id, role, content)
           values ($1, $2, $3, $4)
           returning ${MESSAGE_COLUMNS}`,
          [userId, conversationId, role, content],
        );
        const row = inserted.rows[0];
        if (!row) throw new Error('no row returned');
        const message = scanMessage(row as Record<string, unknown>);
        await client.query(
          `update conversations set updated_at = now()
           where user_id = $1 and id = $2`,
          [userId, conversationId],
        );
        return message;
      });
    } catch (error) {
      throw new Error(`chat: append: ${errorMessage(error)}`, { cause: error });
    }
  }

  async appendImageMessage(
    userId: string,
    conversationId: string,
    content: string,
    imageId: string,
  ): Promise<Message> {
    try {
      return await this.transaction(async (client) => {
        const inserted = await client.query(
          `insert into messages (user_id, conversation_id, role, content, image_id)
           values ($1, $2, 'user', $3, $4)
           returning ${MESSAGE_COLUMNS}`,
          [userId, conversationId, content, imageId],
        );
        const row = inserted.rows[0];
        if (!row) throw new Error('no row returned');
        const message = scanMessage(row as Record<string, unknown>);
        await client.query(
          `update conversations set updated_at = now()
           where user_id = $1 and id = $2`,
          [userId, conversationId],
        );
        return message;
      });
    } catch (error) {
      throw new Error(`chat: append image: ${errorMessage(error)}`, { cause: error });
    }
  }

  async summarise(userId: string, conversationId: string, summary: string): Promise<Message> {
    try {
      return await this.transaction(async (client) => {
        await client.query(
          `update messages set superseded = true
           where user_id = $1 and conversation_id = $2
             and not superseded and not is_summary`,
          [userId, conversationId],
        );
        const inserted = await client.query(
          `insert into messages (user_id, conversation_id, role, content, is_summary)
           values ($1, $2, 'assistant', $3, true)
           returning ${MESSAGE_COLUMNS}`,
          [userId, conversationId, summary],
        );
        const row = inserted.rows[0];
        if (!row) throw new Error('no row returned');
        const message = scanMessage(row as Record<string, unknown>);
        await client.query(
          `update conversations set updated_at = now()
           where user_id = $1 and id = $2`,
          [userId, conversationId],
        );
        return message;
      });
    } catch (error) {
      throw new Error(`chat: summarise: ${errorMessage(error)}`, { cause: error });
    }
  }

  private async transaction<T>(run: (client: PoolClient) => Promise<T>): Promise<T> {
    let client: PoolClient;
    try {
      client = await this.pool.connect();
    } catch (error) {
      throw new Error(`begin: ${errorMessage(error)}`, { cause: error });
    }
    try {
      await client.query('begin');
      const result = await run(client);
      await client.query('commit');
      return result;
    } catch (error) {
      try {
        await client.query('rollback');
      } catch {
        /* keep the original failure */
      }
      throw error;
    } finally {
      client.release();
    }
  }
}
