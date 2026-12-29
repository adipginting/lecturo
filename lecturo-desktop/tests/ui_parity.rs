//! Tests for the service additions the GPUI parity work relies on: streaming
//! sends, retrying a failed last turn without duplicating it, applying saved
//! prompt snapshots to an existing draft, and the streaming wire path.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};
use chrono::Utc;
use lecturo_desktop::application::{ChatService, PromptsService, SettingsService};
use lecturo_desktop::models::Message;
use lecturo_desktop::ports::{
    ChatClient, ChatReply, ChatRequest, Chats, SecretStore, SettingsStore,
};
use lecturo_desktop::secrets::{api_key_name, MemorySecretStore};
use lecturo_desktop::storage::SqliteStore;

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
                prompt_tokens: Some(10),
                completion_tokens: Some(4),
            }),
            Err(message) => Err(anyhow!("{message}")),
        }
    }
}

fn setup(
    routing: bool,
) -> (
    Arc<SqliteStore>,
    Arc<MemorySecretStore>,
    Arc<SettingsService>,
) {
    let store = Arc::new(SqliteStore::open_in_memory().expect("open store"));
    let secrets = Arc::new(MemorySecretStore::new());
    secrets
        .set(&api_key_name("openai"), "sk-test")
        .expect("set key");
    let settings = Arc::new(SettingsService::new(store.clone()));
    settings.set_active_provider("openai").expect("active");
    let _ = routing;
    (store, secrets, settings)
}

fn chat(
    store: &Arc<SqliteStore>,
    secrets: &Arc<MemorySecretStore>,
    client: Arc<FakeClient>,
) -> ChatService {
    ChatService::new(store.clone(), store.clone(), secrets.clone(), client)
}

#[test]
fn retry_last_answers_the_stored_turn_without_inserting_it_again() {
    let (store, secrets, _settings) = setup(false);
    let client = Arc::new(FakeClient::replying("Recovered."));
    let chat = chat(&store, &secrets, client.clone());
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .expect("draft");
    // Mimic a provider failure: the user turn was stored, no reply arrived.
    chat.chats()
        .insert_message(&Message::user(&draft.id, "Why did it fail?", Utc::now()))
        .expect("insert failed turn");

    let outcome = chat.retry_last(&draft.id, "openai").expect("retry");
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    assert!(outcome.assistant.is_some());
    assert!(outcome.became_sent);
    assert_eq!(outcome.title, "Why did it fail?");
    let messages = chat.chats().list_messages(&draft.id).expect("messages");
    assert_eq!(messages.len(), 2, "retry must not duplicate the user turn");
    assert_eq!(messages[0].role, lecturo_domain::MessageRole::User);
    assert_eq!(messages[1].text, "Recovered.");
    assert_eq!(client.requests().len(), 1);
}

#[test]
fn retry_last_refuses_when_the_last_turn_was_answered() {
    let (store, secrets, _settings) = setup(false);
    let client = Arc::new(FakeClient::replying("Done."));
    let chat = chat(&store, &secrets, client);
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .expect("draft");
    chat.send(&draft.id, "openai", "Hello").expect("send");
    let error = chat
        .retry_last(&draft.id, "openai")
        .expect_err("must refuse");
    assert!(format!("{error:#}").contains("already answered"));
}

#[test]
fn apply_prompt_updates_a_draft_snapshot_and_freezes_it() {
    let (store, secrets, _settings) = setup(false);
    let prompts = PromptsService::new(store.clone());
    let prompt = prompts.add("Tone", "Be terse.").expect("prompt");
    let client = Arc::new(FakeClient::replying("Short."));
    let chat = ChatService::new(
        store.clone(),
        store.clone(),
        secrets.clone(),
        client.clone(),
    )
    .with_prompts(store.clone());
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .expect("draft");
    let updated = chat
        .apply_prompt(&draft.id, Some(&prompt.id))
        .expect("apply")
        .expect("conversation");
    assert_eq!(updated.prompt_id.as_deref(), Some(prompt.id.as_str()));
    assert_eq!(updated.system_prompt, "Be terse.");

    // A later edit to the saved prompt does not rewrite the snapshot.
    prompts
        .update(&prompt.id, "Tone", "Be very kind.")
        .expect("update prompt");
    let frozen = chat
        .chats()
        .get_conversation(&draft.id)
        .expect("get")
        .expect("conversation");
    assert_eq!(frozen.system_prompt, "Be terse.");
    let sent = chat.send(&draft.id, "openai", "Question").expect("send");
    assert!(sent.error.is_none());
    let request = client.requests().last().expect("request").clone();
    assert!(request.system_prompt.contains("Be terse."));
    assert!(!request.system_prompt.contains("Be very kind."));
}

