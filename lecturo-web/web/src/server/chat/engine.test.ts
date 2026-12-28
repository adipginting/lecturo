// @vitest-environment node
import { describe, expect, it, vi } from 'vitest';
import { LlmUnsupportedProviderError } from '../llm/errors';
import type { OnDelta, LlmClient, LlmRequest, Usage } from '../llm/types';
import { ProviderError } from '../provider/errors';
import { lookupProvider } from '../provider/catalog';
import type { ProviderSettings } from '../provider/catalog';
import {
  ChatEngine,
  HELP_SYSTEM_PROMPT,
  IMAGE_EXCERPT_PROMPT,
  MATH_SYSTEM_PROMPT,
  SUMMARISE_INSTRUCTION,
  SUMMARISE_SYSTEM,
  type ChatEngineDeps,
} from './engine';
import {
  ChatNotFoundError,
  ChatPersistenceError,
  EmptyExcerptError,
  NothingToCompactError,
  ProviderSettingsLoadError,
  VisionUnsupportedError,
} from './errors';
import { ChatService } from './service';
import { MemoryChatRepository } from './test-support';
import type { ImageSource, LoadedImage } from './resources';

const USER = 'user-1';
const ZERO_USAGE: Usage = { promptTokens: 0, completionTokens: 0 };

/** Provider access backed by mutable maps; throws the domain errors. */
class FakeProviderAccess {
  selected = 'deepseek';
  getError: Error | null = null;
  readonly credentialsByProvider = new Map<
    string,
    { baseUrl?: string; model?: string; apiKey?: string }
  >();
  readonly overrides = new Map<string, boolean>();
  readonly overrideRequests: string[] = [];

  configure(
    providerId: string,
    values: { baseUrl?: string; model?: string; apiKey?: string },
  ): void {
    this.credentialsByProvider.set(providerId, values);
  }

  async get(_userId: string): Promise<ProviderSettings> {
    if (this.getError) throw this.getError;
    return {
      provider: this.selected,
      baseUrl: '',
      model: '',
      hasKey: false,
      modelSupportsImages: false,
      destination: '',
      providers: [],
    };
  }

  async credentials(
    _userId: string,
    providerId: string,
  ): Promise<{ baseUrl: string; model: string; apiKey: string }> {
    const info = lookupProvider(providerId);
    if (!info) throw new ProviderError('unknown_provider');
    const stored = this.credentialsByProvider.get(providerId);
    const apiKey = stored?.apiKey ?? '';
    if (info.requiresKey && apiKey === '') throw new ProviderError('no_key');
    return {
      baseUrl:
        stored?.baseUrl ??
        (providerId === 'lecturo' ? 'https://relay.test' : (info.defaultBaseUrl ?? '')),
      model: stored?.model ?? '',
      apiKey,
    };
  }

  async visionOverride(_userId: string, key: string): Promise<boolean | null> {
    this.overrideRequests.push(key);
    const value = this.overrides.get(key);
    return value === undefined ? null : value;
  }
}

class FakeLlm implements LlmClient {
  readonly requests: LlmRequest[] = [];

  constructor(
    private readonly handler: (request: LlmRequest, onDelta: OnDelta) => Usage | Promise<Usage>,
  ) {}

  async stream(request: LlmRequest, onDelta: OnDelta): Promise<Usage> {
    this.requests.push({
      ...request,
      ...(request.messages
        ? { messages: request.messages.map((message) => ({ ...message })) }
        : {}),
      ...(request.images ? { images: request.images.map((image) => ({ ...image })) } : {}),
    });
    return this.handler(request, onDelta);
  }
}

/** Replies with one text fragment. */
function replying(text: string): FakeLlm {
  return new FakeLlm(async (_request, onDelta) => {
    await onDelta(text);
    return ZERO_USAGE;
  });
}

/** Replies with different text for summarise requests vs. normal turns. */
function summarising(summary: string, answer: string): FakeLlm {
  return new FakeLlm(async (request, onDelta) => {
    await onDelta(request.system === SUMMARISE_SYSTEM ? summary : answer);
    return ZERO_USAGE;
  });
}

