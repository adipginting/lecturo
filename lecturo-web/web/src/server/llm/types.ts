/**
 * Types shared by the streaming chat clients.
 */

/** One turn sent to a model. A "summary" role is mapped to assistant per provider. */
export interface LlmMessage {
  readonly role: string;
  readonly content: string;
}

/** An image attached to the latest user turn (a screenshot crop). */
export interface ImagePart {
  readonly mediaType: string;
  readonly data: Uint8Array;
}

/** A normalised completion request. */
export interface LlmRequest {
  readonly provider: string;
  readonly baseUrl: string;
  readonly apiKey: string;
  readonly model: string;
  readonly system?: string;
  readonly messages?: readonly LlmMessage[];
  readonly maxTokens?: number;
  /** Images ride on the latest user turn (vision providers only). */
  readonly images?: readonly ImagePart[];
  /** Caller-owned cancellation signal (the route's request signal or a timeout). */
  readonly signal?: AbortSignal;
}

/** What the provider reported for the call (may be zero). */
export interface Usage {
  promptTokens: number;
  completionTokens: number;
}

export type OnDelta = (text: string) => void | Promise<void>;

/** Streams a completion, invoking onDelta for each text fragment. */
export interface LlmClient {
  stream(request: LlmRequest, onDelta: OnDelta): Promise<Usage>;
}
