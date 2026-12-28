import { EmptyPromptError } from './errors';
import type { PromptRecord, PromptRepository } from './repository';

export interface PromptDraft {
  readonly title: string;
  readonly body: string;
}

/**
 * Validates and constructs a Prompt: blank title or
 * body is refused; otherwise the original (untrimmed) values are kept.
 */
export function newPrompt(title: string, body: string): PromptDraft {
  if (title.trim() === '' || body.trim() === '') throw new EmptyPromptError();
  return { title, body };
}

/** Prompt use cases. */
export class PromptService {
  constructor(private readonly repo: PromptRepository) {}

  /** Returns the user's prompts, oldest first. */
  list(userId: string): Promise<PromptRecord[]> {
    return this.repo.list(userId);
  }

  /** Returns one stored prompt. */
  get(userId: string, id: string): Promise<PromptRecord> {
    return this.repo.get(userId, id);
  }

  /** Validates a new prompt and stores it, refusing past the cap. */
  async create(userId: string, title: string, body: string): Promise<PromptRecord> {
    const draft = newPrompt(title, body);
    return this.repo.create(userId, draft.title, draft.body);
  }

  /** Applies the given fields, leaving omitted ones as they were. */
  update(
    userId: string,
    id: string,
    title: string | null,
    body: string | null,
  ): Promise<PromptRecord> {
    return this.repo.update(userId, id, title, body);
  }

  /** Removes a prompt. */
  delete(userId: string, id: string): Promise<void> {
    return this.repo.delete(userId, id);
  }
}