function makeEngine(
  repo: MemoryChatRepository,
  provider: FakeProviderAccess,
  llm: LlmClient | ((providerId: string) => LlmClient),
  extras: Partial<ChatEngineDeps> = {},
): ChatEngine {
  const clientFor = typeof llm === 'function' ? llm : () => llm;
  return new ChatEngine({
    chat: new ChatService(repo),
    provider,
    llmClientFor: clientFor,
    logger: { error: () => undefined },
    ...extras,
  });
}

async function seed(
  repo: MemoryChatRepository,
  overrides: Partial<{
    provider: string;
    excerpt: { text: string | null; imageId: string | null };
    documentId: string | null;
    documentTitle: string | null;
    documentLocator: string | null;
    promptId: string | null;
  }> = {},
) {
  return repo.createDraft({
    userId: USER,
    provider: overrides.provider ?? 'deepseek',
    excerpt: overrides.excerpt ?? { text: 'A passage.', imageId: null },
    documentId: overrides.documentId ?? null,
    documentTitle: overrides.documentTitle ?? null,
    documentLocator: overrides.documentLocator ?? null,
    promptId: overrides.promptId ?? null,
  });
}

describe('ChatEngine.startDraft', () => {
  it('defaults the provider from settings, trims the excerpt and copies the document trace', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.selected = 'openai';
    const docs = {
      getTrace: vi.fn(async () => ({ title: 'Meditations', locator: '12' })),
    };
    const engine = makeEngine(repo, provider, replying('x'), { documents: docs });

    const draft = await engine.startDraft({
      userId: USER,
      provider: '',
      excerpt: '  Throw away thy books.  ',
      documentId: 'doc-1',
      locator: null,
      promptId: 'prompt-1',
      model: 'ignored',
    });
    expect(draft).toMatchObject({
      provider: 'openai',
      title: 'New conversation',
      sentAt: null,
      excerpt: { text: 'Throw away thy books.', imageId: null },
      documentId: 'doc-1',
      documentTitle: 'Meditations',
      documentLocator: '12',
      promptId: null,
    });
    expect(docs.getTrace).toHaveBeenCalledWith(USER, 'doc-1');
  });

  it('lets an explicit locator override the document trace and allows crop-only drafts', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    const docs = {
      getTrace: vi.fn(async () => ({ title: 'Meditations', locator: '12' })),
    };
    const engine = makeEngine(repo, provider, replying('x'), { documents: docs });

    const withLocator = await engine.startDraft({
      userId: USER,
      provider: 'deepseek',
      excerpt: 'A passage.',
      documentId: 'doc-1',
      locator: '99',
    });
    expect(withLocator.documentLocator).toBe('99');

    const cropOnly = await engine.startDraft({
      userId: USER,
      provider: 'deepseek',
      excerpt: '   ',
      imageId: 'img-1',
    });
    expect(cropOnly.excerpt).toEqual({ text: null, imageId: 'img-1' });
  });

  it('rejects an empty excerpt and unknown providers', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    const engine = makeEngine(repo, provider, replying('x'));

    await expect(
      engine.startDraft({ userId: USER, provider: 'deepseek', excerpt: '   ' }),
    ).rejects.toBeInstanceOf(EmptyExcerptError);
    await expect(
      engine.startDraft({ userId: USER, provider: 'nope', excerpt: 'hi' }),
    ).rejects.toMatchObject({ name: 'ProviderError', code: 'unknown_provider' });
  });

  it('maps settings and persistence failures while ignoring document lookup failures', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.getError = new Error('db down');
    const engine = makeEngine(repo, provider, replying('x'));
    await expect(
      engine.startDraft({ userId: USER, provider: '', excerpt: 'hi' }),
    ).rejects.toBeInstanceOf(ProviderSettingsLoadError);

    const failingRepo = new MemoryChatRepository();
    vi.spyOn(failingRepo, 'createDraft').mockRejectedValue(new Error('insert failed'));
    const engine2 = makeEngine(failingRepo, new FakeProviderAccess(), replying('x'), {
      documents: {
        getTrace: vi.fn(async () => {
          throw new Error('no doc');
        }),
      },
    });
    await expect(
      engine2.startDraft({
        userId: USER,
        provider: 'deepseek',
        excerpt: 'hi',
        documentId: 'missing',
      }),
    ).rejects.toMatchObject({ name: 'ChatPersistenceError', operation: 'start_draft' });
  });
});

