import * as RadioGroup from '@radix-ui/react-radio-group';
import * as Tabs from '@radix-ui/react-tabs';
import { useEffect, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import ConfirmDialog from '../components/confirm-dialog';
import {
  ApiError,
  api,
  type ProviderId,
  type ProviderSettingsDto,
  type ProviderStatusDto,
  type RemoteSkillDto,
  type SavedPromptDto,
  type ServerSettingsDto,
  type SkillDto,
  type UpdateProviderInput,
  type UpdateServersInput,
} from '../core/api';
import { glassStore, useGlassMode } from '../core/glass';
import { useI18n } from '../core/i18n';
import { sessionStore } from '../core/session';
import {
  isMathEnabled,
  readMarketplaceUrl,
  setMathEnabled as persistMathEnabled,
  writeMarketplaceUrl,
} from '../core/storage';

type PanelLoad = 'loading' | 'ready' | 'error';

type Notice = { tone: 'ok' | 'error'; text: string };

interface ProviderDirty {
  provider: boolean;
  baseUrl: boolean;
  model: boolean;
  apiKey: boolean;
  vision: boolean;
}

const CLEAN_PROVIDER: ProviderDirty = {
  provider: false,
  baseUrl: false,
  model: false,
  apiKey: false,
  vision: false,
};

interface ProviderDraft {
  baseUrl: string;
  model: string;
  apiKey: string;
  vision: boolean;
  dirty: ProviderDirty;
}

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}

function PanelSkeleton({ label, lines = 3 }: { label: string; lines?: number }) {
  return (
    <div className="panel-skeleton" role="status" aria-live="polite">
      <span className="sr-only">{label}</span>
      {Array.from({ length: lines }, (_, index) => (
        <span
          key={index}
          className={`skeleton skeleton--line${index === 0 ? ' skeleton--title' : ''}`}
          aria-hidden="true"
        />
      ))}
    </div>
  );
}

function PanelError({ message: text, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="panel-error" role="alert">
      <p className="panel-error__text">{text}</p>
      <button type="button" className="btn btn--tonal" onClick={onRetry}>
        Retry
      </button>
    </div>
  );
}

function Status({ notice }: { notice: Notice | null }) {
  if (notice === null) return null;
  if (notice.tone === 'error') {
    return (
      <p className="banner-error" role="alert">
        {notice.text}
      </p>
    );
  }
  return (
    <p className="inline-status" role="status">
      {notice.text}
    </p>
  );
}

