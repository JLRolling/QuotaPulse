use serde::{Deserialize, Serialize};
use specta::Type;

/// Supported AI tools that QuotaPulse can auto-detect on Windows.
#[derive(
    Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord, Type,
)]
#[serde(rename_all = "camelCase")]
pub enum ProviderId {
    ClaudeCode,
    Antigravity,
    CodexCli,
    GeminiCli,
    Cursor,
    Ollama,
}

impl ProviderId {
    /// Human-readable name displayed in the flyout window.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => "Claude",
            Self::Antigravity => "Antigravity",
            Self::CodexCli => "Codex",
            Self::GeminiCli => "Gemini",
            Self::Cursor => "Cursor",
            Self::Ollama => "Ollama",
        }
    }

    /// Canonical list in deterministic display order.
    pub const ALL: [Self; 6] = [
        Self::ClaudeCode,
        Self::Antigravity,
        Self::CodexCli,
        Self::GeminiCli,
        Self::Cursor,
        Self::Ollama,
    ];
}

/// Real-time execution and user-attention state for a detected AI tool.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, Type)]
#[serde(rename_all = "camelCase")]
pub enum AgentAttentionState {
    #[default]
    Idle,
    Working,
    NeedsInput,
}

/// Whether a provider card shows quota bars or activity-only status.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default, Type)]
#[serde(rename_all = "camelCase")]
pub enum DisplayMode {
    #[default]
    Quota,
    Activity,
}

/// Time-window category used to differentiate 5h rolling vs 7d weekly bars.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub enum WindowKind {
    Short,
    Weekly,
}

/// A single quota progress row (e.g. `5h`, `7d Weekly`, `Gemini 5h`, `Partner 7d`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Type)]
#[serde(rename_all = "camelCase")]
pub struct QuotaWindow {
    pub label: String,
    pub kind: WindowKind,
    /// Usage percentage clamped to `0.0..=100.0`, or `None` if unavailable offline.
    pub used_percent: Option<f64>,
    /// Formatted reset time or countdown (e.g., `"2h 18m"` or `"Thu 14:00"`).
    pub resets_label: String,
    /// Reset instant as Unix seconds (`f64` keeps specta output a plain `number`).
    pub resets_at_unix: Option<f64>,
}

/// Lightweight identifier and display name for installed providers (including hidden ones).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMeta {
    pub id: ProviderId,
    pub name: String,
}

/// Aggregated state for a single auto-detected AI provider.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub id: ProviderId,
    pub name: String,
    pub attention: AgentAttentionState,
    pub primary_percent: Option<f64>,
    pub weekly_percent: Option<f64>,
    pub windows: Vec<QuotaWindow>,
    pub data_source: String,
    pub can_focus_window: bool,
    pub display_mode: DisplayMode,
    pub detail_label: Option<String>,
}
