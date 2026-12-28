use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use lecturo_domain::context_budget::{
    DEFAULT_BUDGET, MAX_BUDGET, MIN_BUDGET, MODEL_WINDOWS, RESERVED_OUTPUT, SAFETY,
};
use lecturo_domain::conversation_title::{FROM_MESSAGE_LENGTH, MAX_LENGTH, UNTITLED};
use lecturo_domain::error::ErrorEnvelope;
use lecturo_domain::import_sniffing::{detect_format, sniff_header, HeaderFormat, ImportFormat};
use lecturo_domain::message_roles::{Message, MessageRole};
use lecturo_domain::providers::{
    base_url, default_provider, effective_base_url, find_provider, providers_in_order,
    DEFAULT_PROVIDER, PROVIDERS, PROVIDER_ORDER,
};
use lecturo_domain::skills::{
    parse_skill_manifest, starter_skills, SkillManifest, DEFAULT_SCOPE, DEFAULT_TRIGGER,
    MANIFEST_TEMPLATE_KEY, REQUIRED_FIELDS, SCOPES, STARTER_OUTCOME, TRIGGERS, TRIMMED_FIELDS,
};
use lecturo_domain::uuidv7::UuidV7;
use lecturo_domain::vision::{
    supports_vision, VisionOverrides, ANTHROPIC_PREFIXES, KIMI_PREFIXES, OPENAI_PREFIXES,
};
use lecturo_domain::{context_budget, normalize_title, title_from_message, window_for};
use serde_json::Value;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("spec")
        .join("fixtures")
}

fn load_fixture(name: &str) -> Value {
    let path = fixtures_dir().join(name);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
    let value: Value = serde_json::from_str(&text)
        .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
    assert_eq!(value["schemaVersion"], 1, "{name} schemaVersion");
    value
}

fn load_fixture_bytes(relative: &str) -> Vec<u8> {
    let path = fixtures_dir().join(relative);
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn hex_decode(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0, "hex string has even length");
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).expect("hex byte"))
        .collect()
}

fn string_list(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_str().expect("string item"))
        .collect()
}

#[test]
fn context_budget_matches_fixture() {
    let fixture = load_fixture("context-budget.json");
    let rules = &fixture["rules"];
    assert_eq!(rules["reservedOutput"].as_u64(), Some(RESERVED_OUTPUT));
    assert_eq!(rules["safety"].as_f64(), Some(SAFETY));
    assert_eq!(rules["minBudget"].as_u64(), Some(MIN_BUDGET));
    assert_eq!(rules["maxBudget"].as_u64(), Some(MAX_BUDGET));
    assert_eq!(rules["defaultBudget"].as_u64(), Some(DEFAULT_BUDGET));

    let fixture_windows = fixture["modelWindows"].as_array().expect("modelWindows");
    assert_eq!(fixture_windows.len(), MODEL_WINDOWS.len());
    for (entry, window) in fixture_windows.iter().zip(MODEL_WINDOWS) {
        assert_eq!(entry["pattern"].as_str(), Some(window.pattern));
        assert_eq!(entry["window"].as_u64(), Some(window.window));
        assert_eq!(window.pattern, window.pattern.to_lowercase());
    }

    for case in fixture["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("name");
        let model = case["model"].as_str().expect("model");
        assert_eq!(
            window_for(model),
            case["window"].as_u64(),
            "window for {name}"
        );
        assert_eq!(
            context_budget(model, case["override"].as_i64()),
            case["budget"].as_u64().expect("budget"),
            "budget for {name}"
        );
    }
}

#[test]
fn conversation_title_matches_fixture() {
    let fixture = load_fixture("conversation-title.json");
    let rules = &fixture["rules"];
    assert_eq!(rules["untitled"].as_str(), Some(UNTITLED));
    assert_eq!(rules["maxLength"].as_u64(), Some(MAX_LENGTH as u64));
    assert_eq!(
        rules["fromMessageLength"].as_u64(),
        Some(FROM_MESSAGE_LENGTH as u64)
    );

    for case in fixture["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("name");
        let input = case["input"].as_str().expect("input");
        let expected_normalize = case["normalize"].as_str().map(str::to_owned);
        let expected_from_message = case["fromMessage"].as_str().map(str::to_owned);
        assert_eq!(
            normalize_title(input),
            expected_normalize,
            "normalize {name}"
        );
        assert_eq!(
            title_from_message(input),
            expected_from_message,
            "fromMessage {name}"
        );
    }
}

