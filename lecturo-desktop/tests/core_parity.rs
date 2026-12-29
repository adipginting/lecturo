//! Desktop core/application parity tests: schema v2 migration, prompts, skills,
//! provenance, settings, auto-compaction, title preservation and chat helpers.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use chrono::Utc;
use lecturo_desktop::application::{
    parse_catalog, render_skill, CatalogService, ChatService, HttpSkillCatalog, LibraryService,
    PromptsService, SettingsService, SkillService,
};
use lecturo_desktop::models::{
    provenance_key, Conversation, Document, DocumentFormat, Message, RunStatus, Skill,
};
use lecturo_desktop::paths::AppPaths;
use lecturo_desktop::ports::{
    ChatClient, ChatReply, ChatRequest, Chats, Documents, PromptRepository, ProvenanceRepository,
    SecretStore, SkillCatalog, SkillRepository,
};
use lecturo_desktop::secrets::{api_key_name, MemorySecretStore};
use lecturo_desktop::storage::SqliteStore;

fn temp_dir(name: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("lecturo-desktop-parity-{name}-{unique}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn temp_db(name: &str) -> (PathBuf, PathBuf) {
    let dir = temp_dir(name);
    let path = dir.join("lecturo.db");
    (dir, path)
}

struct FakeClient {
    queued: Mutex<VecDeque<Result<String, String>>>,
    fallback: Mutex<Result<String, String>>,
    requests: Mutex<Vec<ChatRequest>>,
}

impl FakeClient {
    fn replying(text: &str) -> Self {
        Self {
            queued: Mutex::new(VecDeque::new()),
            fallback: Mutex::new(Ok(text.to_owned())),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn failing(message: &str) -> Self {
        Self {
            queued: Mutex::new(VecDeque::new()),
            fallback: Mutex::new(Err(message.to_owned())),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn sequence(replies: Vec<Result<&str, &str>>) -> Self {
        let queued = replies
            .into_iter()
            .map(|reply| match reply {
                Ok(text) => Ok(text.to_owned()),
                Err(message) => Err(message.to_owned()),
            })
            .collect();
        Self {
            queued: Mutex::new(queued),
            fallback: Mutex::new(Err("unexpected provider call".to_owned())),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn requests(&self) -> Vec<ChatRequest> {
        self.requests.lock().expect("requests lock").clone()
    }
}

impl ChatClient for FakeClient {
    fn complete(&self, request: &ChatRequest) -> Result<ChatReply> {
        self.requests
            .lock()
            .expect("requests lock")
            .push(request.clone());
        let queued = self.queued.lock().expect("queued lock").pop_front();
        let reply = match queued {
            Some(reply) => reply,
            None => self.fallback.lock().expect("fallback lock").clone(),
        };
        match reply {
            Ok(text) => Ok(ChatReply {
                text,
                prompt_tokens: Some(12),
                completion_tokens: Some(4),
            }),
            Err(message) => Err(anyhow!("{message}")),
        }
    }
}

fn build_chat(client: Arc<FakeClient>, store: &Arc<SqliteStore>) -> ChatService {
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    secrets
        .set(&api_key_name("openai"), "sk-test")
        .expect("set api key");
    ChatService::new(store.clone(), store.clone(), secrets, client)
}

fn sample_document(id: &str, title: &str) -> Document {
    Document {
        id: id.to_owned(),
        title: title.to_owned(),
        format: DocumentFormat::Pdf,
        file_name: format!("{id}.pdf"),
        last_locator: None,
        updated_at: Utc::now(),
    }
}

const V1_SCHEMA: &str = r#"
CREATE TABLE documents(
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    format TEXT NOT NULL CHECK(format IN ('pdf','epub')),
    file_name TEXT NOT NULL,
    last_locator TEXT,
    updated_at TEXT NOT NULL
);
CREATE TABLE conversations(
    id TEXT PRIMARY KEY,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    title TEXT NOT NULL,
    excerpt_text TEXT NOT NULL DEFAULT '',
    locator TEXT NOT NULL DEFAULT '',
    context_image_path TEXT,
    provider TEXT NOT NULL,
    model TEXT NOT NULL DEFAULT '',
    system_prompt TEXT NOT NULL DEFAULT '',
    sent_at TEXT,
    last_prompt_tokens INTEGER,
    last_call_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE messages(
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK(role IN ('user','assistant')),
    text TEXT NOT NULL,
    is_summary INTEGER NOT NULL DEFAULT 0 CHECK(is_summary IN (0,1)),
    superseded INTEGER NOT NULL DEFAULT 0 CHECK(superseded IN (0,1)),
    image_path TEXT,
    created_at TEXT NOT NULL
);
CREATE TABLE settings(
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE provider_settings(
    provider TEXT PRIMARY KEY,
    base_url TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL DEFAULT '',
    context_budget INTEGER,
    credential_store TEXT NOT NULL DEFAULT 'os-secret-service',
    credential_updated_at TEXT,
    updated_at TEXT NOT NULL
);
"#;

#[test]
fn schema_v2_migrates_a_v1_database_and_is_idempotent() {
    assert_eq!(lecturo_desktop::storage::SCHEMA_VERSION, 2);
    let (dir, path) = temp_db("migrate");
    {
        let connection = rusqlite::Connection::open(&path).expect("open raw v1 db");
        connection
            .execute_batch(V1_SCHEMA)
            .expect("create v1 schema");
        connection
            .pragma_update(None, "user_version", 1)
            .expect("set v1");
        connection
            .execute(
                "INSERT INTO documents(id, title, format, file_name, last_locator, updated_at) \
                 VALUES ('doc-1', 'Old Book', 'pdf', 'doc-1.pdf', '3', '2026-01-01T00:00:00.000Z')",
                [],
            )
            .expect("insert v1 document");
        connection
            .execute(
                "INSERT INTO conversations(id, document_id, title, excerpt_text, locator, \
                 provider, model, system_prompt, created_at, updated_at) \
                 VALUES ('conv-1', 'doc-1', 'Old chat', 'Excerpt', '3', 'openai', \
                 'gpt-4o-mini', '', '2026-01-01T00:00:00.000Z', '2026-01-01T00:00:00.000Z')",
                [],
            )
            .expect("insert v1 conversation");
        connection
            .execute(
                "INSERT INTO messages(id, conversation_id, role, text, created_at) \
                 VALUES ('msg-1', 'conv-1', 'user', 'Hello', '2026-01-01T00:00:00.000Z')",
                [],
            )
            .expect("insert v1 message");
        connection
            .execute(
                "INSERT INTO settings(key, value) VALUES ('active_provider', 'openai')",
                [],
            )
            .expect("insert v1 setting");
    }

    {
        let store = Arc::new(SqliteStore::open(&path).expect("migrate v1 to v2"));
        assert_eq!(
            store.get("doc-1").expect("get doc").unwrap().title,
            "Old Book"
        );
        let conversation = store
            .get_conversation("conv-1")
            .expect("get conv")
            .expect("conversation exists");
        assert_eq!(conversation.title, "Old chat");
        assert!(conversation.prompt_id.is_none());
        assert_eq!(store.list_messages("conv-1").unwrap().len(), 1);
        assert_eq!(
            lecturo_desktop::ports::SettingsStore::get_setting(&*store, "active_provider")
                .unwrap()
                .as_deref(),
            Some("openai")
        );

        // The new tables are usable right after the migration.
        assert!(store.list_prompts().unwrap().is_empty());
        assert!(store.list_skills().unwrap().is_empty());
        assert!(store.provenance_keys().unwrap().is_empty());

        let prompts = PromptsService::new(store.clone());
        let prompt = prompts.add("Tone", "Be terse.").unwrap();
        let client = Arc::new(FakeClient::replying("answer"));
        let chat = build_chat(client, &store).with_prompts(store.clone());
        let draft = chat
            .create_draft_with_prompt(
                Some("doc-1"),
                Some("Excerpt"),
                None,
                "3",
                "openai",
                Some(&prompt.id),
            )
            .expect("create prompt-linked draft");
        assert_eq!(draft.prompt_id.as_deref(), Some(prompt.id.as_str()));
        assert_eq!(draft.system_prompt, "Be terse.");
        assert_eq!(
            store
                .get_conversation(&draft.id)
                .unwrap()
                .unwrap()
                .prompt_id
                .as_deref(),
            Some(prompt.id.as_str())
        );
    }

    // Re-opening a v2 database does not try to migrate again.
    let reopened = SqliteStore::open(&path).expect("reopen v2 database");
    assert_eq!(reopened.list_messages("conv-1").unwrap().len(), 1);
    drop(reopened);

    let connection = rusqlite::Connection::open(&path).expect("open migrated db");
    let version: i64 = connection
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .expect("user_version");
    assert_eq!(version, 2);
    let mut statement = connection
        .prepare("PRAGMA table_info(conversations)")
        .expect("table_info");
    let columns: Vec<String> = statement
        .query_map([], |row| row.get::<_, String>(1))
        .expect("columns")
        .collect::<rusqlite::Result<Vec<_>>>()
        .expect("read columns");
    assert!(columns.iter().any(|column| column == "prompt_id"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn prompts_service_crud_validates_trims_and_caps_at_twelve() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let prompts = PromptsService::new(store.clone());
    assert_eq!(prompts.cap(), 12);

    let created = prompts
        .add("  Tone  ", "  Be brief.  ")
        .expect("add prompt");
    assert_eq!(created.title, "Tone");
    assert_eq!(created.body, "Be brief.");
    assert_eq!(created.created_at, created.updated_at);
    assert_eq!(prompts.list().unwrap().len(), 1);
    assert_eq!(prompts.get(&created.id).unwrap().unwrap().body, "Be brief.");
    assert!(prompts.get("missing").unwrap().is_none());

    assert!(
        format!("{:#}", prompts.add("   ", "body").expect_err("blank title"))
            .contains("empty_prompt")
    );
    assert!(
        format!("{:#}", prompts.add("title", "  ").expect_err("blank body"))
            .contains("empty_prompt")
    );
    assert!(format!(
        "{:#}",
        prompts
            .update(&created.id, "title", " ")
            .expect_err("blank update")
    )
    .contains("empty_prompt"));

    let updated = prompts
        .update(&created.id, "  Style  ", "  Be kind.  ")
        .expect("update")
        .expect("prompt exists");
    assert_eq!(updated.title, "Style");
    assert_eq!(updated.body, "Be kind.");
    assert!(prompts
        .update("missing", "Title", "Body")
        .expect("no-op update")
        .is_none());

    for index in 2..=12 {
        prompts
            .add(&format!("Prompt {index:02}"), "Body")
            .expect("add under cap");
    }
    assert_eq!(prompts.list().unwrap().len(), 12);
    let over = prompts
        .add("Thirteenth", "Body")
        .expect_err("thirteenth refused");
    assert!(
        format!("{over:#}").contains("prompt_cap_reached"),
        "{over:#}"
    );

    prompts.delete(&created.id).expect("delete");
    assert_eq!(prompts.list().unwrap().len(), 11);
    prompts
        .add("Replacement", "Body")
        .expect("room after delete");
    assert_eq!(prompts.list().unwrap().len(), 12);
}

#[test]
fn chat_preserves_a_user_title_and_names_untitled_drafts() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let client = Arc::new(FakeClient::replying("the answer"));
    let chat = build_chat(client, &store);

    let draft = chat
        .create_draft(None, Some("Hello"), None, "1", "openai")
        .unwrap();
    assert!(chat.rename(&draft.id, "   ").unwrap().is_none());
    let renamed = chat
        .rename(&draft.id, "  My  own  title ")
        .unwrap()
        .unwrap();
    assert_eq!(renamed.title, "My own title");
    let outcome = chat
        .send(&draft.id, "openai", "What does this mean?")
        .unwrap();
    assert!(outcome.error.is_none());
    assert!(outcome.became_sent);
    assert_eq!(outcome.title, "My own title");
    assert_eq!(
        store.get_conversation(&draft.id).unwrap().unwrap().title,
        "My own title"
    );

    let untitled = chat
        .create_draft(None, Some("Hello"), None, "1", "openai")
        .unwrap();
    let named = chat
        .send(&untitled.id, "openai", "  What is   this about?")
        .unwrap();
    assert_eq!(named.title, "What is this about?");
    assert_eq!(
        store.get_conversation(&untitled.id).unwrap().unwrap().title,
        "What is this about?"
    );
}

#[test]
fn chat_service_allows_anthropic_without_the_old_slice_bail() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let client = Arc::new(FakeClient::replying("hello"));
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    secrets
        .set(&api_key_name("anthropic"), "sk-ant-test")
        .unwrap();
    let chat = ChatService::new(store.clone(), store.clone(), secrets, client.clone());
    let draft = chat
        .create_draft(None, Some("Excerpt"), None, "1", "anthropic")
        .unwrap();
    let outcome = chat.send(&draft.id, "anthropic", "Hello").unwrap();
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    let request = &client.requests()[0];
    assert_eq!(request.base_url, "https://api.anthropic.com");
    assert_eq!(request.model, "claude-sonnet-4-5");
    assert_eq!(request.api_key, "sk-ant-test");
}

#[test]
fn chat_auto_compacts_before_sending_over_budget_and_survives_failed_compaction() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let settings = SettingsService::new(store.clone());
    let mut config = settings.provider_config("openai").unwrap();
    config.context_budget = Some(40);
    settings.save_provider_config(&config, None).unwrap();

    let client = Arc::new(FakeClient::replying("answer"));
    let chat = build_chat(client.clone(), &store);
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .unwrap();
    for index in 0..4 {
        let text = format!("turn {index} with enough words to cross the tiny budget");
        let message = if index % 2 == 0 {
            Message::user(&draft.id, &text, Utc::now())
        } else {
            Message::assistant(&draft.id, &text, Utc::now())
        };
        store.insert_message(&message).unwrap();
    }
    let sent = chat
        .send(&draft.id, "openai", "A new question")
        .expect("send");
    assert!(sent.error.is_none());
    let requests = client.requests();
    assert_eq!(requests.len(), 2, "summary call then answer call");
    assert!(requests[0]
        .system_prompt
        .contains("Summarize the conversation"));
    assert_eq!(requests[0].history.len(), 4);
    assert_eq!(requests[1].history.len(), 2);
    assert!(requests[1].history[0].is_summary);
    assert_eq!(requests[1].history[1].text, "A new question");
    let messages = store.list_messages(&draft.id).unwrap();
    assert_eq!(
        messages.iter().filter(|message| message.superseded).count(),
        4
    );
    assert_eq!(
        messages.iter().filter(|message| message.is_summary).count(),
        1
    );
    assert_eq!(messages.last().unwrap().text, "answer");

    // A failed summarising call is swallowed: the send proceeds and the user
    // turn survives.
    let failing_compaction_store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let failing_settings = SettingsService::new(failing_compaction_store.clone());
    let mut failing_config = failing_settings.provider_config("openai").unwrap();
    failing_config.context_budget = Some(40);
    failing_settings
        .save_provider_config(&failing_config, None)
        .unwrap();
    let sequence = Arc::new(FakeClient::sequence(vec![
        Err("operation timed out"),
        Ok("final answer"),
    ]));
    let failing_chat = build_chat(sequence.clone(), &failing_compaction_store);
    let draft = failing_chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .unwrap();
    for index in 0..4 {
        let text = format!("turn {index} with enough words to cross the tiny budget");
        let message = if index % 2 == 0 {
            Message::user(&draft.id, &text, Utc::now())
        } else {
            Message::assistant(&draft.id, &text, Utc::now())
        };
        failing_compaction_store.insert_message(&message).unwrap();
    }
    let outcome = failing_chat
        .send(&draft.id, "openai", "Still send me")
        .expect("send outcome");
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    assert_eq!(
        outcome.assistant.expect("assistant reply").text,
        "final answer"
    );
    assert_eq!(sequence.requests().len(), 2);
    let messages = failing_compaction_store.list_messages(&draft.id).unwrap();
    assert_eq!(
        messages.iter().filter(|message| message.is_summary).count(),
        0
    );
    assert!(messages
        .iter()
        .any(|message| message.text == "Still send me"));
}

#[test]
fn prompt_chip_snapshots_its_body_and_falls_back_to_the_prompt_repository() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let prompts = PromptsService::new(store.clone());
    let prompt = prompts.add("Tone", "Be terse.").unwrap();
    let client = Arc::new(FakeClient::replying("answer"));
    let chat = build_chat(client.clone(), &store).with_prompts(store.clone());

    let draft = chat
        .create_draft_with_prompt(None, Some("Passage"), None, "1", "openai", Some(&prompt.id))
        .unwrap();
    assert_eq!(draft.prompt_id.as_deref(), Some(prompt.id.as_str()));
    assert_eq!(draft.system_prompt, "Be terse.");
    prompts.update(&prompt.id, "Tone", "Be very kind.").unwrap();
    let sent = chat.send(&draft.id, "openai", "Question").unwrap();
    assert!(sent.error.is_none());
    let request = client.requests().last().unwrap().clone();
    assert!(request.system_prompt.contains("Be terse."));
    assert!(!request.system_prompt.contains("Be very kind."));
    assert!(request.system_prompt.contains("Passage"));

    let fallback = prompts.add("Fallback", "Be explicit.").unwrap();
    let mut legacy = Conversation::draft(
        None,
        Some("Passage"),
        "1",
        None,
        "openai",
        "gpt-4o-mini",
        "",
        Utc::now(),
    );
    legacy.prompt_id = Some(fallback.id.clone());
    store.insert_conversation(&legacy).unwrap();
    let system_prompt = chat.system_prompt_for(&legacy);
    assert!(system_prompt.contains("Be explicit."));
    assert!(system_prompt.contains("Passage"));
}

#[test]
fn settings_roundtrip_threshold_math_vision_and_api_keys() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let secrets = Arc::new(MemorySecretStore::new());
    let settings = SettingsService::new(store.clone()).with_secrets(secrets.clone());

    let loaded = settings.load().unwrap();
    assert_eq!(loaded.active_provider, "deepseek");
    assert!(loaded.context_threshold.is_none());
    assert!(loaded.typeset_formulas);
    assert!(loaded.glass_effects);
    assert!(loaded.vision_overrides.is_empty());
    assert_eq!(loaded.zotero_base_url, "https://api.zotero.org");
    assert!(loaded.calibre_url.is_none());
    assert!(loaded.marketplace_url.is_none());
    let device_id = loaded.device_id.clone();
    assert!(!device_id.is_empty());
    assert_eq!(settings.load().unwrap().device_id, device_id);

    settings.set_context_threshold(Some(2048)).unwrap();
    assert_eq!(settings.load().unwrap().context_threshold, Some(2048));
    settings.set_context_threshold(Some(0)).unwrap();
    assert_eq!(settings.load().unwrap().context_threshold, None);
    settings.set_context_threshold(Some(-5)).unwrap();
    assert_eq!(settings.load().unwrap().context_threshold, None);
    settings.set_context_threshold(None).unwrap();
    assert_eq!(settings.load().unwrap().context_threshold, None);

    settings.set_typeset_formulas(false).unwrap();
    assert!(!settings.load().unwrap().typeset_formulas);
    settings.set_typeset_formulas(true).unwrap();
    assert!(settings.load().unwrap().typeset_formulas);

    // Glass effects / Reduce transparency persists independently of the rest.
    assert!(settings.load().unwrap().glass_effects);
    settings.set_glass_effects(false).unwrap();
    assert!(!settings.load().unwrap().glass_effects);
    settings.set_glass_effects(true).unwrap();
    assert!(settings.load().unwrap().glass_effects);

    let overrides = HashMap::from([("openai/gpt-4o".to_owned(), false)]);
    settings.set_vision_overrides(&overrides).unwrap();
    assert_eq!(settings.load().unwrap().vision_overrides, overrides);

    settings
        .set_calibre_url(Some("  http://calibre.local  "))
        .unwrap();
    settings.set_calibre_username(Some(" reader ")).unwrap();
    settings.set_zotero_user_id(Some(" 42 ")).unwrap();
    settings.set_zotero_base_url("").unwrap();
    settings
        .set_marketplace_url(Some(" https://skills.example/catalog.json "))
        .unwrap();
    settings.set_active_provider("kimi").unwrap();
    let loaded = settings.load().unwrap();
    assert_eq!(loaded.calibre_url.as_deref(), Some("http://calibre.local"));
    assert_eq!(loaded.calibre_username.as_deref(), Some("reader"));
    assert_eq!(loaded.zotero_user_id.as_deref(), Some("42"));
    assert_eq!(loaded.zotero_base_url, "https://api.zotero.org");
    assert_eq!(
        loaded.marketplace_url.as_deref(),
        Some("https://skills.example/catalog.json")
    );
    assert_eq!(loaded.active_provider, "kimi");

    let mut config = settings.provider_config("openai").unwrap();
    config.base_url = "http://localhost:1234".into();
    config.model = "custom-model".into();
    config.context_budget = Some(4096);
    settings.save_provider_config(&config, None).unwrap();
    let stored = settings.load().unwrap();
    let openai = stored.provider("openai").expect("openai config");
    assert_eq!(openai.base_url, "http://localhost:1234");
    assert_eq!(openai.model, "custom-model");
    assert_eq!(openai.context_budget, Some(4096));

    let mut to_save = settings.load().unwrap();
    to_save.active_provider = "openai".into();
    to_save.context_threshold = Some(777);
    to_save.typeset_formulas = false;
    to_save.glass_effects = false;
    to_save.calibre_url = Some("http://calibre2.local".into());
    to_save.marketplace_url = Some("https://skills2.example/catalog.json".into());
    to_save.vision_overrides.insert("kimi/k2".into(), true);
    if let Some(kimi) = to_save
        .providers
        .iter_mut()
        .find(|config| config.provider == "kimi")
    {
        kimi.model = "moonshot-v1-32k".into();
        kimi.context_budget = Some(1234);
    }
    settings.save(&to_save).unwrap();
    let reloaded = settings.load().unwrap();
    assert_eq!(reloaded.active_provider, "openai");
    assert_eq!(reloaded.context_threshold, Some(777));
    assert!(!reloaded.typeset_formulas);
    assert!(!reloaded.glass_effects);
    assert_eq!(
        reloaded.calibre_url.as_deref(),
        Some("http://calibre2.local")
    );
    assert_eq!(
        reloaded.marketplace_url.as_deref(),
        Some("https://skills2.example/catalog.json")
    );
    assert_eq!(
        reloaded.vision_overrides.get("kimi/k2").copied(),
        Some(true)
    );
    let kimi = reloaded.provider("kimi").expect("kimi config");
    assert_eq!(kimi.model, "moonshot-v1-32k");
    assert_eq!(kimi.context_budget, Some(1234));
    assert_eq!(reloaded.device_id, device_id);

    assert!(settings.api_key("openai").unwrap().is_none());
    assert!(!settings.has_api_key("openai").unwrap());
    settings.set_api_key("openai", "  sk-live  ").unwrap();
    assert_eq!(
        secrets.get(&api_key_name("openai")).unwrap().as_deref(),
        Some("sk-live")
    );
    assert_eq!(
        settings.api_key("openai").unwrap().as_deref(),
        Some("sk-live")
    );
    assert!(settings.has_api_key("openai").unwrap());
    settings.set_api_key("openai", "   ").unwrap();
    assert!(settings.api_key("openai").unwrap().is_none());
    settings.set_api_key("openai", "sk-again").unwrap();
    settings.clear_api_key("openai").unwrap();
    assert!(!settings.has_api_key("openai").unwrap());
}

#[test]
fn skill_catalog_parses_canonical_and_legacy_manifests() {
    assert_eq!(
        render_skill("About {{excerpt}} in {{book}}", "the book", Some("a line")),
        "About a line in the book"
    );
    let missing_excerpt = render_skill("About {{excerpt}} in {{book}}", "the book", None);
    assert!(!missing_excerpt.contains("{{excerpt}}"));
    assert!(missing_excerpt.contains("the book"));
    assert_eq!(
        render_skill("Do the thing", "the book", None),
        "Do the thing\n\nthe book"
    );
    assert_eq!(
        render_skill("Line one\n\n\n\nLine two {{book}}", "book", None),
        "Line one\n\nLine two book"
    );

    let catalog = parse_catalog(
        r#"{"skills":[
            {"id":" full ","name":" Full ","description":" Desc ","author":" Ada ",
             "version":" 2 ","scope":" Message ","trigger":" ON-SAVE ",
             "template":" Do {{book}} ","price":" $5 "},
            {"id":"legacy","name":"Legacy","prompt":" Be brief. "},
            {"id":"no-template","name":"No template"},
            {"name":"No id","template":"x"},
            {"id":"bad-price","name":"Bad","template":"x","price":5}
        ]}"#,
    )
    .expect("parse envelope");
    assert_eq!(catalog.len(), 2);
    let full = &catalog[0];
    assert_eq!(full.skill_id, "full");
    assert_eq!(full.name, "Full");
    assert_eq!(full.description, "Desc");
    assert_eq!(full.author.as_deref(), Some("Ada"));
    assert_eq!(full.version, "2");
    assert_eq!(full.scope, "message");
    assert_eq!(full.trigger, "on-save");
    assert_eq!(full.template, "Do {{book}}");
    assert_eq!(full.price.as_deref(), Some("$5"));
    assert!(full.is_paid());
    assert_eq!(full.meta(), "Ada · 2");
    let legacy = &catalog[1];
    assert_eq!(legacy.template, "Be brief.");
    assert_eq!(legacy.scope, "book");
    assert_eq!(legacy.trigger, "manual");
    assert!(legacy.author.is_none());
    assert!(!legacy.is_paid());

    let bare = parse_catalog(r#"[{"id":"free","name":"Free","template":"T","price":"free"}]"#)
        .expect("parse bare array");
    assert_eq!(bare.len(), 1);
    assert!(!bare[0].is_paid());
    assert!(parse_catalog("{}").unwrap().is_empty());
    assert!(parse_catalog("[]").unwrap().is_empty());
    assert!(parse_catalog("not json").is_err());
    assert!(parse_catalog(r#"{"skills":"nope"}"#).is_err());
}

#[test]
fn skills_install_enable_refuse_paid_and_run_into_sent_conversations() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    store.insert(&sample_document("doc-1", "A Book")).unwrap();
    let client = Arc::new(FakeClient::replying("the insight"));
    let chat = Arc::new(build_chat(client.clone(), &store));
    let skills = SkillService::new(store.clone(), chat);
    let catalog = parse_catalog(
        r#"{"skills":[
            {"id":"paid","name":"Paid Skill","template":"Do {{book}}","price":"$5"},
            {"id":"legacy","name":"Legacy","prompt":"Summarise {{book}}"}
        ]}"#,
    )
    .unwrap();
    let paid_remote = &catalog[0];
    let free_remote = &catalog[1];

    skills.install(paid_remote).unwrap();
    skills.install(free_remote).unwrap();
    assert_eq!(skills.list_installed().unwrap().len(), 2);
    assert!(skills.get_installed("paid").unwrap().unwrap().is_paid());
    assert!(!skills.get_installed("legacy").unwrap().unwrap().is_paid());

    skills.set_enabled("paid", false).unwrap();
    assert!(!skills.get_installed("paid").unwrap().unwrap().enabled);
    let mut republished = paid_remote.clone();
    republished.version = "2".into();
    skills.install(&republished).unwrap();
    let still_disabled = skills.get_installed("paid").unwrap().unwrap();
    assert_eq!(still_disabled.version, "2");
    assert!(
        !still_disabled.enabled,
        "reinstall keeps the reader's enabled choice"
    );
    skills.set_enabled("paid", true).unwrap();

    let document = store.get("doc-1").unwrap().unwrap();
    let paid = skills.get_installed("paid").unwrap().unwrap();
    let refusal = skills
        .run(&document, &paid, "context", "openai")
        .expect_err("paid skill must refuse");
    assert!(format!("{refusal:#}").contains("paid skill"));
    assert!(skills.list_runs(Some("doc-1")).unwrap().is_empty());

    let free = skills.get_installed("legacy").unwrap().unwrap();
    let conversation_id = skills
        .run(&document, &free, "Once upon a time.", "openai")
        .expect("run free skill");
    let conversation = store
        .get_conversation(&conversation_id)
        .unwrap()
        .expect("conversation exists");
    assert!(!conversation.is_draft());
    assert_eq!(conversation.title, "Legacy · A Book");
    assert_eq!(conversation.excerpt_text, "Once upon a time.");
    assert_eq!(conversation.system_prompt, "Summarise {{book}}");
    assert_eq!(conversation.document_id.as_deref(), Some("doc-1"));
    assert_eq!(conversation.locator, "");
    let messages = store.list_messages(&conversation_id).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].role, lecturo_domain::MessageRole::Assistant);
    assert_eq!(messages[0].text, "the insight");

    let runs = skills.list_runs(Some("doc-1")).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, RunStatus::Done);
    assert_eq!(runs[0].skill_id, "legacy");
    assert_eq!(runs[0].skill_name, "Legacy");
    assert_eq!(runs[0].result, "the insight");
    assert_eq!(runs[0].error, "");
    assert!(skills.list_runs(Some("other-doc")).unwrap().is_empty());

    let request = client.requests().last().unwrap().clone();
    assert_eq!(request.history.len(), 1);
    assert_eq!(request.history[0].text, "Summarise Once upon a time.");
    assert_eq!(request.system_prompt, "");

    // A failed provider call records the failed run and returns the error.
    let fail_store = Arc::new(SqliteStore::open_in_memory().unwrap());
    fail_store
        .insert(&sample_document("doc-1", "A Book"))
        .unwrap();
    let fail_client = Arc::new(FakeClient::failing("upstream exploded"));
    let fail_chat = Arc::new(build_chat(fail_client, &fail_store));
    let fail_skills = SkillService::new(fail_store.clone(), fail_chat);
    fail_skills.install(free_remote).unwrap();
    let document = fail_store.get("doc-1").unwrap().unwrap();
    let free = fail_skills.get_installed("legacy").unwrap().unwrap();
    let error = fail_skills
        .run(&document, &free, "context", "openai")
        .expect_err("provider failure");
    assert!(format!("{error:#}").contains("upstream exploded"));
    let runs = fail_skills.list_runs(Some("doc-1")).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, RunStatus::Failed);
    assert_eq!(runs[0].result, "");
    assert!(runs[0].error.contains("upstream exploded"));
    // The conversation row was created before the call (C# runs records it).
    assert_eq!(fail_store.list_conversations().unwrap().len(), 1);

    skills.uninstall("legacy").unwrap();
    assert!(skills.get_installed("legacy").unwrap().is_none());
}