describe('ChatEngine message turns', () => {
  it('persists the user turn before the call, appends the reply and marks a draft sent once', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('deepseek', {
      baseUrl: 'http://upstream.test',
      model: 'deepseek-chat',
      apiKey: 'sk-test',
    });
    let activeAtCall: string[] = [];
    let systemAtCall = '';
    const conversation = await seed(repo);
    const llm = new FakeLlm(async (request, onDelta) => {
      const active = await repo.activeMessages(USER, conversation.id);
      activeAtCall = active.map((message) => `${message.role}:${message.content}`);
      systemAtCall = request.system ?? '';
      await onDelta('Hello');
      return ZERO_USAGE;
    });
    const engine = makeEngine(repo, provider, llm);

    const first = await engine.beginMessage(USER, conversation.id, 'Why throw away the books?');
    // The draft is still a draft until the reply lands.
    expect((await repo.get(USER, conversation.id)).conversation.sentAt).toBeNull();
    expect((await repo.get(USER, conversation.id)).conversation.title).toBe('New conversation');
    expect(activeAtCall).toEqual([]);

    const assistant = await engine.completeTurn(first);
    expect(assistant).toMatchObject({ role: 'assistant', content: 'Hello', isSummary: false });
    expect(activeAtCall).toEqual(['user:Why throw away the books?']);
    expect(systemAtCall).toContain(HELP_SYSTEM_PROMPT);
    expect(systemAtCall).toContain(MATH_SYSTEM_PROMPT);
    expect(systemAtCall).toContain('Passage:\nA passage.');

    const { conversation: after, messages } = await repo.get(USER, conversation.id);
    expect(after.sentAt).not.toBeNull();
    expect(after.title).toBe('Why throw away the books?');
    expect(messages.map((message) => `${message.role}:${message.content}`)).toEqual([
      'user:Why throw away the books?',
      'assistant:Hello',
    ]);

    const request = llm.requests[0]!;
    expect(request).toMatchObject({
      provider: 'deepseek',
      baseUrl: 'http://upstream.test',
      apiKey: 'sk-test',
      model: 'deepseek-chat',
      maxTokens: 1024,
    });
    expect(request.messages).toEqual([{ role: 'user', content: 'Why throw away the books?' }]);

    // A second exchange does not rename the conversation.
    const second = await engine.beginMessage(USER, conversation.id, 'How do I practise it?');
    await engine.completeTurn(second);
    expect((await repo.get(USER, conversation.id)).conversation.title).toBe(
      'Why throw away the books?',
    );
    expect(llm.requests[1]?.messages).toEqual([
      { role: 'user', content: 'Why throw away the books?' },
      { role: 'assistant', content: 'Hello' },
      { role: 'user', content: 'How do I practise it?' },
    ]);
  });

  it('refuses a provider without a key before persisting the user turn', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    const engine = makeEngine(repo, provider, replying('x'));
    const conversation = await seed(repo);

    await expect(engine.beginMessage(USER, conversation.id, 'hello')).rejects.toMatchObject({
      code: 'no_key',
    });
    expect(await repo.messages(USER, conversation.id)).toEqual([]);
  });

  it('rejects unsupported providers and missing conversations', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('copilot', { baseUrl: 'x', model: 'm', apiKey: 'k' });
    const engine = makeEngine(repo, provider, () => {
      throw new LlmUnsupportedProviderError('copilot');
    });
    const conversation = await seed(repo, { provider: 'copilot' });
    await expect(engine.beginMessage(USER, conversation.id, 'hello')).rejects.toBeInstanceOf(
      LlmUnsupportedProviderError,
    );
    await expect(engine.beginMessage(USER, 'missing', 'hello')).rejects.toBeInstanceOf(
      ChatNotFoundError,
    );
  });

  it('keeps the user turn and does not append a reply when the provider fails mid-stream', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('deepseek', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const conversation = await seed(repo);
    const llm = new FakeLlm(async (_request, onDelta) => {
      await onDelta('partial');
      throw new Error('llm: provider error: 500 Internal Server Error: boom');
    });
    const engine = makeEngine(repo, provider, llm);
    const turn = await engine.beginMessage(USER, conversation.id, 'hello');
    const deltas: string[] = [];
    await expect(
      engine.completeTurn(turn, {
        onDelta: (text) => {
          deltas.push(text);
        },
      }),
    ).rejects.toThrow('llm: provider error: 500 Internal Server Error: boom');
    expect(deltas).toEqual(['partial']);
    expect((await repo.messages(USER, conversation.id)).map((message) => message.role)).toEqual([
      'user',
    ]);
    // The draft did not become a conversation because no reply landed.
    expect((await repo.get(USER, conversation.id)).conversation.sentAt).toBeNull();
  });

  it('streams deltas through onDelta and persists the concatenated reply', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const conversation = await seed(repo, { provider: 'openai' });
    const llm = new FakeLlm(async (_request, onDelta) => {
      for (const piece of ['Hel', 'lo, ', 'world']) await onDelta(piece);
      return ZERO_USAGE;
    });
    const engine = makeEngine(repo, provider, llm);
    const turn = await engine.beginMessage(USER, conversation.id, 'Tell me');
    const deltas: string[] = [];
    const message = await engine.completeTurn(turn, {
      onDelta: (text) => {
        deltas.push(text);
      },
    });
    expect(deltas).toEqual(['Hel', 'lo, ', 'world']);
    expect(message.content).toBe('Hello, world');
    expect((await repo.get(USER, conversation.id)).conversation.title).toBe('Tell me');
  });

  it('maps an assistant-save failure to a save_reply persistence error', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const conversation = await seed(repo, { provider: 'openai' });
    const engine = makeEngine(repo, provider, replying('answer'));
    const turn = await engine.beginMessage(USER, conversation.id, 'hello');
    const original = repo.appendMessage.bind(repo);
    vi.spyOn(repo, 'appendMessage').mockImplementation(async (...args) => {
      if (args[2] === 'assistant') throw new Error('insert failed');
      return original(...args);
    });
    await expect(engine.completeTurn(turn)).rejects.toMatchObject({
      name: 'ChatPersistenceError',
      operation: 'save_reply',
    });
  });
});