#[test]
fn vision_matches_fixture() {
    let fixture = load_fixture("vision.json");
    let rules = &fixture["rules"];
    assert_eq!(string_list(&rules["openaiPrefixes"]), OPENAI_PREFIXES);
    assert_eq!(string_list(&rules["anthropicPrefixes"]), ANTHROPIC_PREFIXES);
    assert_eq!(string_list(&rules["kimiPrefixes"]), KIMI_PREFIXES);

    for case in fixture["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("name");
        let provider = case["provider"].as_str().expect("provider");
        let model = case["model"].as_str().expect("model");
        let mut overrides = VisionOverrides::new();
        for (key, value) in case["overrides"].as_object().expect("overrides") {
            overrides.insert(key.clone(), value.as_bool().expect("override bool"));
        }
        assert_eq!(
            supports_vision(provider, model, &overrides),
            case["expected"].as_bool().expect("expected"),
            "{name}"
        );
    }
}

#[test]
fn providers_match_fixture() {
    let fixture = load_fixture("providers.json");
    let rules = &fixture["rules"];
    assert_eq!(rules["defaultProvider"].as_str(), Some(DEFAULT_PROVIDER));
    assert_eq!(fixture["defaultProvider"].as_str(), Some(DEFAULT_PROVIDER));
    assert_eq!(default_provider().id, DEFAULT_PROVIDER);
    assert_eq!(string_list(&fixture["providerOrder"]), PROVIDER_ORDER);

    let fixture_providers = fixture["providers"].as_array().expect("providers");
    assert_eq!(fixture_providers.len(), PROVIDERS.len());
    for (expected, actual) in fixture_providers.iter().zip(PROVIDERS.iter()) {
        let name = expected["id"].as_str().expect("id");
        assert_eq!(expected["id"].as_str(), Some(actual.id), "{name} id");
        assert_eq!(
            expected["label"].as_str(),
            Some(actual.label),
            "{name} label"
        );
        let expected_base_url = match &expected["defaultBaseUrl"] {
            Value::Null => None,
            Value::String(url) => Some(url.as_str()),
            other => panic!("unexpected defaultBaseUrl for {name}: {other}"),
        };
        assert_eq!(
            expected_base_url, actual.default_base_url,
            "{name} defaultBaseUrl"
        );
        assert_eq!(
            expected["defaultModel"].as_str(),
            Some(actual.default_model),
            "{name} defaultModel"
        );
        assert_eq!(
            expected["requiresKey"].as_bool(),
            Some(actual.requires_key),
            "{name} requiresKey"
        );
        assert_eq!(
            expected["supported"].as_bool(),
            Some(actual.supported),
            "{name} supported"
        );
        assert_eq!(
            expected["anthropic"].as_bool(),
            Some(actual.anthropic),
            "{name} anthropic"
        );
    }

    let ordered: Vec<&str> = providers_in_order()
        .into_iter()
        .map(|provider| provider.id)
        .collect();
    assert_eq!(ordered, PROVIDER_ORDER);
    for id in PROVIDER_ORDER {
        assert!(
            find_provider(id).is_some(),
            "provider {id} is in the catalogue"
        );
    }

    let lecturo = find_provider("lecturo").expect("lecturo provider");
    assert_eq!(effective_base_url(lecturo, None), None);
    assert_eq!(
        effective_base_url(lecturo, Some("https://relay.example")),
        Some("https://relay.example")
    );
    assert_eq!(
        base_url("lecturo", Some("https://relay.example")),
        Some("https://relay.example")
    );
    assert_eq!(
        base_url("openai", Some("https://relay.example")),
        Some("https://api.openai.com/v1")
    );
}

fn manifest_from_value(value: &Value) -> SkillManifest {
    parse_skill_manifest(value).expect("valid manifest")
}