#[test]
fn legacy_skill_run_error_status_reads_as_failed() {
    let (dir, path) = temp_db("legacy-run");
    let document = sample_document("doc-1", "A Book");
    {
        let store = SqliteStore::open(&path).unwrap();
        store.insert(&document).unwrap();
        let skill = Skill {
            id: "row-1".into(),
            skill_id: "legacy".into(),
            name: "Legacy".into(),
            description: String::new(),
            author: String::new(),
            version: "1".into(),
            scope: "book".into(),
            trigger: "manual".into(),
            template: "Do {{book}}".into(),
            price: String::new(),
            enabled: true,
            installed_at: Utc::now(),
        };
        let run = lecturo_desktop::models::SkillRun {
            id: "run-1".into(),
            skill_id: skill.skill_id,
            skill_name: skill.name,
            document_id: Some(document.id.clone()),
            status: RunStatus::Running,
            result: String::new(),
            error: String::new(),
            created_at: Utc::now(),
        };
        store.insert_skill_run(&run).unwrap();
    }
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute(
                "UPDATE skill_runs SET status = 'error', error = 'old failure' WHERE id = 'run-1'",
                [],
            )
            .unwrap();
    }
    let store = SqliteStore::open(&path).unwrap();
    let runs = store.list_skill_runs(Some("doc-1")).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, RunStatus::Failed);
    assert_eq!(runs[0].error, "old failure");
    drop(store);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn http_skill_catalog_fetches_a_catalog_over_http() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock catalog");
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 512];
        loop {
            let read = stream.read(&mut chunk).expect("read request");
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
            if buffer.windows(4).any(|window| window == b"\r\n\r\n") {
                break;
            }
        }
        let request = String::from_utf8_lossy(&buffer);
        assert!(request.contains("GET /catalog.json HTTP/1.1"), "{request}");
        let body = r#"{"skills":[{"id":"fetched","name":"Fetched","template":"Do {{book}}"}]}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    let catalog = HttpSkillCatalog::new();
    let url = format!("http://{address}/catalog.json");
    let skills = SkillCatalog::fetch(&catalog, &url).expect("fetch catalog");
    server.join().unwrap();
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].skill_id, "fetched");
    assert!(catalog.fetch_url("   ").is_err());
}

