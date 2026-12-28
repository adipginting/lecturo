//! SQLite adapter for the slice's persistence ports.
//!
//! Hand-written SQL, a baseline schema (`PRAGMA user_version = 1`) kept intact
//! for existing data, and an idempotent v2 migration adding prompts, skills,
//! skill runs, document provenance and conversation prompt links. UUIDv7 primary
//! keys are minted by the repositories. The file lives in the slice's own data
//! directory, so the C# application's database is never opened or changed.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{
    format_time, parse_time, provenance_key, provider_ids_in_order, Conversation, Document,
    DocumentFormat, DocumentSource, Message, Prompt, ProviderConfig, RemoteSkill, RunStatus, Skill,
    SkillRun,
};
use crate::ports::{
    Chats, Documents, PromptRepository, ProvenanceRepository, SettingsStore, SkillRepository,
};

pub const SCHEMA_VERSION: i64 = 2;

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS documents(
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    format TEXT NOT NULL CHECK(format IN ('pdf','epub')),
    file_name TEXT NOT NULL,
    last_locator TEXT,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS conversations(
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
CREATE INDEX IF NOT EXISTS idx_conversations_document ON conversations(document_id, updated_at);
CREATE INDEX IF NOT EXISTS idx_conversations_sent ON conversations(sent_at);
CREATE TABLE IF NOT EXISTS messages(
    id TEXT PRIMARY KEY,
    conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role TEXT NOT NULL CHECK(role IN ('user','assistant')),
    text TEXT NOT NULL,
    is_summary INTEGER NOT NULL DEFAULT 0 CHECK(is_summary IN (0,1)),
    superseded INTEGER NOT NULL DEFAULT 0 CHECK(superseded IN (0,1)),
    image_path TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_messages_conversation ON messages(conversation_id, created_at);
CREATE TABLE IF NOT EXISTS settings(
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS provider_settings(
    provider TEXT PRIMARY KEY,
    base_url TEXT NOT NULL DEFAULT '',
    model TEXT NOT NULL DEFAULT '',
    context_budget INTEGER,
    credential_store TEXT NOT NULL DEFAULT 'os-secret-service',
    credential_updated_at TEXT,
    updated_at TEXT NOT NULL
);
"#;

/// Migration 2: prompts, skills, skill runs, provenance, and conversation prompt
/// links. `CREATE TABLE IF NOT EXISTS` and the column check in [`migrate`] make
/// it safe to re-run on a database left between versions.
const MIGRATION_2: &str = r#"
CREATE TABLE IF NOT EXISTS prompts(
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_prompts_title ON prompts(title COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS skills(
    id TEXT PRIMARY KEY,
    skill_id TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    author TEXT NOT NULL DEFAULT '',
    version TEXT NOT NULL DEFAULT '',
    scope TEXT NOT NULL DEFAULT 'book',
    trigger TEXT NOT NULL DEFAULT 'manual',
    template TEXT NOT NULL DEFAULT '',
    price TEXT NOT NULL DEFAULT '',
    enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
    installed_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_skills_name ON skills(name COLLATE NOCASE);
CREATE TABLE IF NOT EXISTS skill_runs(
    id TEXT PRIMARY KEY,
    document_id TEXT REFERENCES documents(id) ON DELETE SET NULL,
    skill_id TEXT NOT NULL,
    skill_name TEXT NOT NULL,
    status TEXT NOT NULL CHECK(status IN ('running','done','failed','error')),
    result TEXT NOT NULL DEFAULT '',
    error TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_skill_runs_document
    ON skill_runs(document_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_skill_runs_created ON skill_runs(created_at DESC);
CREATE TABLE IF NOT EXISTS document_sources(
    id TEXT PRIMARY KEY,
    document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
    source TEXT NOT NULL,
    remote_id TEXT NOT NULL,
    url TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_document_sources_remote
    ON document_sources(source, remote_id);
CREATE INDEX IF NOT EXISTS idx_document_sources_document
    ON document_sources(document_id);
"#;

const MIGRATION_2_CONVERSATIONS_PROMPT_ID: &str = "\
ALTER TABLE conversations ADD COLUMN prompt_id TEXT REFERENCES prompts(id) ON DELETE SET NULL";

const MIGRATION_2_INDEXES: &str =
    "CREATE INDEX IF NOT EXISTS idx_conversations_prompt ON conversations(prompt_id);";

/// SQLite-backed repositories for documents, chats and settings.
pub struct SqliteStore {
    connection: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let connection =
            Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        Self::from_connection(connection, true)
    }

    pub fn open_in_memory() -> Result<Self> {
        let connection = Connection::open_in_memory().context("opening in-memory SQLite")?;
        Self::from_connection(connection, false)
    }

    fn from_connection(connection: Connection, wal: bool) -> Result<Self> {
        connection.pragma_update(None, "foreign_keys", "ON")?;
        if wal {
            let _ = connection.pragma_update(None, "journal_mode", "WAL");
        }
        let store = Self {
            connection: Mutex::new(connection),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&self) -> Result<()> {
        let mut connection = self.lock()?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version < 1 {
            connection.execute_batch(SCHEMA)?;
            connection.pragma_update(None, "user_version", 1)?;
        }
        if version < 2 {
            let transaction = connection.transaction()?;
            transaction.execute_batch(MIGRATION_2)?;
            if !column_exists(&transaction, "conversations", "prompt_id")? {
                transaction.execute_batch(MIGRATION_2_CONVERSATIONS_PROMPT_ID)?;
            }
            transaction.execute_batch(MIGRATION_2_INDEXES)?;
            transaction.pragma_update(None, "user_version", 2)?;
            transaction.commit()?;
        }
        Ok(())
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| anyhow!("database lock poisoned"))
    }
}

fn column_exists(connection: &Connection, table: &str, column: &str) -> Result<bool> {
    let mut statement = connection.prepare(&format!("PRAGMA table_info({table})"))?;
    let rows = statement.query_map([], |row| row.get::<_, String>(1))?;
    for name in rows {
        if name? == column {
            return Ok(true);
        }
    }
    Ok(false)
}

fn bad_time(column: usize) -> rusqlite::Error {
    rusqlite::Error::InvalidColumnType(column, "timestamp".to_owned(), rusqlite::types::Type::Text)
}

fn time_at(row: &Row<'_>, column: usize) -> rusqlite::Result<DateTime<Utc>> {
    let value: String = row.get(column)?;
    parse_time(&value).ok_or_else(|| bad_time(column))
}

fn optional_time_at(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    let value: Option<String> = row.get(column)?;
    match value {
        Some(text) => parse_time(&text).map(Some).ok_or_else(|| bad_time(column)),
        None => Ok(None),
    }
}

fn document_from_row(row: &Row<'_>) -> rusqlite::Result<Document> {
    let format_text: String = row.get(2)?;
    let format = DocumentFormat::parse(&format_text).ok_or_else(|| {
        rusqlite::Error::InvalidColumnType(2, "format".to_owned(), rusqlite::types::Type::Text)
    })?;
    Ok(Document {
        id: row.get(0)?,
        title: row.get(1)?,
        format,
        file_name: row.get(3)?,
        last_locator: row.get(4)?,
        updated_at: time_at(row, 5)?,
    })
}

const CONVERSATION_COLUMNS: &str = "id, document_id, title, excerpt_text, locator, \
     context_image_path, provider, model, system_prompt, prompt_id, sent_at, last_prompt_tokens, \
     last_call_at, created_at, updated_at";

fn conversation_from_row(row: &Row<'_>) -> rusqlite::Result<Conversation> {
    Ok(Conversation {
        id: row.get(0)?,
        document_id: row.get(1)?,
        title: row.get(2)?,
        excerpt_text: row.get(3)?,
        locator: row.get(4)?,
        context_image_path: row.get(5)?,
        provider: row.get(6)?,
        model: row.get(7)?,
        system_prompt: row.get(8)?,
        prompt_id: row.get(9)?,
        sent_at: optional_time_at(row, 10)?,
        last_prompt_tokens: row.get(11)?,
        last_call_at: optional_time_at(row, 12)?,
        created_at: time_at(row, 13)?,
        updated_at: time_at(row, 14)?,
    })
}

fn message_from_row(row: &Row<'_>) -> rusqlite::Result<Message> {
    let role_text: String = row.get(2)?;
    let role = match role_text.as_str() {
        "user" => lecturo_domain::MessageRole::User,
        "assistant" => lecturo_domain::MessageRole::Assistant,
        _ => {
            return Err(rusqlite::Error::InvalidColumnType(
                2,
                "role".to_owned(),
                rusqlite::types::Type::Text,
            ))
        }
    };
    Ok(Message {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        role,
        text: row.get(3)?,
        is_summary: row.get::<_, i64>(4)? != 0,
        superseded: row.get::<_, i64>(5)? != 0,
        image_path: row.get(6)?,
        created_at: time_at(row, 7)?,
    })
}

const MESSAGE_COLUMNS: &str =
    "id, conversation_id, role, text, is_summary, superseded, image_path, created_at";

impl Documents for SqliteStore {
    fn insert(&self, document: &Document) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO documents(id, title, format, file_name, last_locator, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                document.id,
                document.title,
                document.format.as_str(),
                document.file_name,
                document.last_locator,
                format_time(document.updated_at),
            ],
        )?;
        Ok(())
    }

    fn list(&self) -> Result<Vec<Document>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, title, format, file_name, last_locator, updated_at \
             FROM documents ORDER BY updated_at DESC, title COLLATE NOCASE ASC",
        )?;
        let rows = statement.query_map([], document_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn get(&self, id: &str) -> Result<Option<Document>> {
        let connection = self.lock()?;
        let document = connection
            .query_row(
                "SELECT id, title, format, file_name, last_locator, updated_at \
                 FROM documents WHERE id = ?1",
                params![id],
                document_from_row,
            )
            .optional()?;
        Ok(document)
    }

    fn set_locator(&self, id: &str, locator: Option<&str>, at: DateTime<Utc>) -> Result<()> {
        self.lock()?.execute(
            "UPDATE documents SET last_locator = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, locator, format_time(at)],
        )?;
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<()> {
        self.lock()?
            .execute("DELETE FROM documents WHERE id = ?1", params![id])?;
        Ok(())
    }
}

impl Chats for SqliteStore {
    fn insert_conversation(&self, conversation: &Conversation) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO conversations(id, document_id, title, excerpt_text, locator, \
             context_image_path, provider, model, system_prompt, prompt_id, sent_at, \
             last_prompt_tokens, last_call_at, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                conversation.id,
                conversation.document_id,
                conversation.title,
                conversation.excerpt_text,
                conversation.locator,
                conversation.context_image_path,
                conversation.provider,
                conversation.model,
                conversation.system_prompt,
                conversation.prompt_id,
                conversation.sent_at.map(format_time),
                conversation.last_prompt_tokens,
                conversation.last_call_at.map(format_time),
                format_time(conversation.created_at),
                format_time(conversation.updated_at),
            ],
        )?;
        Ok(())
    }

    fn list_drafts(&self) -> Result<Vec<Conversation>> {
        self.list_where("WHERE sent_at IS NULL")
    }

    fn list_conversations(&self) -> Result<Vec<Conversation>> {
        self.list_where("WHERE sent_at IS NOT NULL")
    }

    fn list_for_document(&self, document_id: &str) -> Result<Vec<Conversation>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {CONVERSATION_COLUMNS} FROM conversations WHERE document_id = ?1 \
             ORDER BY updated_at DESC"
        ))?;
        let rows = statement.query_map(params![document_id], conversation_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn find_draft_for_document(&self, document_id: &str) -> Result<Option<Conversation>> {
        let connection = self.lock()?;
        let conversation = connection
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations \
                     WHERE document_id = ?1 AND sent_at IS NULL \
                     ORDER BY created_at DESC, id DESC LIMIT 1"
                ),
                params![document_id],
                conversation_from_row,
            )
            .optional()?;
        Ok(conversation)
    }

    fn find_active_conversation_for_document(
        &self,
        document_id: &str,
    ) -> Result<Option<Conversation>> {
        let connection = self.lock()?;
        let conversation = connection
            .query_row(
                &format!(
                    "SELECT {CONVERSATION_COLUMNS} FROM conversations \
                     WHERE document_id = ?1 AND sent_at IS NOT NULL \
                     ORDER BY updated_at DESC, id DESC LIMIT 1"
                ),
                params![document_id],
                conversation_from_row,
            )
            .optional()?;
        Ok(conversation)
    }

    fn get_conversation(&self, id: &str) -> Result<Option<Conversation>> {
        let connection = self.lock()?;
        let conversation = connection
            .query_row(
                &format!("SELECT {CONVERSATION_COLUMNS} FROM conversations WHERE id = ?1"),
                params![id],
                conversation_from_row,
            )
            .optional()?;
        Ok(conversation)
    }

    fn rename_conversation(&self, id: &str, title: &str, at: DateTime<Utc>) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET title = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, title, format_time(at)],
        )?;
        Ok(())
    }

    fn mark_sent(
        &self,
        id: &str,
        title: &str,
        sent_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET title = ?2, sent_at = ?3, updated_at = ?4 \
             WHERE id = ?1 AND sent_at IS NULL",
            params![id, title, format_time(sent_at), format_time(updated_at)],
        )?;
        Ok(())
    }

    fn touch_conversation(&self, id: &str, at: DateTime<Utc>) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![id, format_time(at)],
        )?;
        Ok(())
    }

    fn set_conversation_provider(&self, id: &str, provider: &str, model: &str) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET provider = ?2, model = ?3 WHERE id = ?1",
            params![id, provider, model],
        )?;
        Ok(())
    }

    fn set_conversation_prompt(
        &self,
        id: &str,
        system_prompt: &str,
        prompt_id: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET system_prompt = ?2, prompt_id = ?3, updated_at = ?4 \
             WHERE id = ?1",
            params![id, system_prompt, prompt_id, format_time(at)],
        )?;
        Ok(())
    }

    fn record_usage(&self, id: &str, prompt_tokens: Option<u32>, at: DateTime<Utc>) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET last_prompt_tokens = ?2, last_call_at = ?3, \
             updated_at = ?3 WHERE id = ?1",
            params![id, prompt_tokens, format_time(at)],
        )?;
        Ok(())
    }

    fn clear_usage(&self, id: &str) -> Result<()> {
        self.lock()?.execute(
            "UPDATE conversations SET last_prompt_tokens = NULL, last_call_at = NULL WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    fn delete_conversation(&self, id: &str) -> Result<()> {
        self.lock()?
            .execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn insert_message(&self, message: &Message) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO messages(id, conversation_id, role, text, is_summary, superseded, \
             image_path, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                message.id,
                message.conversation_id,
                message.role.as_str(),
                message.text,
                i64::from(message.is_summary),
                i64::from(message.superseded),
                message.image_path,
                format_time(message.created_at),
            ],
        )?;
        Ok(())
    }

    fn list_messages(&self, conversation_id: &str) -> Result<Vec<Message>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {MESSAGE_COLUMNS} FROM messages WHERE conversation_id = ?1 \
             ORDER BY created_at ASC, rowid ASC"
        ))?;
        let rows = statement.query_map(params![conversation_id], message_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn mark_superseded(&self, message_ids: &[String]) -> Result<()> {
        let mut connection = self.lock()?;
        let transaction = connection.transaction()?;
        for id in message_ids {
            transaction.execute(
                "UPDATE messages SET superseded = 1 WHERE id = ?1",
                params![id],
            )?;
        }
        transaction.commit()?;
        Ok(())
    }
}