#[test]
fn skills_match_fixture() {
    let fixture = load_fixture("skills.json");
    let rules = &fixture["rules"];
    assert_eq!(string_list(&rules["requiredFields"]), REQUIRED_FIELDS);
    assert_eq!(string_list(&rules["trimmedFields"]), TRIMMED_FIELDS);
    assert_eq!(string_list(&rules["scopes"]), SCOPES);
    assert_eq!(string_list(&rules["triggers"]), TRIGGERS);
    assert_eq!(
        rules["manifestTemplateKey"].as_str(),
        Some(MANIFEST_TEMPLATE_KEY)
    );
    assert_eq!(rules["starterOutcome"].as_str(), Some(STARTER_OUTCOME));
    assert_eq!(rules["defaults"]["description"].as_str(), Some(""));
    assert_eq!(rules["defaults"]["author"], Value::Null);
    assert_eq!(rules["defaults"]["version"].as_str(), Some(""));
    assert_eq!(rules["defaults"]["scope"].as_str(), Some(DEFAULT_SCOPE));
    assert_eq!(rules["defaults"]["trigger"].as_str(), Some(DEFAULT_TRIGGER));
    assert_eq!(rules["defaults"]["price"], Value::Null);

    let starter = starter_skills();
    assert_eq!(
        serde_json::to_value(&starter).expect("serialize starter skills"),
        fixture["starterSkills"]
    );
    for value in fixture["starterSkills"].as_array().expect("starterSkills") {
        let parsed = manifest_from_value(value);
        assert_eq!(serde_json::to_value(parsed).expect("serialize"), *value);
    }

    for case in fixture["manifestCases"].as_array().expect("manifestCases") {
        let name = case["name"].as_str().expect("name");
        let parsed = parse_skill_manifest(&case["input"]);
        match &case["expected"] {
            Value::Null => assert!(parsed.is_none(), "{name} should be rejected"),
            expected => {
                let parsed = parsed.unwrap_or_else(|| panic!("{name} should parse"));
                assert_eq!(
                    serde_json::to_value(parsed).expect("serialize manifest"),
                    *expected,
                    "{name}"
                );
            }
        }
    }
    assert!(parse_skill_manifest(&serde_json::json!("not an object")).is_none());
    assert!(
        parse_skill_manifest(&serde_json::json!({"id": 1, "name": "x", "template": "t"})).is_none()
    );
}

#[test]
fn message_roles_match_fixture() {
    let fixture = load_fixture("message-roles.json");
    let fixture_roles: Vec<&str> = string_list(&fixture["roles"]);
    let roles: Vec<&str> = MessageRole::ALL.iter().map(|role| role.as_str()).collect();
    assert_eq!(roles, fixture_roles);
    assert_eq!(MessageRole::ALL.len(), 2, "there is no third stored role");

    assert_eq!(
        serde_json::to_value(Message::compact_summary()).expect("serialize summary"),
        fixture["compactSummary"]
    );
    let summary = Message::compact_summary();
    assert_eq!(summary.role, MessageRole::Assistant);
    assert!(summary.is_summary);
    assert!(!summary.superseded);
    assert!(summary.is_active());
    assert!(summary.is_sent_to_provider());
    assert_eq!(summary.provider_role(), MessageRole::Assistant);

    let superseded = Message::superseded(MessageRole::User);
    assert!(superseded.superseded);
    assert!(!superseded.is_active());
    assert!(!superseded.is_sent_to_provider());

    let provider_roles = fixture["providerRoles"].as_object().expect("providerRoles");
    assert_eq!(
        provider_roles["user"].as_str(),
        Some(MessageRole::User.provider_role().as_str())
    );
    assert_eq!(
        provider_roles["assistant"].as_str(),
        Some(MessageRole::Assistant.provider_role().as_str())
    );
    assert_eq!(
        provider_roles["summary"].as_str(),
        Some(summary.provider_role().as_str())
    );
}

fn header_format_name(format: Option<HeaderFormat>) -> Option<&'static str> {
    match format {
        Some(HeaderFormat::Pdf) => Some("pdf"),
        Some(HeaderFormat::Zip) => Some("zip"),
        None => None,
    }
}

fn import_format_name(format: Option<ImportFormat>) -> Option<&'static str> {
    match format {
        Some(ImportFormat::Pdf) => Some("pdf"),
        Some(ImportFormat::Epub) => Some("epub"),
        None => None,
    }
}