describe('ChatEngine vision and system prompt', () => {
  function makeImageSource(): ImageSource & { load: ReturnType<typeof vi.fn> } {
    return {
      load: vi.fn(async (): Promise<LoadedImage> => ({
        data: Buffer.from('PNGDATA'),
        mediaType: 'image/png',
      })),
    };
  }

  it('attaches an image-only message to the latest user turn when the model sees images', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-4o', apiKey: 'k' });
    const conversation = await seed(repo, {
      provider: 'openai',
      excerpt: { text: null, imageId: 'img-excerpt' },
    });
    const llm = replying('I see it');
    const image = makeImageSource();
    const engine = makeEngine(repo, provider, llm, { images: image });

    const turn = await engine.beginMessage(USER, conversation.id, 'What is this?', 'img-turn');
    await engine.completeTurn(turn);

    const { messages } = await repo.get(USER, conversation.id);
    expect(messages[0]).toMatchObject({
      role: 'user',
      imageId: 'img-turn',
      content: 'What is this?',
    });
    // The latest turn's crop replaces the conversation's excerpt crop.
    expect(llm.requests[0]?.images).toEqual([
      { mediaType: 'image/png', data: Buffer.from('PNGDATA') },
    ]);
    expect(image.load).toHaveBeenCalledWith(USER, 'img-turn');
    expect(llm.requests[0]?.system).not.toContain('Passage:');
    expect(llm.requests[0]?.system).toContain(IMAGE_EXCERPT_PROMPT);
  });

  it('attaches the conversation excerpt crop when no turn image is supplied', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-4o', apiKey: 'k' });
    const conversation = await seed(repo, {
      provider: 'openai',
      excerpt: { text: null, imageId: 'img-excerpt' },
    });
    const llm = replying('I see it');
    const image = makeImageSource();
    const engine = makeEngine(repo, provider, llm, { images: image });
    const turn = await engine.beginMessage(USER, conversation.id, 'What is this?');
    await engine.completeTurn(turn);
    expect(image.load).toHaveBeenCalledWith(USER, 'img-excerpt');
    expect(llm.requests[0]?.images).toEqual([
      { mediaType: 'image/png', data: Buffer.from('PNGDATA') },
    ]);
  });

  it('refuses images for a text-only model and for a false override', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('deepseek', { baseUrl: 'http://u', model: 'deepseek-chat', apiKey: 'k' });
    const textOnly = await seed(repo, {
      provider: 'deepseek',
      excerpt: { text: null, imageId: 'img-1' },
    });
    const image = makeImageSource();
    const engine = makeEngine(repo, provider, replying('x'), { images: image });
    const before = image.load.mock.calls.length;
    await expect(engine.beginMessage(USER, textOnly.id, 'What is this?')).rejects.toBeInstanceOf(
      VisionUnsupportedError,
    );
    expect(image.load.mock.calls.length).toBe(before);
    expect(await repo.messages(USER, textOnly.id)).toEqual([]);

    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-3.5-turbo', apiKey: 'k' });
    provider.overrides.set('openai/gpt-3.5-turbo', false);
    const overridden = await seed(repo, {
      provider: 'openai',
      excerpt: { text: null, imageId: 'img-2' },
    });
    await expect(engine.beginMessage(USER, overridden.id, 'What is this?')).rejects.toBeInstanceOf(
      VisionUnsupportedError,
    );
    expect(provider.overrideRequests).toContain('openai/gpt-3.5-turbo');
  });

  it('allows images for a text-only model with a true override', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-3.5-turbo', apiKey: 'k' });
    provider.overrides.set('openai/gpt-3.5-turbo', true);
    const conversation = await seed(repo, {
      provider: 'openai',
      excerpt: { text: null, imageId: 'img-3' },
    });
    const llm = replying('I see it');
    const image = makeImageSource();
    const engine = makeEngine(repo, provider, llm, { images: image });
    const turn = await engine.beginMessage(USER, conversation.id, 'Explain');
    await engine.completeTurn(turn);
    expect(llm.requests[0]?.images).toHaveLength(1);
  });

  it('puts the first status word of the crop in the system prompt for prompts', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-4o', apiKey: 'k' });
    const conversation = await seed(repo, {
      provider: 'openai',
      excerpt: { text: null, imageId: 'img-1' },
      promptId: 'prompt-1',
    });
    repo.assignPrompt(USER, conversation.id, 'prompt-1');
    const llm = replying('ok');
    const prompts = {
      getBody: vi.fn(async () => '  Be Socratic.  '),
    };
    const image = makeImageSource();
    const engine = makeEngine(repo, provider, llm, { images: image, prompts });
    const turn = await engine.beginMessage(USER, conversation.id, 'Question');
    await engine.completeTurn(turn);
    const system = llm.requests[0]?.system ?? '';
    expect(system.startsWith('Be Socratic.\n\n')).toBe(true);
    expect(system).toContain(HELP_SYSTEM_PROMPT);
    expect(system).toContain(MATH_SYSTEM_PROMPT);
    expect(system).toContain(IMAGE_EXCERPT_PROMPT);
    expect(system).not.toContain('Passage:');
    expect(prompts.getBody).toHaveBeenCalledWith(USER, 'prompt-1');
  });

  it('ignores a missing prompt body and a prompt lookup failure', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-4o', apiKey: 'k' });
    const conversation = await seed(repo, {
      provider: 'openai',
      promptId: 'prompt-missing',
    });
    repo.assignPrompt(USER, conversation.id, 'prompt-missing');
    const llm = replying('ok');
    const engine = makeEngine(repo, provider, llm, {
      prompts: {
        getBody: vi.fn(async () => {
          throw new Error('db');
        }),
      },
    });
    const turn = await engine.beginMessage(USER, conversation.id, 'Question');
    await engine.completeTurn(turn);
    expect(llm.requests[0]?.system).toContain('Passage:\nA passage.');
  });
});