impl SqliteStore {
    fn list_where(&self, clause: &str) -> Result<Vec<Conversation>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {CONVERSATION_COLUMNS} FROM conversations {clause} \
             ORDER BY updated_at DESC, created_at DESC"
        ))?;
        let rows = statement.query_map([], conversation_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

fn prompt_from_row(row: &Row<'_>) -> rusqlite::Result<Prompt> {
    Ok(Prompt {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        created_at: time_at(row, 3)?,
        updated_at: time_at(row, 4)?,
    })
}

impl PromptRepository for SqliteStore {
    fn list_prompts(&self) -> Result<Vec<Prompt>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(
            "SELECT id, title, body, created_at, updated_at FROM prompts \
             ORDER BY title COLLATE NOCASE ASC, id ASC",
        )?;
        let rows = statement.query_map([], prompt_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn get_prompt(&self, id: &str) -> Result<Option<Prompt>> {
        let connection = self.lock()?;
        let prompt = connection
            .query_row(
                "SELECT id, title, body, created_at, updated_at FROM prompts WHERE id = ?1",
                params![id],
                prompt_from_row,
            )
            .optional()?;
        Ok(prompt)
    }

    fn insert_prompt(&self, prompt: &Prompt) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO prompts(id, title, body, created_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                prompt.id,
                prompt.title,
                prompt.body,
                format_time(prompt.created_at),
                format_time(prompt.updated_at),
            ],
        )?;
        Ok(())
    }

    fn update_prompt(
        &self,
        id: &str,
        title: &str,
        body: &str,
        updated_at: DateTime<Utc>,
    ) -> Result<()> {
        self.lock()?.execute(
            "UPDATE prompts SET title = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, title, body, format_time(updated_at)],
        )?;
        Ok(())
    }

    fn delete_prompt(&self, id: &str) -> Result<()> {
        self.lock()?
            .execute("DELETE FROM prompts WHERE id = ?1", params![id])?;
        Ok(())
    }
}

