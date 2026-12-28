import * as RadioGroup from '@radix-ui/react-radio-group';
import { useEffect, useState } from 'react';
import { useNavigate } from 'react-router';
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
import { useI18n, type Locale } from '../core/i18n';
import { sessionStore } from '../core/session';
import {
  isMathEnabled,
  readMarketplaceUrl,
  setMathEnabled as persistMathEnabled,
  writeMarketplaceUrl,
} from '../core/storage';

const LOCALES: Locale[] = ['en', 'id'];

function message(error: unknown, fallback: string): string {
  return error instanceof ApiError ? error.message : fallback;
}

export default function SettingsScreen() {
  const navigate = useNavigate();
  const { locale, setLocale } = useI18n();

  const [providers, setProviders] = useState<ProviderStatusDto[]>([]);
  const [providerId, setProviderId] = useState<ProviderId>('deepseek');
  const [baseUrl, setBaseUrl] = useState('');
  const [model, setModel] = useState('');
  const [apiKey, setApiKey] = useState('');
  const [hasKey, setHasKey] = useState(false);
  const [modelSupportsImages, setModelSupportsImages] = useState(false);
  const [mathEnabled, setMathEnabled] = useState(() => isMathEnabled());
  const [models, setModels] = useState<string[]>([]);

  const [servers, setServers] = useState<ServerSettingsDto>({
    calibreHasPassword: false,
    zoteroHasKey: false,
  });
  const [calibreUrl, setCalibreUrl] = useState('');
  const [calibreUser, setCalibreUser] = useState('');
  const [calibrePassword, setCalibrePassword] = useState('');
  const [zoteroUserId, setZoteroUserId] = useState('');
  const [zoteroApiKey, setZoteroApiKey] = useState('');

  const [prompts, setPrompts] = useState<SavedPromptDto[]>([]);
  const [newPromptTitle, setNewPromptTitle] = useState('');
  const [newPromptBody, setNewPromptBody] = useState('');

  const [skills, setSkills] = useState<SkillDto[]>([]);
  const [skillsCatalog, setSkillsCatalog] = useState<RemoteSkillDto[]>([]);
  const [marketplaceUrl, setMarketplaceUrl] = useState(() => readMarketplaceUrl());
  const [skillStatus, setSkillStatus] = useState<string | null>(null);

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const applyProvider = (settings: ProviderSettingsDto): void => {
    setProviders(settings.providers);
    setProviderId(settings.provider);
    setBaseUrl(settings.baseUrl ?? '');
    setModel(settings.model ?? '');
    setHasKey(settings.hasKey);
    setModelSupportsImages(settings.modelSupportsImages ?? false);
    setApiKey('');
  };

  const applyServers = (settings: ServerSettingsDto): void => {
    setServers(settings);
    setCalibreUrl(settings.calibreUrl ?? '');
    setCalibreUser(settings.calibreUser ?? '');
    setCalibrePassword('');
    setZoteroUserId(settings.zoteroUserId ?? '');
    setZoteroApiKey('');
  };

  const loadAll = async (): Promise<void> => {
    setBusy(true);
    try {
      const [provider, loadedServers, loadedPrompts, loadedSkills] = await Promise.all([
        api.getProvider(),
        api.getServers(),
        api.listPrompts(),
        api.listSkills(),
      ]);
      applyProvider(provider);
      applyServers(loadedServers);
      setPrompts(loadedPrompts);
      setSkills(loadedSkills);
      setError(null);
    } catch (caught) {
      setError(message(caught, 'Could not load settings.'));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    void loadAll();
    // Settings load once when the screen mounts.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const selectProvider = async (next: string): Promise<void> => {
    try {
      applyProvider(await api.updateProvider({ provider: next as ProviderId }));
      setModels([]);
      setNotice(null);
    } catch (caught) {
      setError(message(caught, 'Could not select that provider.'));
    }
  };

  const saveProvider = async (): Promise<void> => {
    setBusy(true);
    setNotice(null);
    try {
      const patch: UpdateProviderInput = {
        provider: providerId,
        baseUrl,
        model,
        visionOverride: modelSupportsImages,
      };
      if (apiKey) patch.apiKey = apiKey;
      applyProvider(await api.updateProvider(patch));
      setNotice('Provider saved.');
    } catch (caught) {
      setError(message(caught, 'Could not save the provider.'));
    } finally {
      setBusy(false);
    }
  };

  const fetchModels = async (): Promise<void> => {
    setBusy(true);
    setNotice(null);
    try {
      setModels(await api.listModels());
    } catch (caught) {
      setError(message(caught, 'Could not fetch the model list.'));
    } finally {
      setBusy(false);
    }
  };

  const toggleMath = (): void => {
    const next = !mathEnabled;
    setMathEnabled(next);
    persistMathEnabled(next);
  };

  const toggleVision = (): void => {
    setModelSupportsImages((value) => !value);
  };

  const saveServers = async (): Promise<void> => {
    setBusy(true);
    setNotice(null);
    try {
      const patch: UpdateServersInput = { calibreUrl, calibreUser, zoteroUserId };
      if (calibrePassword) patch.calibrePassword = calibrePassword;
      if (zoteroApiKey) patch.zoteroApiKey = zoteroApiKey;
      applyServers(await api.updateServers(patch));
      setNotice('Servers saved.');
    } catch (caught) {
      setError(message(caught, 'Could not save server settings.'));
    } finally {
      setBusy(false);
    }
  };

  const addPrompt = async (): Promise<void> => {
    const title = newPromptTitle.trim();
    const body = newPromptBody.trim();
    if (!title || !body) return;

    try {
      const prompt = await api.createPrompt(title, body);
      setPrompts((current) => [...current, prompt]);
      setNewPromptTitle('');
      setNewPromptBody('');
    } catch (caught) {
      setError(message(caught, 'Could not add the prompt.'));
    }
  };

  const deletePrompt = async (prompt: SavedPromptDto): Promise<void> => {
    try {
      await api.deletePrompt(prompt.id);
      setPrompts((current) => current.filter((item) => item.id !== prompt.id));
    } catch (caught) {
      setError(message(caught, 'Could not delete the prompt.'));
    }
  };

  const browseSkills = async (): Promise<void> => {
    const url = marketplaceUrl.trim();
    if (!url) return;
    writeMarketplaceUrl(url);
    setSkillStatus(null);
    try {
      const catalog = await api.browseSkills(url);
      setSkillsCatalog(catalog);
      if (catalog.length === 0) setSkillStatus('The marketplace is empty.');
    } catch (caught) {
      setSkillStatus(message(caught, 'Could not reach the marketplace.'));
    }
  };

  const installSkill = async (skill: RemoteSkillDto): Promise<void> => {
    setSkillStatus(null);
    try {
      await api.installSkill(skill);
      setSkills(await api.listSkills());
    } catch (caught) {
      setSkillStatus(message(caught, 'Could not install the skill.'));
    }
  };

  const uninstallSkill = async (skill: SkillDto): Promise<void> => {
    try {
      await api.uninstallSkill(skill.skillId);
      setSkills((current) => current.filter((item) => item.id !== skill.id));
    } catch (caught) {
      setSkillStatus(message(caught, 'Could not remove the skill.'));
    }
  };

  const toggleSkill = async (skill: SkillDto): Promise<void> => {
    try {
      await api.setSkillEnabled(skill.skillId, !skill.enabled);
      setSkills((current) =>
        current.map((item) => (item.id === skill.id ? { ...item, enabled: !item.enabled } : item)),
      );
    } catch (caught) {
      setSkillStatus(message(caught, 'Could not update the skill.'));
    }
  };

  const signOut = async (): Promise<void> => {
    await sessionStore.logout();
    await navigate('/login');
  };

  return (
    <section className="screen">
      <div className="screen__bar">
        <h1 className="screen__title">Settings</h1>
        <div className="screen__actions">
          <button className="btn" onClick={() => void signOut()}>
            Sign out
          </button>
        </div>
      </div>

      {error !== null && (
        <p className="banner-error" role="alert">
          {error}
        </p>
      )}
      {notice !== null && <p className="screen__sub">{notice}</p>}

      <button
        type="button"
        className="radio-row toggle-row"
        role="switch"
        aria-checked={mathEnabled}
        onClick={toggleMath}
      >
        <span>Render mathematics (KaTeX)</span>
        <span className="ms" style={{ marginLeft: 'auto', color: 'var(--l-primary)' }}>
          {mathEnabled ? 'toggle_on' : 'toggle_off'}
        </span>
      </button>

      <h2 className="section-title">Language</h2>
      <div className="segmented" style={{ maxWidth: 260 }}>
        {LOCALES.map((item) => (
          <button
            key={item}
            type="button"
            className={`segmented__item${locale === item ? ' segmented__item--active' : ''}`}
            onClick={() => setLocale(item)}
          >
            {item === 'en' ? 'English' : 'Bahasa Indonesia'}
          </button>
        ))}
      </div>

      <h2 className="section-title">Chat provider</h2>
      <RadioGroup.Root
        className="stack"
        value={providerId}
        onValueChange={(value) => void selectProvider(value)}
      >
        {providers.map((provider) => (
          <RadioGroup.Item
            key={provider.id}
            value={provider.id}
            disabled={!provider.supported}
            className="radio-row provider-option"
          >
            <span className={`radio-dot${providerId === provider.id ? ' radio-dot--on' : ''}`} />
            <span>{provider.label}</span>
            {provider.configured && (
              <span className="ms" style={{ fontSize: 16, color: 'var(--l-primary)' }}>
                key
              </span>
            )}
            {!provider.supported && <span className="card__meta">not yet supported</span>}
          </RadioGroup.Item>
        ))}
      </RadioGroup.Root>

      <h2 className="section-title">Connection</h2>
      <label className="field">
        <span>Base URL (optional)</span>
        <input
          className="text-field"
          value={baseUrl}
          onChange={(event) => setBaseUrl(event.target.value)}
        />
      </label>
      <label className="field">
        <span>API key{hasKey ? ' (a key is stored)' : ''}</span>
        <input
          className="text-field"
          type="password"
          placeholder="Leave blank to keep the stored key"
          value={apiKey}
          onChange={(event) => setApiKey(event.target.value)}
        />
      </label>
      <label className="field">
        <span>Model (optional)</span>
        <input
          className="text-field"
          value={model}
          onChange={(event) => setModel(event.target.value)}
        />
      </label>

      <button
        type="button"
        className="radio-row toggle-row"
        role="switch"
        aria-checked={modelSupportsImages}
        onClick={toggleVision}
      >
        <span>Current model supports images</span>
        <span className="ms" style={{ marginLeft: 'auto', color: 'var(--l-primary)' }}>
          {modelSupportsImages ? 'toggle_on' : 'toggle_off'}
        </span>
      </button>

      <div className="chip-row">
        <button className="btn" disabled={busy} onClick={() => void fetchModels()}>
          Fetch model list
        </button>
        {models.map((name) => (
          <button key={name} className="chip" onClick={() => setModel(name)}>
            {name}
          </button>
        ))}
      </div>

      <button className="btn btn--filled" disabled={busy} onClick={() => void saveProvider()}>
        Save provider
      </button>

      <h2 className="section-title">Servers</h2>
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
        <span>Calibre password{servers.calibreHasPassword ? ' (stored)' : ''}</span>
        <input
          className="text-field"
          type="password"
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
        <span>Zotero API key{servers.zoteroHasKey ? ' (stored)' : ''}</span>
        <input
          className="text-field"
          type="password"
          value={zoteroApiKey}
          onChange={(event) => setZoteroApiKey(event.target.value)}
        />
      </label>
      <button className="btn btn--filled" disabled={busy} onClick={() => void saveServers()}>
        Save servers
      </button>

      <h2 className="section-title">Saved prompts</h2>
      <p className="screen__sub">Up to twelve; they appear as chips above the composer.</p>
      <div className="stack" style={{ marginTop: 12 }}>
        {prompts.map((prompt) => (
          <article key={prompt.id} className="card">
            <span className="card__title">{prompt.title}</span>
            <span className="card__meta">{prompt.body}</span>
            <button
              className="icon-btn"
              aria-label="Delete prompt"
              onClick={() => void deletePrompt(prompt)}
            >
              <span className="ms">delete</span>
            </button>
          </article>
        ))}
      </div>

      <div className="two-col" style={{ marginTop: 16 }}>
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
          <input
            className="text-field"
            value={newPromptBody}
            onChange={(event) => setNewPromptBody(event.target.value)}
          />
        </label>
      </div>
      <button className="btn btn--tonal" onClick={() => void addPrompt()}>
        Add prompt
      </button>

      <h2 className="section-title">Skills</h2>
      <p className="screen__sub">
        Install a skill from a marketplace, then run it against a document.
      </p>
      <label className="field" style={{ marginTop: 12 }}>
        <span>Marketplace URL</span>
        <input
          className="text-field"
          value={marketplaceUrl}
          onChange={(event) => setMarketplaceUrl(event.target.value)}
        />
      </label>
      <button className="btn btn--tonal" onClick={() => void browseSkills()}>
        Browse
      </button>
      {skillStatus !== null && <p className="screen__sub">{skillStatus}</p>}

      {skillsCatalog.length > 0 && (
        <div className="stack" style={{ marginTop: 12 }}>
          {skillsCatalog.map((skill) => (
            <article key={skill.id} className="card">
              <span className="card__title">{skill.name}</span>
              <span className="card__meta">{skill.description}</span>
              <button
                className="btn btn--text"
                disabled={skill.paid === true}
                onClick={() => void installSkill(skill)}
              >
                {skill.paid ? 'Paid' : 'Install'}
              </button>
            </article>
          ))}
        </div>
      )}

      {skills.length > 0 && (
        <>
          <h3 className="section-title" style={{ marginTop: 16 }}>
            Installed
          </h3>
          <div className="stack">
            {skills.map((skill) => (
              <article key={skill.id} className="card">
                <span className="card__title">{skill.name}</span>
                <span className="card__meta">{skill.enabled ? 'Enabled' : 'Disabled'}</span>
                <button className="btn btn--text" onClick={() => void toggleSkill(skill)}>
                  {skill.enabled ? 'Disable' : 'Enable'}
                </button>
                <button
                  className="icon-btn"
                  aria-label="Remove skill"
                  onClick={() => void uninstallSkill(skill)}
                >
                  <span className="ms">delete</span>
                </button>
              </article>
            ))}
          </div>
        </>
      )}
    </section>
  );
}
