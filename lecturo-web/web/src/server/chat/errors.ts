/** Errors the chat engine and repository raise for routes to map. */

export class ChatNotFoundError extends Error {
  constructor() {
    super('chat: not found');
    this.name = 'ChatNotFoundError';
  }
}

export type ChatPersistenceOperation =
  'start_draft' | 'load_conversation' | 'load_messages' | 'save_message' | 'save_reply' | 'compact';

export class ChatPersistenceError extends Error {
  readonly operation: ChatPersistenceOperation;

  constructor(operation: ChatPersistenceOperation, cause?: unknown) {
    super(`chat: ${operation}`, cause === undefined ? undefined : { cause });
    this.name = 'ChatPersistenceError';
    this.operation = operation;
  }
}

/** No earlier exchange is available to fold into a summary. */
export class NothingToCompactError extends Error {
  constructor() {
    super('nothing to compact yet');
    this.name = 'NothingToCompactError';
  }
}

/** The selected model's vision capability excludes the attached crop. */
export class VisionUnsupportedError extends Error {
  constructor() {
    super('the selected model cannot read images');
    this.name = 'VisionUnsupportedError';
  }
}

/** Neither an excerpt nor a crop was supplied. */
export class EmptyExcerptError extends Error {
  constructor() {
    super('an excerpt or a crop is needed');
    this.name = 'EmptyExcerptError';
  }
}

/** Loading the selected provider's settings failed while defaulting a draft. */
export class ProviderSettingsLoadError extends Error {
  constructor(cause?: unknown) {
    super('could not load provider settings', cause === undefined ? undefined : { cause });
    this.name = 'ProviderSettingsLoadError';
  }
}
