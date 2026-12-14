use crate::config::constants::{NEEDS_INPUT_TTL_SECS, WORKING_STATE_TTL_SECS};
use crate::models::provider::AgentAttentionState;

/// Raw signal input evaluated by the pure attention state machine.
#[derive(Debug, Clone, Default)]
pub struct AttentionSignals {
    pub hook_needs_input_at: Option<i64>,
    pub hook_stopped_at: Option<i64>,
    pub hook_working_at: Option<i64>,
    pub last_activity_at: Option<i64>,
    pub process_running: bool,
}

/// Evaluates deterministic `NeedsInput > Working > Idle` state with TTL expiration.
pub fn evaluate_attention_state(
    signals: &AttentionSignals,
    now_unix_secs: i64,
) -> AgentAttentionState {
    if let Some(needs_at) = signals.hook_needs_input_at {
        let within_ttl = now_unix_secs.saturating_sub(needs_at) <= NEEDS_INPUT_TTL_SECS;
        let cleared_by_stop = signals
            .hook_stopped_at
            .is_some_and(|stopped_at| stopped_at > needs_at);
        let cleared_by_work = signals
            .hook_working_at
            .is_some_and(|working_at| working_at > needs_at);
        if within_ttl && !cleared_by_stop && !cleared_by_work {
            return AgentAttentionState::NeedsInput;
        }
    }

    let latest_activity = match (signals.last_activity_at, signals.hook_working_at) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };

    if signals.process_running {
        if let Some(activity_at) = latest_activity {
            if now_unix_secs.saturating_sub(activity_at) <= WORKING_STATE_TTL_SECS {
                return AgentAttentionState::Working;
            }
        }
    }

    AgentAttentionState::Idle
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_needs_input_over_working_until_cleared_or_expired() {
        let now = 10_000;
        let sig = AttentionSignals {
            hook_needs_input_at: Some(9_990),
            hook_stopped_at: Some(9_900),
            hook_working_at: None,
            last_activity_at: Some(9_995),
            process_running: true,
        };
        assert_eq!(
            evaluate_attention_state(&sig, now),
            AgentAttentionState::NeedsInput
        );

        let cleared = AttentionSignals {
            hook_needs_input_at: Some(9_950),
            hook_stopped_at: Some(9_980),
            hook_working_at: None,
            last_activity_at: Some(9_980),
            process_running: true,
        };
        assert_eq!(
            evaluate_attention_state(&cleared, now),
            AgentAttentionState::Working
        );

        let cleared_by_work = AttentionSignals {
            hook_needs_input_at: Some(9_950),
            hook_stopped_at: None,
            hook_working_at: Some(9_985),
            last_activity_at: None,
            process_running: true,
        };
        assert_eq!(
            evaluate_attention_state(&cleared_by_work, now),
            AgentAttentionState::Working
        );
    }

    #[test]
    fn reports_working_when_process_is_running_with_recent_activity() {
        let now = 10_000;
        let active = AttentionSignals {
            hook_needs_input_at: None,
            hook_stopped_at: None,
            hook_working_at: None,
            last_activity_at: Some(9_970),
            process_running: true,
        };
        assert_eq!(
            evaluate_attention_state(&active, now),
            AgentAttentionState::Working
        );
    }

    #[test]
    fn decays_working_to_idle_after_ttl_or_when_process_exits() {
        let now = 10_000;
        let stale_activity = AttentionSignals {
            hook_needs_input_at: None,
            hook_stopped_at: None,
            hook_working_at: None,
            last_activity_at: Some(9_800),
            process_running: true,
        };
        assert_eq!(
            evaluate_attention_state(&stale_activity, now),
            AgentAttentionState::Idle
        );

        let dead_process = AttentionSignals {
            hook_needs_input_at: None,
            hook_stopped_at: None,
            hook_working_at: None,
            last_activity_at: Some(9_998),
            process_running: false,
        };
        assert_eq!(
            evaluate_attention_state(&dead_process, now),
            AgentAttentionState::Idle
        );
    }
}