const SKILL_COLUMNS: &str = "id, skill_id, name, description, author, version, scope, trigger, \
     template, price, enabled, installed_at";

fn skill_from_row(row: &Row<'_>) -> rusqlite::Result<Skill> {
    Ok(Skill {
        id: row.get(0)?,
        skill_id: row.get(1)?,
        name: row.get(2)?,
        description: row.get(3)?,
        author: row.get(4)?,
        version: row.get(5)?,
        scope: row.get(6)?,
        trigger: row.get(7)?,
        template: row.get(8)?,
        price: row.get(9)?,
        enabled: row.get::<_, i64>(10)? != 0,
        installed_at: time_at(row, 11)?,
    })
}

impl SkillRepository for SqliteStore {
    fn list_skills(&self) -> Result<Vec<Skill>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare(&format!(
            "SELECT {SKILL_COLUMNS} FROM skills ORDER BY name COLLATE NOCASE ASC, skill_id ASC"
        ))?;
        let rows = statement.query_map([], skill_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    fn get_skill(&self, skill_id: &str) -> Result<Option<Skill>> {
        let connection = self.lock()?;
        let skill = connection
            .query_row(
                &format!("SELECT {SKILL_COLUMNS} FROM skills WHERE skill_id = ?1"),
                params![skill_id],
                skill_from_row,
            )
            .optional()?;
        Ok(skill)
    }

    fn install_skill(&self, skill: &RemoteSkill) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO skills(id, skill_id, name, description, author, version, scope, \
             trigger, template, price, enabled, installed_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11) \
             ON CONFLICT(skill_id) DO UPDATE SET \
               name = excluded.name, \
               description = excluded.description, \
               author = excluded.author, \
               version = excluded.version, \
               scope = excluded.scope, \
               trigger = excluded.trigger, \
               template = excluded.template, \
               price = excluded.price",
            params![
                lecturo_domain::new_uuid_v7().to_string(),
                skill.skill_id,
                skill.name,
                skill.description,
                skill.author.clone().unwrap_or_default(),
                skill.version,
                skill.scope,
                skill.trigger,
                skill.template,
                skill.price.clone().unwrap_or_default(),
                format_time(Utc::now()),
            ],
        )?;
        Ok(())
    }

    fn uninstall_skill(&self, skill_id: &str) -> Result<()> {
        self.lock()?
            .execute("DELETE FROM skills WHERE skill_id = ?1", params![skill_id])?;
        Ok(())
    }

    fn set_skill_enabled(&self, skill_id: &str, enabled: bool) -> Result<()> {
        self.lock()?.execute(
            "UPDATE skills SET enabled = ?2 WHERE skill_id = ?1",
            params![skill_id, i64::from(enabled)],
        )?;
        Ok(())
    }

    fn insert_skill_run(&self, run: &SkillRun) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO skill_runs(id, document_id, skill_id, skill_name, status, result, \
             error, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                run.id,
                run.document_id,
                run.skill_id,
                run.skill_name,
                run.status.as_str(),
                run.result,
                run.error,
                format_time(run.created_at),
            ],
        )?;
        Ok(())
    }

    fn complete_skill_run(
        &self,
        run_id: &str,
        status: RunStatus,
        result: &str,
        error: &str,
    ) -> Result<()> {
        self.lock()?.execute(
            "UPDATE skill_runs SET status = ?2, result = ?3, error = ?4 WHERE id = ?1",
            params![run_id, status.as_str(), result, error],
        )?;
        Ok(())
    }

    fn list_skill_runs(&self, document_id: Option<&str>) -> Result<Vec<SkillRun>> {
        let connection = self.lock()?;
        let mut runs = Vec::new();
        let columns = "id, document_id, skill_id, skill_name, status, result, error, created_at";
        let map_run = |row: &Row<'_>| -> rusqlite::Result<SkillRun> {
            let status_text: String = row.get(4)?;
            Ok(SkillRun {
                id: row.get(0)?,
                document_id: row.get(1)?,
                skill_id: row.get(2)?,
                skill_name: row.get(3)?,
                status: RunStatus::parse(&status_text).unwrap_or(RunStatus::Failed),
                result: row.get(5)?,
                error: row.get(6)?,
                created_at: time_at(row, 7)?,
            })
        };
        match document_id {
            Some(document_id) => {
                let mut statement = connection.prepare(&format!(
                    "SELECT {columns} FROM skill_runs WHERE document_id = ?1 \
                     ORDER BY created_at DESC, id DESC LIMIT 50"
                ))?;
                let rows = statement.query_map(params![document_id], map_run)?;
                for row in rows {
                    runs.push(row?);
                }
            }
            None => {
                let mut statement = connection.prepare(&format!(
                    "SELECT {columns} FROM skill_runs \
                     ORDER BY created_at DESC, id DESC LIMIT 50"
                ))?;
                let rows = statement.query_map([], map_run)?;
                for row in rows {
                    runs.push(row?);
                }
            }
        }
        Ok(runs)
    }
}