describe('ChatEngine automatic compaction', () => {
  it('compacts before the turn when the estimate crosses the model budget', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', {
      baseUrl: 'http://u',
      model: 'moonshot-v1-8k',
      apiKey: 'k',
    });
    const conversation = await seed(repo, { provider: 'openai' });
    const llm = summarising('SUMMARY', 'ANSWER');
    const engine = makeEngine(repo, provider, llm);
    const big = 'word '.repeat(8000); // ~40k chars, over the 3.4k budget

    const turn = await engine.beginMessage(USER, conversation.id, big);
    const llmRequestsAfterBegin = llm.requests.length;
    expect(llm.requests[0]).toMatchObject({
      system: SUMMARISE_SYSTEM,
      messages: [{ role: 'user', content: SUMMARISE_INSTRUCTION }],
    });
    expect(llmRequestsAfterBegin).toBe(1);
    const { messages } = await repo.get(USER, conversation.id);
    expect(messages).toHaveLength(2);
    expect(messages[0]).toMatchObject({
      role: 'assistant',
      content: 'SUMMARY',
      isSummary: true,
    });
    expect(messages[1]).toMatchObject({ role: 'user', content: big });

    const assistant = await engine.completeTurn(turn);
    expect(assistant.content).toBe('ANSWER');
    expect(llm.requests[1]?.system).toContain(HELP_SYSTEM_PROMPT);
    expect(llm.requests[1]?.messages).toEqual([
      { role: 'assistant', content: 'SUMMARY' },
      { role: 'user', content: big },
    ]);
  });

  it('does not compact when the estimate fits', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'gpt-4o', apiKey: 'k' });
    const conversation = await seed(repo, { provider: 'openai' });
    const llm = summarising('SUMMARY', 'ANSWER');
    const engine = makeEngine(repo, provider, llm);
    const turn = await engine.beginMessage(USER, conversation.id, 'A short question');
    expect(llm.requests).toHaveLength(0);
    await engine.completeTurn(turn);
    expect(llm.requests).toHaveLength(1);
    expect(llm.requests[0]?.system).toContain(HELP_SYSTEM_PROMPT);
    expect((await repo.messages(USER, conversation.id)).some((m) => m.isSummary)).toBe(false);
  });

  it('supersedes earlier exchanges and sends only the summary plus the new turn', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', {
      baseUrl: 'http://u',
      model: 'moonshot-v1-8k',
      apiKey: 'k',
    });
    const conversation = await seed(repo, { provider: 'openai' });
    await repo.appendMessage(USER, conversation.id, 'user', 'first question');
    await repo.appendMessage(USER, conversation.id, 'assistant', 'first answer');
    const llm = summarising('EARLIER SUMMARY', 'NEW ANSWER');
    const engine = makeEngine(repo, provider, llm);

    const turn = await engine.beginMessage(USER, conversation.id, 'word '.repeat(8000));
    await engine.completeTurn(turn);

    const messages = await repo.messages(USER, conversation.id);
    const summary = messages.find((message) => message.isSummary);
    expect(summary?.content).toBe('EARLIER SUMMARY');
    expect(messages.filter((message) => message.superseded)).toHaveLength(2);
    expect(llm.requests[0]?.messages).toEqual([
      { role: 'user', content: 'first question' },
      { role: 'assistant', content: 'first answer' },
      { role: 'user', content: SUMMARISE_INSTRUCTION },
    ]);
    expect(llm.requests[1]?.messages?.slice(0, 1)).toEqual([
      { role: 'assistant', content: 'EARLIER SUMMARY' },
    ]);
    expect(llm.requests[1]?.messages?.at(-1)?.role).toBe('user');
  });

  it('swallows a failed compaction and sends the turn anyway', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', {
      baseUrl: 'http://u',
      model: 'moonshot-v1-8k',
      apiKey: 'k',
    });
    const conversation = await seed(repo, { provider: 'openai' });
    const errors: unknown[] = [];
    const llm = new FakeLlm(async (request, onDelta) => {
      if (request.system === SUMMARISE_SYSTEM) throw new Error('summary failed');
      await onDelta('ANSWER');
      return ZERO_USAGE;
    });
    const engine = new ChatEngine({
      chat: new ChatService(repo),
      provider,
      llmClientFor: () => llm,
      logger: { error: (...args) => errors.push(args) },
    });
    const turn = await engine.beginMessage(USER, conversation.id, 'word '.repeat(8000));
    const assistant = await engine.completeTurn(turn);
    expect(assistant.content).toBe('ANSWER');
    expect((await repo.messages(USER, conversation.id)).some((m) => m.isSummary)).toBe(false);
    expect(errors.length).toBe(1);
  });

  it('swallows a failed summary store and still sends the original history', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', {
      baseUrl: 'http://u',
      model: 'moonshot-v1-8k',
      apiKey: 'k',
    });
    const conversation = await seed(repo, { provider: 'openai' });
    const llm = summarising('SUMMARY', 'ANSWER');
    const engine = makeEngine(repo, provider, llm);
    vi.spyOn(repo, 'summarise').mockRejectedValue(new Error('store failed'));
    const turn = await engine.beginMessage(USER, conversation.id, 'word '.repeat(8000));
    await engine.completeTurn(turn);
    expect(llm.requests[1]?.messages?.map((m) => m.role)).toEqual(['user']);
  });
});

