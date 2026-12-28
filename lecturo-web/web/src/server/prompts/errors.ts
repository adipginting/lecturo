/** A prompt does not exist for this user. */
export class PromptNotFoundError extends Error {
  constructor() {
    super('reading: prompt not found');
    this.name = 'PromptNotFoundError';
  }
}

/** The user already keeps MaxPrompts templates. */
export class PromptCapReachedError extends Error {
  constructor() {
    super('reading: prompt cap reached');
    this.name = 'PromptCapReachedError';
  }
}

/** A prompt title or body is blank after trimming. */
export class EmptyPromptError extends Error {
  constructor() {
    super('reading: value is empty');
    this.name = 'EmptyPromptError';
  }
}