const SOURCE_COLUMNS: &str = "id, document_id, source, remote_id, url, title, created_at";

fn source_from_row(row: &Row<'_>) -> rusqlite::Result<DocumentSource> {
    Ok(DocumentSource {
        id: row.get(0)?,
        document_id: row.get(1)?,
        source: row.get(2)?,
        remote_id: row.get(3)?,
        url: row.get(4)?,
        title: row.get(5)?,
        created_at: time_at(row, 6)?,
    })
}

impl ProvenanceRepository for SqliteStore {
    fn add_provenance(
        &self,
        document_id: &str,
        source: &str,
        remote_id: &str,
        url: &str,
        title: &str,
    ) -> Result<String> {
        let id = lecturo_domain::new_uuid_v7().to_string();
        self.lock()?.execute(
            "INSERT INTO document_sources(id, document_id, source, remote_id, url, title, \
             created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                document_id,
                source,
                remote_id,
                url,
                title,
                format_time(Utc::now()),
            ],
        )?;
        Ok(id)
    }

    fn provenance_keys(&self) -> Result<HashSet<String>> {
        let connection = self.lock()?;
        let mut statement = connection.prepare("SELECT source, remote_id FROM document_sources")?;
        let rows = statement.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut keys = HashSet::new();
        for row in rows {
            let (source, remote_id) = row?;
            keys.insert(provenance_key(&source, &remote_id));
        }
        Ok(keys)
    }

    fn find_provenance_document(&self, source: &str, remote_id: &str) -> Result<Option<String>> {
        let connection = self.lock()?;
        let document_id = connection
            .query_row(
                "SELECT document_id FROM document_sources \
                 WHERE source = ?1 AND remote_id = ?2 \
                 ORDER BY id DESC LIMIT 1",
                params![source, remote_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(document_id)
    }

    fn list_provenance(&self, document_id: Option<&str>) -> Result<Vec<DocumentSource>> {
        let connection = self.lock()?;
        let mut sources = Vec::new();
        match document_id {
            Some(document_id) => {
                let mut statement = connection.prepare(&format!(
                    "SELECT {SOURCE_COLUMNS} FROM document_sources WHERE document_id = ?1 \
                     ORDER BY created_at DESC, id DESC"
                ))?;
                let rows = statement.query_map(params![document_id], source_from_row)?;
                for row in rows {
                    sources.push(row?);
                }
            }
            None => {
                let mut statement = connection.prepare(&format!(
                    "SELECT {SOURCE_COLUMNS} FROM document_sources \
                     ORDER BY created_at DESC, id DESC"
                ))?;
                let rows = statement.query_map([], source_from_row)?;
                for row in rows {
                    sources.push(row?);
                }
            }
        }
        Ok(sources)
    }
}

impl SettingsStore for SqliteStore {
    fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let connection = self.lock()?;
        let value = connection
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(value)
    }

    fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO settings(key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn list_provider_configs(&self) -> Result<Vec<ProviderConfig>> {
        let stored: HashMap<String, ProviderConfig> = {
            let connection = self.lock()?;
            let mut statement = connection.prepare(
                "SELECT provider, base_url, model, context_budget, credential_updated_at \
                 FROM provider_settings",
            )?;
            let rows = statement.query_map([], |row| {
                Ok(ProviderConfig {
                    provider: row.get(0)?,
                    base_url: row.get(1)?,
                    model: row.get(2)?,
                    context_budget: row.get(3)?,
                })
            })?;
            let mut map = HashMap::new();
            for row in rows {
                let config = row?;
                map.insert(config.provider.clone(), config);
            }
            map
        };

        let mut configs = Vec::new();
        for provider in provider_ids_in_order() {
            let defaults = ProviderConfig::defaults(provider);
            let merged = match stored.get(provider) {
                Some(saved) => ProviderConfig {
                    provider: provider.to_owned(),
                    base_url: if saved.base_url.trim().is_empty() {
                        defaults.base_url
                    } else {
                        saved.base_url.clone()
                    },
                    model: if saved.model.trim().is_empty() {
                        defaults.model
                    } else {
                        saved.model.clone()
                    },
                    context_budget: saved.context_budget,
                },
                None => defaults,
            };
            configs.push(merged);
        }
        let mut extras: Vec<&ProviderConfig> = stored
            .values()
            .filter(|config| !provider_ids_in_order().contains(&config.provider.as_str()))
            .collect();
        extras.sort_by(|left, right| left.provider.cmp(&right.provider));
        configs.extend(extras.into_iter().cloned());
        Ok(configs)
    }

    fn get_provider_config(&self, provider: &str) -> Result<Option<ProviderConfig>> {
        Ok(self
            .list_provider_configs()?
            .into_iter()
            .find(|config| config.provider == provider)
            .or_else(|| {
                lecturo_domain::find_provider(provider).map(|_| ProviderConfig::defaults(provider))
            }))
    }

    fn save_provider_config(
        &self,
        config: &ProviderConfig,
        credential_updated_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO provider_settings(provider, base_url, model, context_budget, \
             credential_store, credential_updated_at, updated_at) \
             VALUES (?1, ?2, ?3, ?4, 'os-secret-service', ?5, ?6) \
             ON CONFLICT(provider) DO UPDATE SET \
               base_url = excluded.base_url, \
               model = excluded.model, \
               context_budget = excluded.context_budget, \
               credential_store = excluded.credential_store, \
               credential_updated_at = COALESCE(excluded.credential_updated_at, \
                                                provider_settings.credential_updated_at), \
               updated_at = excluded.updated_at",
            params![
                config.provider,
                config.base_url,
                config.model,
                config.context_budget,
                credential_updated_at.map(format_time),
                format_time(Utc::now()),
            ],
        )?;
        Ok(())
    }
}