export default function SettingsScreen() {
  const navigate = useNavigate();
  const { t } = useI18n();
  const glassMode = useGlassMode();
  const glassEnabled = glassMode === 'full';

  const [activeSection, setActiveSection] = useState('reading');
  const [mathEnabled, setMathEnabled] = useState(() => isMathEnabled());
  const [signOutError, setSignOutError] = useState<string | null>(null);

  // ---- chat provider ----
  const [providers, setProviders] = useState<ProviderStatusDto[]>([]);
  const [providerId, setProviderId] = useState<ProviderId>('deepseek');
  const [baseUrl, setBaseUrl] = useState('');
  const [model, setModel] = useState('');
  const [apiKey, setApiKey] = useState('');
  const [hasKey, setHasKey] = useState(false);
  const [modelSupportsImages, setModelSupportsImages] = useState(false);
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [savedSettings, setSavedSettings] = useState<ProviderSettingsDto | null>(null);
  const [dirty, setDirty] = useState<ProviderDirty>(CLEAN_PROVIDER);
  const [models, setModels] = useState<string[]>([]);
  const [providerLoad, setProviderLoad] = useState<PanelLoad>('loading');
  const [providerLoadError, setProviderLoadError] = useState<string | null>(null);
  const [providerSaving, setProviderSaving] = useState(false);
  const [modelsBusy, setModelsBusy] = useState(false);
  const [providerNotice, setProviderNotice] = useState<Notice | null>(null);
  const providerDrafts = useRef<Partial<Record<ProviderId, ProviderDraft>>>({});

  // ---- servers ----
  const [servers, setServers] = useState<ServerSettingsDto>({
    calibreHasPassword: false,
    zoteroHasKey: false,
  });
  const [calibreUrl, setCalibreUrl] = useState('');
  const [calibreUser, setCalibreUser] = useState('');
  const [calibrePassword, setCalibrePassword] = useState('');
  const [zoteroUserId, setZoteroUserId] = useState('');
  const [zoteroApiKey, setZoteroApiKey] = useState('');
  const [serversLoad, setServersLoad] = useState<PanelLoad>('loading');
  const [serversLoadError, setServersLoadError] = useState<string | null>(null);
  const [serversSaving, setServersSaving] = useState(false);
  const [serversNotice, setServersNotice] = useState<Notice | null>(null);

  // ---- saved prompts ----
  const [prompts, setPrompts] = useState<SavedPromptDto[]>([]);
  const [newPromptTitle, setNewPromptTitle] = useState('');
  const [newPromptBody, setNewPromptBody] = useState('');
  const [promptsLoad, setPromptsLoad] = useState<PanelLoad>('loading');
  const [promptsLoadError, setPromptsLoadError] = useState<string | null>(null);
  const [promptBusy, setPromptBusy] = useState(false);
  const [promptNotice, setPromptNotice] = useState<Notice | null>(null);
  const [promptTarget, setPromptTarget] = useState<SavedPromptDto | null>(null);
  const [deletingPrompt, setDeletingPrompt] = useState(false);
  const [promptDeleteError, setPromptDeleteError] = useState<string | null>(null);
  const promptBodyRef = useRef<HTMLTextAreaElement>(null);

  // ---- skills ----
  const [skills, setSkills] = useState<SkillDto[]>([]);
  const [skillsCatalog, setSkillsCatalog] = useState<RemoteSkillDto[]>([]);
  const [marketplaceUrl, setMarketplaceUrl] = useState(() => readMarketplaceUrl());
  const [skillsLoad, setSkillsLoad] = useState<PanelLoad>('loading');
  const [skillsLoadError, setSkillsLoadError] = useState<string | null>(null);
  const [skillsBusy, setSkillsBusy] = useState(false);
  const [skillsNotice, setSkillsNotice] = useState<Notice | null>(null);
  const [skillTarget, setSkillTarget] = useState<SkillDto | null>(null);
  const [deletingSkill, setDeletingSkill] = useState(false);
  const [skillDeleteError, setSkillDeleteError] = useState<string | null>(null);

  const applyProvider = (settings: ProviderSettingsDto): void => {
    setProviders(settings.providers);
    setProviderId(settings.provider);
    setBaseUrl(settings.baseUrl ?? '');
    setModel(settings.model ?? '');
    setHasKey(settings.hasKey);
    setModelSupportsImages(settings.modelSupportsImages ?? false);
    setApiKey('');
    setSavedSettings(settings);
    setDirty(CLEAN_PROVIDER);
    setModels([]);
    delete providerDrafts.current[settings.provider];
  };

  const applyServers = (settings: ServerSettingsDto): void => {
    setServers(settings);
    setCalibreUrl(settings.calibreUrl ?? '');
    setCalibreUser(settings.calibreUser ?? '');
    setCalibrePassword('');
    setZoteroUserId(settings.zoteroUserId ?? '');
    setZoteroApiKey('');
  };

  const loadProvider = async (): Promise<void> => {
    setProviderLoad('loading');
    setProviderLoadError(null);
    setProviderNotice(null);
    try {
      const settings = await api.getProvider();
      applyProvider(settings);
      setAdvancedOpen(!settings.hasKey);
      setProviderLoad('ready');
    } catch (caught) {
      setProviderLoadError(message(caught, 'Could not load chat provider settings.'));
      setProviderLoad('error');
    }
  };

  const loadServers = async (): Promise<void> => {
    setServersLoad('loading');
    setServersLoadError(null);
    setServersNotice(null);
    try {
      applyServers(await api.getServers());
      setServersLoad('ready');
    } catch (caught) {
      setServersLoadError(message(caught, 'Could not load server settings.'));
      setServersLoad('error');
    }
  };

  const loadPrompts = async (): Promise<void> => {
    setPromptsLoad('loading');
    setPromptsLoadError(null);
    try {
      setPrompts(await api.listPrompts());
      setPromptsLoad('ready');
    } catch (caught) {
      setPromptsLoadError(message(caught, 'Could not load saved prompts.'));
      setPromptsLoad('error');
    }
  };

  const loadSkills = async (): Promise<void> => {
    setSkillsLoad('loading');
    setSkillsLoadError(null);
    try {
      setSkills(await api.listSkills());
      setSkillsLoad('ready');
    } catch (caught) {
      setSkillsLoadError(message(caught, 'Could not load skills.'));
      setSkillsLoad('error');
    }
  };

  useEffect(() => {
    // Each panel owns its request so one failing endpoint never blanks the rest.
    void loadProvider();
    void loadServers();
    void loadPrompts();
    void loadSkills();
    // Settings load once when the screen mounts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    const node = promptBodyRef.current;
    if (!node) return;
    node.style.height = 'auto';
    node.style.height = `${Math.min(node.scrollHeight, 320)}px`;
  }, [newPromptBody]);

  const supportedProviders = providers.filter((provider) => provider.supported);
  const selectedProvider = providers.find((provider) => provider.id === providerId);
  const keyStored = selectedProvider?.configured ?? hasKey;
  const hasUnsavedProvider =
    dirty.provider || dirty.baseUrl || dirty.model || dirty.apiKey || dirty.vision;

  const selectProvider = (next: string): void => {
    if (next === providerId) return;
    const nextId = next as ProviderId;
    providerDrafts.current[providerId] = {
      baseUrl,
      model,
      apiKey,
      vision: modelSupportsImages,
      dirty,
    };
    const nextDraft = providerDrafts.current[nextId];
    const backToSaved = savedSettings?.provider === nextId;
    if (nextDraft) {
      setBaseUrl(nextDraft.baseUrl);
      setModel(nextDraft.model);
      setApiKey(nextDraft.apiKey);
      setModelSupportsImages(nextDraft.vision);
      setDirty({ ...nextDraft.dirty, provider: nextId !== savedSettings?.provider });
    } else {
      setBaseUrl(backToSaved ? (savedSettings?.baseUrl ?? '') : '');
      setModel(backToSaved ? (savedSettings?.model ?? '') : '');
      setApiKey('');
      setModelSupportsImages(backToSaved ? (savedSettings?.modelSupportsImages ?? false) : false);
      setDirty({
        provider: nextId !== savedSettings?.provider,
        baseUrl: false,
        model: false,
        apiKey: false,
        vision: false,
      });
    }
    setProviderId(nextId);
    setModels([]);
    setProviderNotice(null);
    const targetConfigured =
      providers.find((provider) => provider.id === nextId)?.configured ?? false;
    if (!targetConfigured && !nextDraft?.apiKey) setAdvancedOpen(true);
  };

  const editBaseUrl = (value: string): void => {
    setBaseUrl(value);
    setDirty((previous) => ({ ...previous, baseUrl: true }));
    setProviderNotice(null);
  };

  const editModel = (value: string): void => {
    setModel(value);
    setDirty((previous) => ({ ...previous, model: true }));
    setProviderNotice(null);
  };

  const editApiKey = (value: string): void => {
    setApiKey(value);
    setDirty((previous) => ({ ...previous, apiKey: true }));
    setProviderNotice(null);
  };

  const toggleVision = (): void => {
    setModelSupportsImages((value) => !value);
    setDirty((previous) => ({ ...previous, vision: true }));
    setProviderNotice(null);
  };

  const revertProvider = (): void => {
    providerDrafts.current = {};
    if (savedSettings) applyProvider(savedSettings);
    setProviderNotice(null);
  };

  const saveProvider = async (): Promise<void> => {
    setProviderSaving(true);
    setProviderNotice(null);
    try {
      const patch: UpdateProviderInput = { provider: providerId };
      // Sending the untouched fields back is safe for the same provider. After a
      // provider switch they are omitted so the newly chosen provider keeps its
      // own stored URL, model and key.
      if (!dirty.provider || dirty.baseUrl) patch.baseUrl = baseUrl;
      if (!dirty.provider || dirty.model) patch.model = model;
      if (dirty.apiKey && apiKey !== '') patch.apiKey = apiKey;
      if (!dirty.provider || dirty.vision) patch.visionOverride = modelSupportsImages;
      applyProvider(await api.updateProvider(patch));
      setProviderNotice({ tone: 'ok', text: 'Provider saved.' });
    } catch (caught) {
      setProviderNotice({ tone: 'error', text: message(caught, 'Could not save the provider.') });
    } finally {
      setProviderSaving(false);
    }
  };

  const fetchModels = async (): Promise<void> => {
    setModelsBusy(true);
    setProviderNotice(null);
    try {
      const loaded = await api.listModels();
      setModels(loaded);
      setProviderNotice({
        tone: 'ok',
        text:
          loaded.length === 0
            ? 'No models were returned.'
            : `Fetched ${loaded.length} ${loaded.length === 1 ? 'model' : 'models'}.`,
      });
    } catch (caught) {
      setProviderNotice({
        tone: 'error',
        text: message(caught, 'Could not fetch the model list.'),
      });
    } finally {
      setModelsBusy(false);
    }
  };

  const toggleMath = (): void => {
    const next = !mathEnabled;
    setMathEnabled(next);
    persistMathEnabled(next);
  };

  const toggleGlass = (): void => {
    glassStore.setEnabled(!glassEnabled);
  };

  const saveServers = async (): Promise<void> => {
    setServersSaving(true);
    setServersNotice(null);
    try {
      const patch: UpdateServersInput = { calibreUrl, calibreUser, zoteroUserId };
      if (calibrePassword) patch.calibrePassword = calibrePassword;
      if (zoteroApiKey) patch.zoteroApiKey = zoteroApiKey;
      applyServers(await api.updateServers(patch));
      setServersNotice({ tone: 'ok', text: 'Servers saved.' });
    } catch (caught) {
      setServersNotice({
        tone: 'error',
        text: message(caught, 'Could not save server settings.'),
      });
    } finally {
      setServersSaving(false);
    }
  };

  const addPrompt = async (): Promise<void> => {
    const title = newPromptTitle.trim();
    const body = newPromptBody.trim();
    if (!title || !body) return;

    setPromptBusy(true);
    setPromptNotice(null);
    try {
      const prompt = await api.createPrompt(title, body);
      setPrompts((current) => [...current, prompt]);
      setNewPromptTitle('');
      setNewPromptBody('');
      setPromptNotice({ tone: 'ok', text: 'Prompt added.' });
    } catch (caught) {
      setPromptNotice({ tone: 'error', text: message(caught, 'Could not add the prompt.') });
    } finally {
      setPromptBusy(false);
    }
  };

  const openPromptDelete = (prompt: SavedPromptDto): void => {
    setPromptDeleteError(null);
    setPromptTarget(prompt);
  };

  const cancelPromptDelete = (): void => {
    if (deletingPrompt) return;
    setPromptTarget(null);
    setPromptDeleteError(null);
  };

  const confirmPromptDelete = async (): Promise<void> => {
    if (!promptTarget) return;
    const prompt = promptTarget;
    setDeletingPrompt(true);
    setPromptDeleteError(null);
    try {
      await api.deletePrompt(prompt.id);
      setPromptTarget(null);
      setPrompts((current) => current.filter((item) => item.id !== prompt.id));
      setPromptNotice({ tone: 'ok', text: `Deleted prompt “${prompt.title}”.` });
    } catch (caught) {
      setPromptDeleteError(message(caught, 'Could not delete the prompt.'));
    } finally {
      setDeletingPrompt(false);
    }
  };

  const browseSkills = async (): Promise<void> => {
    const url = marketplaceUrl.trim();
    if (!url) return;
    writeMarketplaceUrl(url);
    setSkillsBusy(true);
    setSkillsNotice(null);
    try {
      const catalog = await api.browseSkills(url);
      setSkillsCatalog(catalog);
      if (catalog.length === 0) {
        setSkillsNotice({ tone: 'ok', text: 'The marketplace is empty.' });
      }
    } catch (caught) {
      setSkillsNotice({
        tone: 'error',
        text: message(caught, 'Could not reach the marketplace.'),
      });
    } finally {
      setSkillsBusy(false);
    }
  };

  const installSkill = async (skill: RemoteSkillDto): Promise<void> => {
    setSkillsBusy(true);
    setSkillsNotice(null);
    try {
      await api.installSkill(skill);
      setSkills(await api.listSkills());
      setSkillsNotice({ tone: 'ok', text: `Installed ${skill.name}.` });
    } catch (caught) {
      setSkillsNotice({
        tone: 'error',
        text: message(caught, 'Could not install the skill.'),
      });
    } finally {
      setSkillsBusy(false);
    }
  };

  const openSkillDelete = (skill: SkillDto): void => {
    setSkillDeleteError(null);
    setSkillTarget(skill);
  };

  const cancelSkillDelete = (): void => {
    if (deletingSkill) return;
    setSkillTarget(null);
    setSkillDeleteError(null);
  };

  const confirmSkillDelete = async (): Promise<void> => {
    if (!skillTarget) return;
    const skill = skillTarget;
    setDeletingSkill(true);
    setSkillDeleteError(null);
    try {
      await api.uninstallSkill(skill.skillId);
      setSkillTarget(null);
      setSkills((current) => current.filter((item) => item.id !== skill.id));
      setSkillsNotice({ tone: 'ok', text: `Deleted skill ${skill.name}.` });
    } catch (caught) {
      setSkillDeleteError(message(caught, 'Could not remove the skill.'));
    } finally {
      setDeletingSkill(false);
    }
  };

  const toggleSkill = async (skill: SkillDto): Promise<void> => {
    setSkillsBusy(true);
    setSkillsNotice(null);
    try {
      await api.setSkillEnabled(skill.skillId, !skill.enabled);
      setSkills((current) =>
        current.map((item) => (item.id === skill.id ? { ...item, enabled: !item.enabled } : item)),
      );
    } catch (caught) {
      setSkillsNotice({
        tone: 'error',
        text: message(caught, 'Could not update the skill.'),
      });
    } finally {
      setSkillsBusy(false);
    }
  };

  const signOut = async (): Promise<void> => {
    setSignOutError(null);
    try {
      await sessionStore.logout();
      await navigate('/login');
    } catch (caught) {
      setSignOutError(message(caught, 'Could not sign out.'));
    }
  };

  const promptReady = newPromptTitle.trim() !== '' && newPromptBody.trim() !== '';

  return (
    <section className="screen settings">
      <div className="screen__bar">
        <h1 className="screen__title">Settings</h1>
        <div className="screen__actions">
          <button className="btn" onClick={() => void signOut()}>
            <span className="ms" aria-hidden="true">
              logout
            </span>
            Sign out
          </button>
        </div>
      </div>

      {signOutError !== null && (
        <p className="banner-error" role="alert">
          {signOutError}
        </p>
      )}

      <Tabs.Root value={activeSection} onValueChange={setActiveSection} className="settings-tabs">
        <Tabs.List className="tabs" aria-label="Settings sections">
          {[
            ['reading', 'Reading'],
            ['chat', 'Chat'],
            ['connections', 'Connections'],
            ['prompts', 'Prompts & skills'],
          ].map(([value, label]) => (
            <Tabs.Trigger
              key={value}
              value={value!}
              className={`tab${activeSection === value ? ' tab--active' : ''}`}
            >
              {label}
            </Tabs.Trigger>
          ))}
        </Tabs.List>

        <Tabs.Content value="reading">
          <div className="settings__grid">
            <section
              className="glass-panel settings-panel"
              aria-labelledby="settings-appearance-title"
            >
              <header className="settings-panel__head">
                <span className="settings-panel__icon" aria-hidden="true">
                  <span className="ms">tune</span>
                </span>
                <div>
                  <h2 className="settings-panel__title" id="settings-appearance-title">
                    Reading comfort
                  </h2>
                  <p className="settings-panel__desc">
                    Glass surfaces and mathematics rendering. Changes apply immediately.
                  </p>
                </div>
              </header>

              <button
                type="button"
                className="toggle-row"
                role="switch"
                aria-checked={glassEnabled}
                aria-describedby="glass-effects-hint"
                onClick={toggleGlass}
              >
                <span className="toggle-row__copy">
                  <span className="toggle-row__label">{t('settings.glass')}</span>
                  <span className="toggle-row__hint" id="glass-effects-hint">
                    {t('settings.glass.hint')}
                  </span>
                </span>
                <span className="ms toggle-row__control" aria-hidden="true">
                  {glassEnabled ? 'toggle_on' : 'toggle_off'}
                </span>
              </button>

              <button
                type="button"
                className="toggle-row"
                role="switch"
                aria-checked={mathEnabled}
                aria-describedby="math-hint"
                onClick={toggleMath}
              >
                <span className="toggle-row__copy">
                  <span className="toggle-row__label">Render mathematics (KaTeX)</span>
                  <span className="toggle-row__hint" id="math-hint">
                    Typeset formulas in chat replies.
                  </span>
                </span>
                <span className="ms toggle-row__control" aria-hidden="true">
                  {mathEnabled ? 'toggle_on' : 'toggle_off'}
                </span>
              </button>
            </section>
          </div>
        </Tabs.Content>

        <Tabs.Content value="chat">
          <div className="settings__grid">
            <section
              className="glass-panel settings-panel"
              aria-labelledby="settings-provider-title"
              aria-busy={providerLoad === 'loading'}
            >
              <header className="settings-panel__head">
                <span className="settings-panel__icon" aria-hidden="true">
                  <span className="ms">hub</span>
                </span>
                <div>
                  <h2 className="settings-panel__title" id="settings-provider-title">
                    Chat provider
                  </h2>
                  <p className="settings-panel__desc">
                    Pick the AI service used for chats and enter its key.
                  </p>
                </div>
              </header>

              {providerLoad === 'loading' && (
                <PanelSkeleton label="Loading chat provider settings…" />
              )}

              {providerLoad === 'error' && (
                <PanelError
                  message={providerLoadError ?? 'Could not load chat provider settings.'}
                  onRetry={() => void loadProvider()}
                />
              )}

              {providerLoad === 'ready' && (
                <>
                  <RadioGroup.Root
                    className="provider-list"
                    aria-label="Chat provider"
                    value={providerId}
                    onValueChange={selectProvider}
                  >
                    {supportedProviders.map((provider) => (
                      <RadioGroup.Item
                        key={provider.id}
                        value={provider.id}
                        className="radio-row provider-option"
                      >
                        <span
                          className={`radio-dot${providerId === provider.id ? ' radio-dot--on' : ''}`}
                          aria-hidden="true"
                        />
                        <span>{provider.label}</span>
                        {provider.configured && (
                          <span className="ms provider-option__key" aria-hidden="true">
                            key
                          </span>
                        )}
                      </RadioGroup.Item>
                    ))}
                  </RadioGroup.Root>

                  <label className="field">
                    <span>API key</span>
                    <input
                      className="text-field"
                      type="password"
                      autoComplete="off"
                      aria-describedby="provider-key-hint"
                      placeholder={
                        keyStored ? 'Leave blank to keep the stored key' : 'Paste your API key'
                      }
                      value={apiKey}
                      onChange={(event) => editApiKey(event.target.value)}
                    />
                  </label>
                  <p className="field-hint" id="provider-key-hint">
                    {keyStored
                      ? 'A key is stored for this provider. Leave blank to keep it.'
                      : apiKey !== ''
                        ? 'This key will be stored for this provider when you save.'
                        : 'No key is stored for this provider yet.'}
                  </p>

                  <details
                    className="settings-advanced"
                    open={advancedOpen}
                    onToggle={(event) => setAdvancedOpen(event.currentTarget.open)}
                  >
                    <summary>Advanced: base URL and model</summary>
                    <div className="settings-advanced__body">
                      <label className="field">
                        <span>Base URL</span>
                        <input
                          className="text-field"
                          aria-describedby="provider-base-url-hint"
                          value={baseUrl}
                          onChange={(event) => editBaseUrl(event.target.value)}
                        />
                      </label>
                      <p className="field-hint" id="provider-base-url-hint">
                        Optional. Leave blank to use the provider&apos;s default endpoint.
                      </p>

                      <label className="field">
                        <span>Model</span>
                        <input
                          className="text-field"
                          aria-describedby="provider-model-hint"
                          value={model}
                          onChange={(event) => editModel(event.target.value)}
                        />
                      </label>
                      <p className="field-hint" id="provider-model-hint">
                        Optional. Leave blank to use the provider&apos;s default model.
                      </p>

                      <button
                        type="button"
                        className="toggle-row"
                        role="switch"
                        aria-checked={modelSupportsImages}
                        onClick={toggleVision}
                      >
                        <span className="toggle-row__copy">
                          <span className="toggle-row__label">This model can read images</span>
                        </span>
                        <span className="ms toggle-row__control" aria-hidden="true">
                          {modelSupportsImages ? 'toggle_on' : 'toggle_off'}
                        </span>
                      </button>

                      <div className="chip-row">
                        <button
                          type="button"
                          className="btn"
                          disabled={modelsBusy || providerSaving || hasUnsavedProvider}
                          onClick={() => void fetchModels()}
                        >
                          {modelsBusy ? 'Fetching models…' : 'Fetch model list'}
                        </button>
                        {hasUnsavedProvider && (
                          <span className="field-hint">
                            Save first to fetch this provider&apos;s models.
                          </span>
                        )}
                      </div>
                      {models.length > 0 && (
                        <div className="chip-row">
                          {models.map((name) => (
                            <button
                              key={name}
                              type="button"
                              className="chip"
                              aria-pressed={model === name}
                              onClick={() => editModel(name)}
                            >
                              {name}
                            </button>
                          ))}
                        </div>
                      )}
                    </div>
                  </details>

                  <div className="settings-actions">
                    <button
                      type="button"
                      className="btn btn--filled"
                      disabled={providerSaving}
                      onClick={() => void saveProvider()}
                    >
                      {providerSaving ? 'Saving…' : 'Save provider'}
                    </button>
                    {hasUnsavedProvider && (
                      <>
                        <button
                          type="button"
                          className="btn"
                          disabled={providerSaving}
                          onClick={revertProvider}
                        >
                          Revert
                        </button>
                        <span className="unsaved-badge" role="status">
                          Unsaved changes
                        </span>
                      </>
                    )}
                  </div>
                  <Status notice={providerNotice} />
                </>
              )}
            </section>
          </div>
        </Tabs.Content>

        <Tabs.Content value="connections">
          <div className="settings__grid">
            <section
              className="glass-panel settings-panel"
              aria-labelledby="settings-servers-title"
              aria-busy={serversLoad === 'loading'}
            >
              <header className="settings-panel__head">
                <span className="settings-panel__icon" aria-hidden="true">
                  <span className="ms">dns</span>
                </span>
                <div>
                  <h2 className="settings-panel__title" id="settings-servers-title">
                    Servers
                  </h2>
                  <p className="settings-panel__desc">
                    Connect your Calibre and Zotero libraries so they appear in the Library tabs.
                  </p>
                </div>
              </header>

              {serversLoad === 'loading' && <PanelSkeleton label="Loading server settings…" />}

              {serversLoad === 'error' && (
                <PanelError
                  message={serversLoadError ?? 'Could not load server settings.'}
                  onRetry={() => void loadServers()}
                />
              )}

              {serversLoad === 'ready' && (
                <>
                  <label className="field">
                    <span>Calibre Content Server URL</span>
                    <input
                      className="text-field"
                      value={calibreUrl}
                      onChange={(event) => setCalibreUrl(event.target.value)}
                    />
                  </label>
                  <label className="field">
                    <span>Calibre username</span>
                    <input
                      className="text-field"
                      value={calibreUser}
                      onChange={(event) => setCalibreUser(event.target.value)}
                    />
                  </label>
                  <label className="field">
                    <span>Calibre password</span>
                    <input
                      className="text-field"
                      type="password"
                      autoComplete="off"
                      placeholder={servers.calibreHasPassword ? 'Stored — leave blank to keep' : ''}
                      value={calibrePassword}
                      onChange={(event) => setCalibrePassword(event.target.value)}
                    />
                  </label>
                  <label className="field">
                    <span>Zotero user id</span>
                    <input
                      className="text-field"
                      value={zoteroUserId}
                      onChange={(event) => setZoteroUserId(event.target.value)}
                    />
                  </label>
                  <label className="field">
                    <span>Zotero API key</span>
                    <input
                      className="text-field"
                      type="password"
                      autoComplete="off"
                      placeholder={servers.zoteroHasKey ? 'Stored — leave blank to keep' : ''}
                      value={zoteroApiKey}
                      onChange={(event) => setZoteroApiKey(event.target.value)}
                    />
                  </label>
                  <div className="settings-actions">
                    <button
                      type="button"
                      className="btn btn--filled"
                      disabled={serversSaving}
                      onClick={() => void saveServers()}
                    >
                      {serversSaving ? 'Saving…' : 'Save servers'}
                    </button>
                  </div>
                  <Status notice={serversNotice} />
                </>
              )}
            </section>
          </div>
        </Tabs.Content>

        <Tabs.Content value="prompts">
          <div className="settings__grid">
            <section
              className="glass-panel settings-panel"
              aria-labelledby="settings-prompts-title"
              aria-busy={promptsLoad === 'loading'}
            >
              <header className="settings-panel__head">
                <span className="settings-panel__icon" aria-hidden="true">
                  <span className="ms">bookmark</span>
                </span>
                <div>
                  <h2 className="settings-panel__title" id="settings-prompts-title">
                    Saved prompts
                  </h2>
                  <p className="settings-panel__desc">
                    Up to twelve. Saved prompts appear above the message box for quick reuse.
                  </p>
                </div>
              </header>

              {promptsLoad === 'loading' && <PanelSkeleton label="Loading saved prompts…" />}

              {promptsLoad === 'error' && (
                <PanelError
                  message={promptsLoadError ?? 'Could not load saved prompts.'}
                  onRetry={() => void loadPrompts()}
                />
              )}

              {promptsLoad === 'ready' && (
                <>
                  {prompts.length > 0 && (
                    <div className="stack">
                      {prompts.map((prompt) => (
                        <article key={prompt.id} className="card">
                          <span className="card__title">{prompt.title}</span>
                          <span className="card__meta">{prompt.body}</span>
                          <div className="settings-card-actions">
                            <button
                              type="button"
                              className="icon-btn"
                              aria-label={`Delete ${prompt.title}`}
                              disabled={deletingPrompt}
                              onClick={() => openPromptDelete(prompt)}
                            >
                              <span className="ms" aria-hidden="true">
                                delete
                              </span>
                            </button>
                          </div>
                        </article>
                      ))}
                    </div>
                  )}

                  <div className="two-col">
                    <label className="field">
                      <span>Prompt title</span>
                      <input
                        className="text-field"
                        value={newPromptTitle}
                        onChange={(event) => setNewPromptTitle(event.target.value)}
                      />
                    </label>
                    <label className="field">
                      <span>Prompt body</span>
                      <textarea
                        ref={promptBodyRef}
                        className="text-field prompt-body-field"
                        rows={3}
                        value={newPromptBody}
                        onChange={(event) => setNewPromptBody(event.target.value)}
                      />
                    </label>
                  </div>
                  <div className="settings-actions">
                    <button
                      type="button"
                      className="btn btn--tonal"
                      disabled={promptBusy || !promptReady}
                      onClick={() => void addPrompt()}
                    >
                      {promptBusy ? 'Adding…' : 'Add prompt'}
                    </button>
                  </div>
                  <Status notice={promptNotice} />
                </>
              )}
            </section>

            <section
              className="glass-panel settings-panel settings-panel--wide"
              aria-labelledby="settings-skills-title"
              aria-busy={skillsLoad === 'loading'}
            >
              <header className="settings-panel__head">
                <span className="settings-panel__icon" aria-hidden="true">
                  <span className="ms">extension</span>
                </span>
                <div>
                  <h2 className="settings-panel__title" id="settings-skills-title">
                    Skills
                  </h2>
                  <p className="settings-panel__desc">
                    Install a skill from a marketplace, then run it against a document.
                  </p>
                </div>
              </header>

              {skillsLoad === 'loading' && <PanelSkeleton label="Loading skills…" />}

              {skillsLoad === 'error' && (
                <PanelError
                  message={skillsLoadError ?? 'Could not load skills.'}
                  onRetry={() => void loadSkills()}
                />
              )}

              {skillsLoad === 'ready' && (
                <>
                  <div className="settings-inline">
                    <label className="field">
                      <span>Marketplace URL</span>
                      <input
                        className="text-field"
                        value={marketplaceUrl}
                        onChange={(event) => setMarketplaceUrl(event.target.value)}
                      />
                    </label>
                    <button
                      type="button"
                      className="btn btn--tonal"
                      disabled={skillsBusy || marketplaceUrl.trim() === ''}
                      onClick={() => void browseSkills()}
                    >
                      {skillsBusy ? 'Working…' : 'Browse'}
                    </button>
                  </div>

                  {skillsCatalog.length > 0 && (
                    <div className="settings-card-grid">
                      {skillsCatalog.map((skill) => (
                        <article key={skill.id} className="card">
                          <span className="card__title">{skill.name}</span>
                          <span className="card__meta">{skill.description}</span>
                          <div className="settings-card-actions">
                            {skill.paid === true ? (
                              <span className="card__meta">
                                Paid skills aren&apos;t available yet.
                              </span>
                            ) : (
                              <button
                                type="button"
                                className="btn btn--text"
                                disabled={skillsBusy}
                                onClick={() => void installSkill(skill)}
                              >
                                Install
                              </button>
                            )}
                          </div>
                        </article>
                      ))}
                    </div>
                  )}

                  {skills.length > 0 && (
                    <>
                      <h3 className="settings-subtitle">Installed</h3>
                      <div className="settings-card-grid">
                        {skills.map((skill) => (
                          <article key={skill.id} className="card">
                            <span className="card__title">{skill.name}</span>
                            <span className="card__meta">
                              {skill.enabled ? 'Enabled' : 'Disabled'}
                            </span>
                            <div className="settings-card-actions">
                              <button
                                type="button"
                                className="btn btn--text"
                                disabled={skillsBusy}
                                onClick={() => void toggleSkill(skill)}
                              >
                                {skill.enabled ? 'Disable' : 'Enable'}
                              </button>
                              <button
                                type="button"
                                className="icon-btn"
                                aria-label={`Delete ${skill.name}`}
                                disabled={deletingSkill}
                                onClick={() => openSkillDelete(skill)}
                              >
                                <span className="ms" aria-hidden="true">
                                  delete
                                </span>
                              </button>
                            </div>
                          </article>
                        ))}
                      </div>
                    </>
                  )}
                  <Status notice={skillsNotice} />
                </>
              )}
            </section>
          </div>
        </Tabs.Content>
      </Tabs.Root>

      <ConfirmDialog
        open={promptTarget !== null}
        title="Delete prompt?"
        description={
          promptTarget ? `“${promptTarget.title}” will be removed from your saved prompts.` : ''
        }
        confirmLabel={deletingPrompt ? 'Deleting…' : 'Delete prompt'}
        busy={deletingPrompt}
        error={promptDeleteError}
        onCancel={cancelPromptDelete}
        onConfirm={() => void confirmPromptDelete()}
      />

      <ConfirmDialog
        open={skillTarget !== null}
        title="Delete skill?"
        description={skillTarget ? `Remove “${skillTarget.name}” from your installed skills?` : ''}
        confirmLabel={deletingSkill ? 'Deleting…' : 'Delete skill'}
        busy={deletingSkill}
        error={skillDeleteError}
        onCancel={cancelSkillDelete}
        onConfirm={() => void confirmSkillDelete()}
      />
    </section>
  );
}
