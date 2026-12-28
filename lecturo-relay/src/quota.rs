//! Device quotas: counters only, never content.

use serde::{Deserialize, Serialize};

use crate::config::RelayConfig;

/// What one device has spent in one day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceUsage {
    #[serde(default)]
    pub requests: i64,
    #[serde(default)]
    pub tokens: i64,
}

impl DeviceUsage {
    /// The usage `requests` calls and `tokens` tokens leave behind.
    pub fn plus(&self, requests: i64, tokens: i64) -> Self {
        Self {
            requests: self.requests + requests,
            tokens: self.tokens + tokens,
        }
    }
}

/// What a device is allowed per day. "free" is the only plan that exists; the
/// field is where a paid one would hang, decided here and never in the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub id: String,
    pub daily_requests: i64,
    pub daily_tokens: i64,
}

impl Plan {
    pub fn free(config: &RelayConfig) -> Self {
        Self {
            id: "free".to_owned(),
            daily_requests: config.free_daily_requests,
            daily_tokens: config.free_daily_tokens,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuotaVerdict {
    Allowed,
    Denied { message: String },
}

/// Whether `usage` leaves room for one more call under `plan`. Checked before
/// forwarding, so a denied device never spends upstream tokens.
pub fn quota_verdict(usage: DeviceUsage, plan: &Plan) -> QuotaVerdict {
    if usage.requests >= plan.daily_requests {
        return QuotaVerdict::Denied {
            message: format!(
                "Daily free limit reached ({} requests). It resets at midnight UTC.",
                plan.daily_requests
            ),
        };
    }
    if usage.tokens >= plan.daily_tokens {
        return QuotaVerdict::Denied {
            message: format!(
                "Daily free token budget reached ({} tokens). It resets at midnight UTC.",
                plan.daily_tokens
            ),
        };
    }
    QuotaVerdict::Allowed
}

/// The current UTC day key, formatted `YYYY-MM-DD`.
pub fn current_day_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(daily_requests: i64, daily_tokens: i64) -> Plan {
        Plan {
            id: "free".to_owned(),
            daily_requests,
            daily_tokens,
        }
    }

    #[test]
    fn usage_below_both_limits_is_allowed() {
        let plan = plan(3, 1_000);
        assert_eq!(
            quota_verdict(
                DeviceUsage {
                    requests: 2,
                    tokens: 999
                },
                &plan
            ),
            QuotaVerdict::Allowed
        );
        assert_eq!(
            quota_verdict(DeviceUsage::default(), &plan),
            QuotaVerdict::Allowed
        );
    }

    #[test]
    fn the_request_limit_denies_even_with_tokens_left() {
        let plan = plan(3, 1_000);
        let verdict = quota_verdict(
            DeviceUsage {
                requests: 3,
                tokens: 0,
            },
            &plan,
        );
        match verdict {
            QuotaVerdict::Denied { message } => {
                assert_eq!(
                    message,
                    "Daily free limit reached (3 requests). It resets at midnight UTC."
                );
            }
            QuotaVerdict::Allowed => panic!("request limit should deny"),
        }
    }

    #[test]
    fn the_token_limit_denies_even_with_requests_left() {
        let plan = plan(3, 1_000);
        let verdict = quota_verdict(
            DeviceUsage {
                requests: 1,
                tokens: 1_000,
            },
            &plan,
        );
        match verdict {
            QuotaVerdict::Denied { message } => {
                assert_eq!(
                    message,
                    "Daily free token budget reached (1000 tokens). It resets at midnight UTC."
                );
            }
            QuotaVerdict::Allowed => panic!("token limit should deny"),
        }
    }

    #[test]
    fn accrual_adds_to_both_counters() {
        assert_eq!(
            DeviceUsage {
                requests: 1,
                tokens: 100
            }
            .plus(1, 200),
            DeviceUsage {
                requests: 2,
                tokens: 300
            }
        );
    }

    #[test]
    fn the_day_key_is_a_utc_date() {
        let day = current_day_utc();
        assert_eq!(day.len(), 10);
        assert_eq!(&day[4..5], "-");
        assert_eq!(&day[7..8], "-");
        assert!(day.chars().enumerate().all(|(index, character)| {
            if index == 4 || index == 7 {
                character == '-'
            } else {
                character.is_ascii_digit()
            }
        }));
        assert!(chrono::NaiveDate::parse_from_str(&day, "%Y-%m-%d").is_ok());
    }
}
