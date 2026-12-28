//! Model context windows and the compaction budget derived from them.
//!
//! Pinned by `spec/fixtures/context-budget.json`.

/// Room kept for the reply the next call will ask for.
pub const RESERVED_OUTPUT: u64 = 4_000;
/// Safety margin applied to the remaining window.
pub const SAFETY: f64 = 0.85;
/// The smallest budget a known model may receive.
pub const MIN_BUDGET: u64 = 2_000;
/// The largest budget a known model may receive.
pub const MAX_BUDGET: u64 = 32_000;
/// The budget for a model we do not recognise.
pub const DEFAULT_BUDGET: u64 = 8_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelWindow {
    pub pattern: &'static str,
    pub window: u64,
}

/// Known windows in match order: lowercase substring, first match wins.
pub const MODEL_WINDOWS: &[ModelWindow] = &[
    ModelWindow {
        pattern: "moonshot-v1-128k",
        window: 128_000,
    },
    ModelWindow {
        pattern: "moonshot-v1-32k",
        window: 32_000,
    },
    ModelWindow {
        pattern: "moonshot-v1-8k",
        window: 8_000,
    },
    ModelWindow {
        pattern: "moonshot",
        window: 8_000,
    },
    ModelWindow {
        pattern: "gpt-4.1",
        window: 1_000_000,
    },
    ModelWindow {
        pattern: "gpt-4o",
        window: 128_000,
    },
    ModelWindow {
        pattern: "o3",
        window: 200_000,
    },
    ModelWindow {
        pattern: "o4",
        window: 200_000,
    },
    ModelWindow {
        pattern: "claude",
        window: 200_000,
    },
    ModelWindow {
        pattern: "deepseek",
        window: 64_000,
    },
    ModelWindow {
        pattern: "gemini",
        window: 1_000_000,
    },
];

/// The context window of `model`, or `None` when no known pattern matches.
pub fn window_for(model: &str) -> Option<u64> {
    let name = model.to_lowercase();
    MODEL_WINDOWS
        .iter()
        .find(|candidate| name.contains(candidate.pattern))
        .map(|candidate| candidate.window)
}

/// The compaction budget for `model`.
///
/// A positive `override_budget` wins outright. Otherwise a known window yields
/// `clamp(floor((window - RESERVED_OUTPUT) * SAFETY), MIN_BUDGET, MAX_BUDGET)`,
/// and an unknown model yields `DEFAULT_BUDGET`.
pub fn context_budget(model: &str, override_budget: Option<i64>) -> u64 {
    if let Some(override_budget) = override_budget {
        if override_budget > 0 {
            return override_budget as u64;
        }
    }

    let Some(window) = window_for(model) else {
        return DEFAULT_BUDGET;
    };

    let available = window as i64 - RESERVED_OUTPUT as i64;
    let scaled = (available as f64 * SAFETY).floor() as i64;
    scaled.clamp(MIN_BUDGET as i64, MAX_BUDGET as i64) as u64
}