#[test]
fn send_streaming_falls_back_to_the_injected_client_when_routing_is_off() {
    let (store, secrets, _settings) = setup(false);
    let client = Arc::new(FakeClient::replying("Plain reply."));
    let chat = chat(&store, &secrets, client);
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .expect("draft");
    let mut deltas = Vec::new();
    let outcome = chat
        .send_streaming(&draft.id, "openai", "Hi", &mut |delta| {
            deltas.push(delta.to_owned())
        })
        .expect("send");
    assert!(outcome.error.is_none());
    assert!(deltas.is_empty());
    assert_eq!(
        chat.chats()
            .list_messages(&draft.id)
            .expect("messages")
            .last()
            .expect("assistant")
            .text,
        "Plain reply."
    );
}

#[test]
fn a_cancelled_streaming_send_reports_stopped_and_keeps_only_the_question() {
    let (store, secrets, _settings) = setup(false);
    let client = Arc::new(FakeClient::replying("This reply must not be stored."));
    let chat = chat(&store, &secrets, client);
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .expect("draft");
    let cancel = AtomicBool::new(true);
    let mut deltas = Vec::new();
    let outcome = chat
        .send_streaming_cancellable(
            &draft.id,
            "openai",
            "Hi",
            &mut |delta| deltas.push(delta.to_owned()),
            &cancel,
        )
        .expect("send");
    assert_eq!(outcome.error.as_deref(), Some("Stopped."));
    assert!(outcome.assistant.is_none());
    assert!(deltas.is_empty());
    let messages = chat.chats().list_messages(&draft.id).expect("messages");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].role, lecturo_domain::MessageRole::User);
    assert_eq!(messages[0].text, "Hi");
    // The draft stays unsent so Retry can ask again.
    let stored = chat
        .chats()
        .get_conversation(&draft.id)
        .expect("get")
        .expect("conversation");
    assert!(stored.is_draft());
}

#[test]
fn send_streaming_emits_deltas_and_stores_the_full_reply_over_http() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
    let address = listener.local_addr().unwrap();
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
        let body = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
            "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":12,\"completion_tokens\":3}}\n\n",
            "data: [DONE]\n\n"
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n{body}"
        );
        stream
            .write_all(response.as_bytes())
            .expect("write response");
    });

    let store = Arc::new(SqliteStore::open_in_memory().expect("store"));
    let secrets: Arc<dyn SecretStore> = Arc::new(MemorySecretStore::new());
    secrets
        .set(&api_key_name("openai"), "sk-test")
        .expect("key");
    let settings = Arc::new(SettingsService::new(store.clone()));
    let mut config = settings.provider_config("openai").expect("config");
    config.base_url = format!("http://{address}");
    settings.save_provider_config(&config, None).expect("save");
    let settings_port: Arc<dyn SettingsStore> = store.clone();
    let fake: Arc<dyn ChatClient> = Arc::new(FakeClient {
        reply: Mutex::new(Err("must not be called".to_owned())),
        requests: Mutex::new(Vec::new()),
    });
    let chat = ChatService::new(
        store.clone() as Arc<dyn Chats>,
        settings_port,
        secrets,
        fake,
    )
    .with_provider_routing();
    let draft = chat
        .create_draft(None, Some("Passage"), None, "1", "openai")
        .expect("draft");
    let mut deltas = Vec::new();
    let outcome = chat
        .send_streaming(&draft.id, "openai", "Say hello", &mut |delta| {
            deltas.push(delta.to_owned())
        })
        .expect("send");
    server.join().expect("join server");
    assert!(outcome.error.is_none(), "{:?}", outcome.error);
    assert_eq!(deltas, vec!["Hel".to_owned(), "lo".to_owned()]);
    assert_eq!(outcome.prompt_tokens, Some(12));
    let messages = chat.chats().list_messages(&draft.id).expect("messages");
    assert_eq!(messages.last().expect("assistant").text, "Hello");
}
