//! Integration tests for the desktop vertical slice: storage, library import,
//! secrets, PDFium reading/selection/crop, EPUB extraction, chat flow, and the
//! OpenAI-compatible HTTP client.

use std::io::{Cursor, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Result};
use lecturo_desktop::application::{ChatService, LibraryService, SettingsService};
use lecturo_desktop::chat_client::HttpChatClient;
use lecturo_desktop::models::{Conversation, Document, DocumentFormat, Message};
use lecturo_desktop::paths::AppPaths;
use lecturo_desktop::ports::{
    ChatClient, ChatReply, ChatRequest, Chats, Documents, SecretStore, SettingsStore,
};
use lecturo_desktop::reader::{crop_png, read_epub, selection_text, NormalizedRect, PdfEngine};
use lecturo_desktop::secrets::{api_key_name, FileSecretStore, MemorySecretStore};
use lecturo_desktop::storage::SqliteStore;

fn temp_dir(name: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("lecturo-desktop-test-{name}-{unique}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

struct FakeClient {
    reply: Mutex<Result<String, String>>,
    requests: Mutex<Vec<ChatRequest>>,
}

impl FakeClient {
    fn replying(text: &str) -> Self {
        Self {
            reply: Mutex::new(Ok(text.to_owned())),
            requests: Mutex::new(Vec::new()),
        }
    }

    fn failing(message: &str) -> Self {
        Self {
            reply: Mutex::new(Err(message.to_owned())),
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
        match self.reply.lock().expect("reply lock").clone() {
            Ok(text) => Ok(ChatReply {
                text,
                prompt_tokens: Some(12),
                completion_tokens: Some(4),
            }),
            Err(message) => Err(anyhow!("{message}")),
        }
    }
}

#[test]
fn sqlite_roundtrips_library_chats_messages_and_settings() {
    let store = SqliteStore::open_in_memory().expect("open in memory");
    let now = chrono::Utc::now();
    let document = Document {
        id: lecturo_domain::new_uuid_v7().to_string(),
        title: "Test Book".into(),
        format: DocumentFormat::Pdf,
        file_name: "book.pdf".into(),
        last_locator: None,
        updated_at: now,
    };
    store.insert(&document).expect("insert document");
    assert_eq!(store.list().expect("list").len(), 1);
    assert_eq!(
        store.get(&document.id).expect("get").unwrap().title,
        "Test Book"
    );
    store
        .set_locator(&document.id, Some("2"), now)
        .expect("set locator");
    assert_eq!(
        store
            .get(&document.id)
            .expect("get")
            .unwrap()
            .last_locator
            .as_deref(),
        Some("2")
    );

    let mut conversation = Conversation::draft(
        Some(&document.id),
        Some("Hello world"),
        "2",
        None,
        "openai",
        "gpt-4o-mini",
        "",
        now,
    );
    store
        .insert_conversation(&conversation)
        .expect("insert conversation");
    assert_eq!(store.list_drafts().expect("drafts").len(), 1);
    assert!(store
        .list_conversations()
        .expect("conversations")
        .is_empty());

    let user = Message::user(&conversation.id, "What does it mean?", now);
    let assistant = Message::assistant(&conversation.id, "It means hello.", now);
    store.insert_message(&user).expect("insert user");
    store.insert_message(&assistant).expect("insert assistant");
    assert_eq!(
        store
            .list_messages(&conversation.id)
            .expect("messages")
            .len(),
        2
    );
    store
        .mark_superseded(std::slice::from_ref(&user.id))
        .expect("supersede");
    let messages = store.list_messages(&conversation.id).expect("messages");
    assert!(messages[0].superseded);
    assert!(messages[1].is_active());

    let title = lecturo_domain::title_from_message("What does it mean?")
        .unwrap_or_else(|| lecturo_domain::UNTITLED.to_owned());
    store
        .mark_sent(&conversation.id, &title, now, now)
        .expect("mark sent");
    conversation = store
        .get_conversation(&conversation.id)
        .expect("get")
        .unwrap();
    assert!(!conversation.is_draft());
    assert_eq!(conversation.title, "What does it mean?");

    let settings = SettingsService::new(Arc::new(SqliteStore::open_in_memory().unwrap()));
    let config = settings.provider_config("openai").expect("provider config");
    assert_eq!(config.effective_model(), "gpt-4o-mini");
    settings
        .set_active_provider("kimi")
        .expect("set active provider");
    assert_eq!(settings.load().expect("load").active_provider, "kimi");
}

#[test]
fn library_import_sniffs_pdf_and_epub_and_rejects_other_bytes() {
    let dir = temp_dir("library");
    let paths = AppPaths::new(dir.clone());
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let library = LibraryService::new(store.clone(), paths.clone());

    let sample_pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdf");
    let pdf = library.import_file(&sample_pdf).expect("import PDF");
    assert_eq!(pdf.format, DocumentFormat::Pdf);
    assert!(library.document_path(&pdf).is_file());

    let epub_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec/fixtures/files/minimal.epub");
    let epub = library.import_file(&epub_path).expect("import EPUB");
    assert_eq!(epub.format, DocumentFormat::Epub);

    let error = library
        .import_bytes("page", b"<html>not a book</html>")
        .expect_err("HTML must be refused");
    assert!(format!("{error:#}").contains("not a PDF or EPUB"));
    assert_eq!(library.list().unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn secrets_adapters_roundtrip_and_persist() {
    let memory = MemorySecretStore::new();
    assert!(memory.get("openai-api-key").unwrap().is_none());
    memory.set("openai-api-key", "sk-test").unwrap();
    assert_eq!(
        memory.get("openai-api-key").unwrap().as_deref(),
        Some("sk-test")
    );
    memory.delete("openai-api-key").unwrap();
    assert!(memory.get("openai-api-key").unwrap().is_none());
    assert!(memory.backend().contains("in-memory"));

    let dir = temp_dir("secrets");
    let path = dir.join("secrets.json");
    {
        let file = FileSecretStore::open(&path).unwrap();
        file.set("kimi-api-key", "kimi-secret").unwrap();
    }
    let reopened = FileSecretStore::open(&path).unwrap();
    assert_eq!(
        reopened.get("kimi-api-key").unwrap().as_deref(),
        Some("kimi-secret")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn chat_service_titles_sends_compacts_and_survives_failure() {
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let chats: Arc<dyn Chats> = store.clone();
    let settings_store: Arc<dyn SettingsStore> = store.clone();
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    secrets.set(&api_key_name("openai"), "sk-test").unwrap();
    let client = Arc::new(FakeClient::replying("It means hello."));
    let service = ChatService::new(
        Arc::clone(&chats),
        Arc::clone(&settings_store),
        Arc::clone(&secrets),
        client.clone(),
    );

    let draft = service
        .create_draft(None, Some("Hello world"), None, "1", "openai")
        .expect("create draft");
    assert!(draft.is_draft());
    let sent = service
        .send(&draft.id, "openai", "What does this mean?")
        .expect("send");
    assert!(sent.error.is_none());
    assert!(sent.became_sent);
    assert_eq!(sent.title, "What does this mean?");
    let conversation = service
        .chats()
        .get_conversation(&draft.id)
        .unwrap()
        .unwrap();
    assert!(!conversation.is_draft());
    let messages = service.chats().list_messages(&draft.id).unwrap();
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].role, lecturo_domain::MessageRole::User);
    assert_eq!(messages[1].text, "It means hello.");
    assert_eq!(client.requests().len(), 1);
    assert_eq!(client.requests()[0].model, "gpt-4o-mini");

    // The first reply names and sends; a second exchange brings the active
    // non-summary turns to four, enough for compaction.
    let second = service
        .send(&draft.id, "openai", "Say more")
        .expect("second send");
    assert!(second.error.is_none());
    let compacted = service.compact(&draft.id, "openai").expect("compact");
    assert!(compacted.error.is_none());
    let summary = compacted.summary.expect("summary");
    assert!(summary.is_summary);
    assert_eq!(summary.role, lecturo_domain::MessageRole::Assistant);
    let after = service.chats().list_messages(&draft.id).unwrap();
    assert_eq!(after.iter().filter(|message| message.superseded).count(), 4);
    let active = service.active_history(&draft.id).unwrap();
    assert_eq!(active.len(), 1);
    assert!(active[0].is_summary);

    // A failed call keeps the draft unsent and records the user turn.
    let failure_store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let failure_chats: Arc<dyn Chats> = failure_store.clone();
    let failure_settings: Arc<dyn SettingsStore> = failure_store.clone();
    let failure_secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    failure_secrets
        .set(&api_key_name("openai"), "sk-test")
        .unwrap();
    let failing = ChatService::new(
        failure_chats,
        failure_settings,
        failure_secrets,
        Arc::new(FakeClient::failing("upstream exploded")),
    );
    let failed_draft = failing
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .unwrap();
    let failed = failing
        .send(&failed_draft.id, "openai", "Will you fail?")
        .expect("send returns outcome");
    assert!(failed.error.unwrap().contains("upstream exploded"));
    assert!(failed.assistant.is_none());
    assert!(failing
        .chats()
        .get_conversation(&failed_draft.id)
        .unwrap()
        .unwrap()
        .is_draft());
    assert_eq!(
        failing
            .chats()
            .list_messages(&failed_draft.id)
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn pdfium_renders_pages_selects_words_and_crops() {
    let engine = match PdfEngine::load() {
        Ok(engine) => engine,
        Err(error) => {
            eprintln!("Skipping PDFium test: {error:#}");
            return;
        }
    };
    let sample_pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.pdf");
    let bytes = std::fs::read(sample_pdf).expect("read sample pdf");
    let page = engine.render_page(&bytes, 0, 720).expect("render page");
    assert_eq!(page.page_count, 2);
    assert!(page.png.starts_with(&[0x89, b'P', b'N', b'G']));
    assert!(!page.words.is_empty());
    let full = NormalizedRect {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
    };
    let text = selection_text(&page.words, &full);
    assert!(text.contains("Hello"), "selected text was {text:?}");
    let cropped = crop_png(
        &page.png,
        &NormalizedRect {
            x: 0.1,
            y: 0.1,
            width: 0.5,
            height: 0.4,
        },
    )
    .expect("crop page");
    assert!(cropped.starts_with(&[0x89, b'P', b'N', b'G']));
    assert_ne!(cropped.len(), page.png.len());
}

#[test]
fn epub_reader_extracts_chapters() {
    let epub =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../spec/fixtures/files/minimal.epub");
    let bytes = std::fs::read(epub).expect("read minimal epub");
    let book = read_epub(&bytes).expect("read epub");
    assert!(!book.chapters.is_empty());

    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default();
        writer
            .start_file("META-INF/container.xml", options)
            .unwrap();
        writer
            .write_all(
                br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
            )
            .unwrap();
        writer.start_file("OEBPS/content.opf", options).unwrap();
        writer
            .write_all(
                br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Slice Book</dc:title></metadata><manifest><item id="c1" href="chapter1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
            )
            .unwrap();
        writer.start_file("OEBPS/chapter1.xhtml", options).unwrap();
        writer
            .write_all(
                br#"<html xmlns="http://www.w3.org/1999/xhtml"><body><h1>Chapter One</h1><p>Hello EPUB reader.</p></body></html>"#,
            )
            .unwrap();
        writer.finish().unwrap();
    }
    let book = read_epub(buffer.get_ref()).expect("read generated epub");
    assert_eq!(book.title, "Slice Book");
    assert_eq!(book.chapters[0].title, "Chapter One");
    assert!(book.chapters[0].text.contains("Hello EPUB reader"));
}

#[test]
fn http_chat_client_sends_openai_shape_and_parses_usage() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let address = listener.local_addr().unwrap();
    let captured = Arc::new(Mutex::new(String::new()));
    let captured_for_thread = Arc::clone(&captured);
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 1024];
        let mut header_end = None;
        loop {
            let read = stream.read(&mut chunk).expect("read request");
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                header_end = Some(position + 4);
                break;
            }
        }
        let header_end = header_end.unwrap_or(buffer.len());
        let header_text = String::from_utf8_lossy(&buffer[..header_end]).to_ascii_lowercase();
        let content_length = header_text
            .lines()
            .find_map(|line| line.strip_prefix("content-length: "))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .unwrap_or(0);
        while buffer.len() < header_end + content_length {
            let read = stream.read(&mut chunk).expect("read body");
            if read == 0 {
                break;
            }
            buffer.extend_from_slice(&chunk[..read]);
        }
        *captured_for_thread.lock().unwrap() = String::from_utf8_lossy(&buffer).into_owned();
        let body = r#"{"choices":[{"message":{"role":"assistant","content":"pong"}}],"usage":{"prompt_tokens":21,"completion_tokens":7}}"#;
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream
            .write_all(response.as_bytes())
            .expect("write response");
    });

    let client = HttpChatClient::new().expect("client");
    let reply = client
        .complete(&ChatRequest {
            base_url: format!("http://{}", address),
            model: "gpt-4o-mini".into(),
            api_key: "sk-slice".into(),
            system_prompt: "Answer about the excerpt.".into(),
            history: vec![lecturo_desktop::ports::ChatTurn {
                role: lecturo_domain::MessageRole::User,
                text: "Say pong".into(),
                is_summary: false,
            }],
            image_path: None,
        })
        .expect("complete");
    server.join().expect("join mock server");
    assert_eq!(reply.text, "pong");
    assert_eq!(reply.prompt_tokens, Some(21));
    assert_eq!(reply.completion_tokens, Some(7));
    let request = captured.lock().unwrap().clone();
    assert!(request.contains("\"model\":\"gpt-4o-mini\""), "{request}");
    assert!(request.contains("\"role\":\"system\""), "{request}");
    assert!(request.contains("Say pong"), "{request}");
    assert!(
        request
            .to_ascii_lowercase()
            .contains("authorization: bearer sk-slice")
            || request.contains("sk-slice"),
        "{request}"
    );
}
