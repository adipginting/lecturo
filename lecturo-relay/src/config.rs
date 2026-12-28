use std::collections::HashMap;
use std::fmt;

pub const DEFAULT_PORT: u16 = 8787;
pub const DEFAULT_FREE_DAILY_REQUESTS: i64 = 50;
pub const DEFAULT_FREE_DAILY_TOKENS: i64 = 100_000;
pub const DEFAULT_QUOTA_FILE: &str = "relay-quota.json";

/// Everything the relay is told by its environment; there is no other
/// configuration, and no configuration state changes at runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayConfig {
    pub port: u16,
    pub upstream_base_url: String,
    pub upstream_api_key: String,
    pub model: String,
    pub free_daily_requests: i64,
    pub free_daily_tokens: i64,
    pub quota_file: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub variable: &'static str,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Missing required environment variable {}",
            self.variable
        )
    }
}

impl std::error::Error for ConfigError {}

fn required(env: &HashMap<String, String>, name: &'static str) -> Result<String, ConfigError> {
    env.get(name)
        .filter(|value| !value.trim().is_empty())
        .cloned()
        .ok_or(ConfigError { variable: name })
}

fn parse_or(value: Option<&String>, default: impl FnOnce() -> i64) -> i64 {
    value
        .and_then(|raw| raw.parse::<i64>().ok())
        .unwrap_or_else(default)
}

impl RelayConfig {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_map(std::env::vars())
    }

    /// Read the configuration from an arbitrary environment map. Tests use this
    /// instead of mutating process-global environment variables.
    pub fn from_env_map<I, K, V>(env: I) -> Result<Self, ConfigError>
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        let env: HashMap<String, String> = env
            .into_iter()
            .map(|(key, value)| (key.into(), value.into()))
            .collect();

        let port = env
            .get("RELAY_PORT")
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(DEFAULT_PORT);
        let upstream_base_url = required(&env, "UPSTREAM_BASE_URL")?
            .trim_end_matches('/')
            .to_owned();
        let upstream_api_key = required(&env, "UPSTREAM_API_KEY")?;
        let model = required(&env, "UPSTREAM_MODEL")?;
        let free_daily_requests = parse_or(env.get("FREE_DAILY_REQUESTS"), || {
            DEFAULT_FREE_DAILY_REQUESTS
        });
        let free_daily_tokens =
            parse_or(env.get("FREE_DAILY_TOKENS"), || DEFAULT_FREE_DAILY_TOKENS);
        let quota_file = env
            .get("QUOTA_FILE")
            .filter(|value| !value.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| DEFAULT_QUOTA_FILE.to_owned());

        Ok(Self {
            port,
            upstream_base_url,
            upstream_api_key,
            model,
            free_daily_requests,
            free_daily_tokens,
            quota_file,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quota::Plan;

    fn required_env() -> HashMap<String, String> {
        HashMap::from([
            (
                "UPSTREAM_BASE_URL".to_owned(),
                "https://api.example.com/v1/".to_owned(),
            ),
            ("UPSTREAM_API_KEY".to_owned(), "sk-test".to_owned()),
            ("UPSTREAM_MODEL".to_owned(), "vision-model".to_owned()),
        ])
    }

    #[test]
    fn defaults_apply_and_required_variables_are_read() {
        let config = RelayConfig::from_env_map(required_env()).expect("config");
        assert_eq!(config.port, 8787);
        assert_eq!(config.upstream_base_url, "https://api.example.com/v1");
        assert_eq!(config.upstream_api_key, "sk-test");
        assert_eq!(config.model, "vision-model");
        assert_eq!(config.free_daily_requests, 50);
        assert_eq!(config.free_daily_tokens, 100_000);
        assert_eq!(config.quota_file, "relay-quota.json");
    }

    #[test]
    fn a_missing_required_variable_is_refused_at_startup() {
        for missing in ["UPSTREAM_BASE_URL", "UPSTREAM_API_KEY", "UPSTREAM_MODEL"] {
            let mut env = required_env();
            env.remove(missing);
            let error = RelayConfig::from_env_map(env).expect_err("missing variable is refused");
            assert_eq!(error.variable, missing);
            assert!(error.to_string().contains(missing));
        }

        let mut env = required_env();
        env.insert("UPSTREAM_MODEL".to_owned(), "   ".to_owned());
        let error = RelayConfig::from_env_map(env).expect_err("blank variable is refused");
        assert_eq!(error.variable, "UPSTREAM_MODEL");
    }

    #[test]
    fn the_free_plan_takes_its_limits_from_the_environment() {
        let mut env = required_env();
        env.insert("FREE_DAILY_REQUESTS".to_owned(), "7".to_owned());
        env.insert("FREE_DAILY_TOKENS".to_owned(), "42".to_owned());
        env.insert("RELAY_PORT".to_owned(), "9000".to_owned());
        env.insert("QUOTA_FILE".to_owned(), "/data/quota.json".to_owned());
        let config = RelayConfig::from_env_map(env).expect("config");

        assert_eq!(config.port, 9000);
        assert_eq!(config.quota_file, "/data/quota.json");
        assert_eq!(
            Plan::free(&config),
            Plan {
                id: "free".to_owned(),
                daily_requests: 7,
                daily_tokens: 42,
            }
        );
    }

    #[test]
    fn invalid_optional_values_fall_back_to_defaults() {
        let mut env = required_env();
        env.insert("RELAY_PORT".to_owned(), "not-a-port".to_owned());
        env.insert("FREE_DAILY_REQUESTS".to_owned(), "many".to_owned());
        env.insert("FREE_DAILY_TOKENS".to_owned(), "lots".to_owned());
        env.insert("QUOTA_FILE".to_owned(), "  ".to_owned());
        let config = RelayConfig::from_env_map(env).expect("config");

        assert_eq!(config.port, DEFAULT_PORT);
        assert_eq!(config.free_daily_requests, DEFAULT_FREE_DAILY_REQUESTS);
        assert_eq!(config.free_daily_tokens, DEFAULT_FREE_DAILY_TOKENS);
        assert_eq!(config.quota_file, DEFAULT_QUOTA_FILE);
    }
}