describe('ChatEngine.compact', () => {
  it('requires at least one earlier exchange', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const engine = makeEngine(repo, provider, replying('x'));
    const conversation = await seed(repo, { provider: 'openai' });
    await expect(engine.compact(USER, conversation.id)).rejects.toBeInstanceOf(
      NothingToCompactError,
    );
    await repo.appendMessage(USER, conversation.id, 'user', 'only one');
    await expect(engine.compact(USER, conversation.id)).rejects.toBeInstanceOf(
      NothingToCompactError,
    );
    await expect(engine.compact(USER, 'missing')).rejects.toBeInstanceOf(ChatNotFoundError);
  });

  it('summarises active exchanges, marks originals superseded and stores an assistant summary', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const conversation = await seed(repo, { provider: 'openai' });
    await repo.appendMessage(USER, conversation.id, 'user', 'q1');
    await repo.appendMessage(USER, conversation.id, 'assistant', 'a1');
    await repo.appendMessage(USER, conversation.id, 'user', 'q2');
    await repo.appendMessage(USER, conversation.id, 'assistant', 'a2');
    const llm = summarising('COMPACT SUMMARY', 'unused');
    const engine = makeEngine(repo, provider, llm);

    const message = await engine.compact(USER, conversation.id);
    expect(message).toMatchObject({
      role: 'assistant',
      content: 'COMPACT SUMMARY',
      isSummary: true,
      superseded: false,
    });
    const all = await repo.messages(USER, conversation.id);
    expect(all.filter((m) => m.superseded)).toHaveLength(4);
    expect(all.filter((m) => m.isSummary)).toHaveLength(1);
    expect(llm.requests[0]).toMatchObject({
      system: SUMMARISE_SYSTEM,
      messages: [
        { role: 'user', content: 'q1' },
        { role: 'assistant', content: 'a1' },
        { role: 'user', content: 'q2' },
        { role: 'assistant', content: 'a2' },
        { role: 'user', content: SUMMARISE_INSTRUCTION },
      ],
    });

    // Only the active summary remains, so there is nothing more to compact.
    await expect(engine.compact(USER, conversation.id)).rejects.toBeInstanceOf(
      NothingToCompactError,
    );
  });

  it('excludes superseded messages from the history it sends', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const conversation = await seed(repo, { provider: 'openai' });
    await repo.appendMessage(USER, conversation.id, 'user', 'old');
    await repo.appendMessage(USER, conversation.id, 'assistant', 'old answer');
    await repo.summarise(USER, conversation.id, 'OLD SUMMARY');
    await repo.appendMessage(USER, conversation.id, 'user', 'new q');
    await repo.appendMessage(USER, conversation.id, 'assistant', 'new a');
    const llm = summarising('NEW SUMMARY', 'unused');
    const engine = makeEngine(repo, provider, llm);
    await engine.compact(USER, conversation.id);
    expect(llm.requests[0]?.messages).toEqual([
      { role: 'assistant', content: 'OLD SUMMARY' },
      { role: 'user', content: 'new q' },
      { role: 'assistant', content: 'new a' },
      { role: 'user', content: SUMMARISE_INSTRUCTION },
    ]);
  });

  it('maps provider and storage failures', async () => {
    const repo = new MemoryChatRepository();
    const provider = new FakeProviderAccess();
    provider.configure('openai', { baseUrl: 'http://u', model: 'm', apiKey: 'k' });
    const conversation = await seed(repo, { provider: 'openai' });
    await repo.appendMessage(USER, conversation.id, 'user', 'q1');
    await repo.appendMessage(USER, conversation.id, 'assistant', 'a1');
    const engine = makeEngine(repo, provider, (() => {
      throw new Error('summary failed');
    }) as unknown as LlmClient);
    // A client that fails during stream.
    const failing = new FakeLlm(async () => {
      throw new Error('summary failed');
    });
    await expect(
      makeEngine(repo, provider, failing).compact(USER, conversation.id),
    ).rejects.toThrow('summary failed');

    vi.spyOn(repo, 'summarise').mockRejectedValue(new Error('store failed'));
    await expect(
      makeEngine(repo, provider, replying('summary')).compact(USER, conversation.id),
    ).rejects.toMatchObject({ name: 'ChatPersistenceError', operation: 'compact' });
    expect(engine).toBeTruthy();
  });
});