#[test]
fn import_sniffing_matches_fixture() {
    let fixture = load_fixture("import-sniffing.json");

    for case in fixture["headerCases"].as_array().expect("headerCases") {
        let name = case["name"].as_str().expect("name");
        let bytes = hex_decode(case["bytesHex"].as_str().expect("bytesHex"));
        let sniff = sniff_header(&bytes);
        assert_eq!(
            header_format_name(sniff.format),
            case["sniff"].as_str(),
            "sniff {name}"
        );
        assert_eq!(
            sniff.web_page,
            case["webPage"].as_bool().expect("webPage"),
            "webPage {name}"
        );
    }

    for case in fixture["fileCases"].as_array().expect("fileCases") {
        let name = case["path"].as_str().expect("path");
        let bytes = load_fixture_bytes(name);
        assert_eq!(
            import_format_name(detect_format(&bytes)),
            case["format"].as_str(),
            "format {name}"
        );
    }

    let download_page = load_fixture_bytes("files/not-a-book.txt");
    assert!(lecturo_domain::is_web_page(&download_page));
    assert!(!lecturo_domain::is_pdf(&download_page));
    assert!(!lecturo_domain::is_epub(&download_page));
}

fn is_valid_uuid_v7_text(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        match index {
            8 | 13 | 18 | 23 => {
                if *byte != b'-' {
                    return false;
                }
            }
            _ => {
                if !byte.is_ascii_digit() && !(b'a'..=b'f').contains(byte) {
                    return false;
                }
            }
        }
    }
    bytes[14] == b'7' && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
}

#[test]
fn uuidv7_matches_fixture() {
    let fixture = load_fixture("uuidv7.json");

    for case in fixture["generatorCases"]
        .as_array()
        .expect("generatorCases")
    {
        let name = case["name"].as_str().expect("name");
        let millis = case["unixMillis"].as_u64().expect("unixMillis");
        let random_bytes = hex_decode(case["random10Hex"].as_str().expect("random10Hex"));
        let random10: [u8; 10] = random_bytes.try_into().expect("10 random bytes");
        let uuid = UuidV7::from_parts(millis, random10);
        let expected = case["expected"].as_str().expect("expected");
        assert_eq!(uuid.to_string(), expected, "{name}");
        assert_eq!(uuid.timestamp_millis(), millis, "{name} timestamp");
        assert!(is_valid_uuid_v7_text(expected), "{name} pattern");
    }

    let earlier = UuidV7::from_parts(1_700_000_000_000, [0u8; 10]).to_string();
    let later = UuidV7::from_parts(1_735_689_600_000, [0u8; 10]).to_string();
    assert!(earlier < later, "UUIDv7 strings sort by timestamp");
}

#[test]
fn uuidv7_random_generator_produces_valid_ids() {
    let before = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_millis() as u64;
    let first = UuidV7::generate();
    let second = UuidV7::generate();
    let after = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_millis() as u64;

    let first_text = first.to_string();
    assert!(is_valid_uuid_v7_text(&first_text), "{first_text}");
    assert!(is_valid_uuid_v7_text(&second.to_string()));
    assert!(first.timestamp_millis() >= before && first.timestamp_millis() <= after);
    assert_ne!(first, second, "random bytes differ");
}

#[test]
fn error_envelope_matches_fixture() {
    let fixture = load_fixture("error-envelope.json");
    assert_eq!(
        string_list(&fixture["requiredFields"]),
        vec!["code", "message"]
    );
    assert_eq!(fixture["shape"]["error"]["code"].as_str(), Some("string"));
    assert_eq!(
        fixture["shape"]["error"]["message"].as_str(),
        Some("string")
    );

    for example in fixture["examples"].as_array().expect("examples") {
        let name = example["name"].as_str().expect("name");
        let body = &example["body"];
        let envelope: ErrorEnvelope =
            serde_json::from_value(body.clone()).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            serde_json::to_value(&envelope).expect("serialize envelope"),
            *body,
            "{name}"
        );
        let code = &envelope.error.code;
        assert!(
            !code.is_empty()
                && code.chars().all(|character| character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '_'),
            "{name} code is snake_case: {code}"
        );
        assert!(!envelope.error.message.is_empty(), "{name} message");
    }
}