#[test]
fn provenance_links_list_and_cascade_and_library_helpers() {
    let dir = temp_dir("provenance");
    let paths = AppPaths::new(dir.clone());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let library = Arc::new(LibraryService::new(store.clone(), paths.clone()));

    let sniffed = library
        .import_downloaded(" Test Book ", b"%PDF-1.7\n", Some(DocumentFormat::Epub))
        .expect("import downloaded bytes");
    assert_eq!(sniffed.format, DocumentFormat::Pdf);
    assert_eq!(sniffed.title, "Test Book");
    assert!(library.document_exists(&sniffed));
    assert!(!library.is_missing(&sniffed));

    let catalog = CatalogService::new(store.clone(), library.clone());
    let linked = catalog
        .import_downloaded(
            "calibre",
            "book:pdf",
            "https://example.org/book.pdf",
            "Linked Book",
            b"%PDF-1.7\n",
            Some(DocumentFormat::Pdf),
        )
        .expect("import with provenance");
    assert_eq!(
        catalog
            .find_document_id("calibre", "book:pdf")
            .unwrap()
            .as_deref(),
        Some(linked.id.as_str())
    );
    let keys = catalog.downloaded_keys().unwrap();
    assert!(keys.contains(&provenance_key("calibre", "book:pdf")));
    let links = catalog.list_for_document(&linked.id).unwrap();
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].source, "calibre");
    assert_eq!(links[0].remote_id, "book:pdf");
    assert_eq!(links[0].url, "https://example.org/book.pdf");
    assert_eq!(links[0].title, "Linked Book");
    assert_eq!(catalog.list().unwrap().len(), 1);

    // The fetch seam: bytes win over the URL/name, then content type, then URL
    // extension, and non-documents are refused.
    let from_bytes = library
        .import_url_bytes(
            b"%PDF-1.7\n",
            "https://example.org/book.txt",
            Some("text/plain"),
            Some("book.txt"),
        )
        .expect("bytes win");
    assert_eq!(from_bytes.format, DocumentFormat::Pdf);
    assert_eq!(from_bytes.title, "book");
    let from_content_type = library
        .import_url_bytes(
            b"not magic bytes",
            "https://example.org/download",
            Some("application/epub+zip"),
            None,
        )
        .expect("content type fallback");
    assert_eq!(from_content_type.format, DocumentFormat::Epub);
    let from_extension = library
        .import_url_bytes(
            b"junk bytes",
            "https://example.org/files/My%20Book.epub?x=1",
            Some("application/octet-stream"),
            None,
        )
        .expect("URL extension fallback");
    assert_eq!(from_extension.format, DocumentFormat::Epub);
    assert_eq!(from_extension.title, "My Book");
    let refused = library
        .import_url_bytes(
            b"<html>nothing</html>",
            "https://example.org/page",
            Some("text/html"),
            None,
        )
        .expect_err("not a book");
    assert!(format!("{refused:#}").contains("did not return a document"));
    let refused_download = library
        .import_downloaded("x", b"<html>", None)
        .expect_err("not a book");
    assert!(format!("{refused_download:#}").contains("not a PDF or EPUB"));

    // Missing files are reported, and deletion removes the local copy and row.
    std::fs::remove_file(library.document_path(&from_bytes)).unwrap();
    assert!(library.is_missing(&from_bytes));
    let missing: Vec<String> = library
        .missing_documents()
        .unwrap()
        .into_iter()
        .map(|document| document.id)
        .collect();
    assert!(missing.contains(&from_bytes.id));
    assert!(library.delete_by_id(&from_bytes.id).unwrap());
    assert!(library.get(&from_bytes.id).unwrap().is_none());
    assert!(!library.delete_by_id(&from_bytes.id).unwrap());

    // Deleting a document cascades its provenance rows.
    library.delete(&linked).unwrap();
    assert!(!catalog
        .downloaded_keys()
        .unwrap()
        .contains(&provenance_key("calibre", "book:pdf")));
    assert!(catalog.list_for_document(&linked.id).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn open_conversation_helpers_find_and_append_for_a_document() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    store.insert(&sample_document("doc-1", "A Book")).unwrap();
    let client = Arc::new(FakeClient::replying("answer"));
    let chat = build_chat(client.clone(), &store);

    assert!(chat.draft_for_document("doc-1").unwrap().is_none());
    assert!(chat.active_for_document("doc-1").unwrap().is_none());
    assert!(chat
        .append_excerpt_to_open_conversation("doc-1", "another passage", "openai")
        .unwrap()
        .is_none());
    assert!(chat
        .append_image_to_open_conversation("doc-1", "/tmp/shot.png")
        .unwrap()
        .is_none());

    let draft = chat
        .create_draft(Some("doc-1"), Some("First passage"), None, "1", "openai")
        .unwrap();
    assert_eq!(
        chat.draft_for_document("doc-1").unwrap().unwrap().id,
        draft.id
    );
    assert!(chat.active_for_document("doc-1").unwrap().is_none());
    let sent = chat.send(&draft.id, "openai", "First question").unwrap();
    assert!(sent.error.is_none());
    assert!(chat.draft_for_document("doc-1").unwrap().is_none());
    assert_eq!(
        chat.active_for_document("doc-1").unwrap().unwrap().id,
        draft.id
    );

    let appended = chat
        .append_excerpt_to_open_conversation("doc-1", "Second passage", "openai")
        .unwrap()
        .expect("open conversation");
    assert!(appended.error.is_none());
    assert_eq!(appended.user.text, "Second passage");
    assert_eq!(
        store.list_messages(&draft.id).unwrap().len(),
        4,
        "first exchange plus appended exchange"
    );
    let image_message = chat
        .append_image_to_open_conversation("doc-1", "/tmp/shot.png")
        .unwrap()
        .expect("open conversation");
    assert_eq!(image_message.image_path.as_deref(), Some("/tmp/shot.png"));
    assert_eq!(image_message.role, lecturo_domain::MessageRole::User);
    assert_eq!(store.list_messages(&draft.id).unwrap().len(), 5);

    let second_draft = chat
        .create_draft(Some("doc-1"), Some("Third passage"), None, "2", "openai")
        .unwrap();
    assert_eq!(
        chat.draft_for_document("doc-1").unwrap().unwrap().id,
        second_draft.id
    );
    assert_eq!(
        chat.active_for_document("doc-1").unwrap().unwrap().id,
        draft.id
    );
}

#[test]
fn catalog_catalog_service_lists_and_links_without_importing_twice() {
    let dir = temp_dir("catalog-service");
    let paths = AppPaths::new(dir.clone());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let library = Arc::new(LibraryService::new(store.clone(), paths));
    let catalog = CatalogService::new(store.clone(), library.clone());
    let document = catalog
        .import_downloaded(
            "zotero",
            "zot-1",
            "https://api.zotero.org/items/1",
            "Zotero Book",
            b"%PDF-1.7\n",
            None,
        )
        .unwrap();
    assert_eq!(catalog.list_for_document(&document.id).unwrap().len(), 1);
    let link_id = catalog
        .link(
            &document.id,
            "zotero",
            "zot-2",
            "https://api.zotero.org/items/2",
            "Second link",
        )
        .unwrap();
    assert!(!link_id.is_empty());
    assert_eq!(
        catalog
            .find_document_id("zotero", "zot-2")
            .unwrap()
            .as_deref(),
        Some(document.id.as_str())
    );
    assert_eq!(catalog.list_for_document("missing").unwrap().len(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}
