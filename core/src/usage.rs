//! What a phone can read of provider usage today: the limits of the provider each bot talks on,
//! as its computer tells another device in the bot's chat stream (`talk.usage`). Desktop's usage
//! page (history, every provider's limits) is not served to phones; docs/phone-home.md says what
//! would be needed.

use super::lists::unix_ms;
use super::thread::limited;
use serde_json::Value;

/// Desktop keeps at most this many limits per reading (`MAX_TALK_LIMITS`).
const MAX_LIMITS: usize = 8;

#[derive(Clone, Debug, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileUsageLimit {
    /// Desktop's label for the window ("5-hour", "Weekly").
    pub label: String,
    /// Share left, 0 to 100.
    pub left: f64,
    /// When it next resets, Unix milliseconds.
    pub resets_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct MobileTalkUsage {
    /// `shown`, `reading`, `no_info`, `read_failed` or `no_model`, as desktop says.
    pub state: String,
    pub provider: Option<String>,
    pub limits: Vec<MobileUsageLimit>,
    /// Share left of a key's spend budget, 0 to 100.
    pub budget_left: Option<f64>,
    /// Sign-ins a pooled reading counts: active, total.
    pub accounts: Option<Vec<u32>>,
    /// When the computer read it, Unix milliseconds on that computer's clock.
    pub read_at: Option<i64>,
}

fn share(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|left| left.is_finite())
        .map(|left| left.clamp(0.0, 100.0))
}

/// One limit as it stands at `now`: a pooled limit moves along its steps as each sign-in resets.
fn limit(value: &Value, now: i64) -> Option<MobileUsageLimit> {
    let label = value["label"].as_str().filter(|label| !label.is_empty())?;
    let mut left = share(&value["left"])?;
    let mut resets_at = unix_ms(&value["resetsAt"]);
    if let Some(steps) = value["steps"].as_array() {
        let mut steps: Vec<(i64, f64, Option<i64>)> = steps
            .iter()
            .take(64)
            .filter_map(|step| {
                Some((
                    unix_ms(&step["at"])?,
                    share(&step["left"])?,
                    unix_ms(&step["resetsAt"]),
                ))
            })
            .collect();
        steps.sort_by_key(|step| step.0);
        if let Some(passed) = steps.iter().rev().find(|step| step.0 <= now) {
            left = passed.1;
            resets_at = passed.2.or(resets_at);
        }
        if let Some(next) = steps.iter().find(|step| step.0 > now) {
            resets_at = Some(next.0);
        }
    }
    Some(MobileUsageLimit {
        label: limited(label, 64),
        left,
        resets_at,
    })
}

pub(crate) fn talk_usage(value: &Value) -> Option<MobileTalkUsage> {
    talk_usage_at(value, now_ms())
}

pub(crate) fn talk_usage_at(value: &Value, now: i64) -> Option<MobileTalkUsage> {
    let state = value["state"].as_str().filter(|state| {
        matches!(
            *state,
            "shown" | "reading" | "no_info" | "read_failed" | "no_model"
        )
    })?;
    let accounts = match (
        value["accounts"]["active"].as_u64(),
        value["accounts"]["total"].as_u64(),
    ) {
        (Some(active), Some(total)) => Some(vec![active.min(999) as u32, total.min(999) as u32]),
        _ => None,
    };
    Some(MobileTalkUsage {
        state: state.into(),
        provider: value["provider"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(|id| limited(id, 64)),
        limits: value["limits"]
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_LIMITS)
            .filter_map(|row| limit(row, now))
            .collect(),
        budget_left: share(&value["budgetLeft"]),
        accounts,
        read_at: unix_ms(&value["readAt"]),
    })
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn pooled_limits_follow_their_steps_and_odd_readings_are_dropped() {
        let at = |text: &str| unix_ms(&json!(text)).unwrap();
        let now = at("2026-12-01T12:00:00Z");
        let usage = talk_usage_at(
            &json!({
                "state":"shown","provider":"claude","readAt":"2026-12-01T11:58:00Z",
                "accounts":{"active":2,"total":3},
                "limits":[
                    {"label":"5-hour","left":72.4,"resetsAt":"2026-12-01T15:40:00Z"},
                    {"label":"Weekly","left":10,"steps":[
                        {"at":"2026-12-01T11:00:00Z","left":40,"resetsAt":"2026-12-08T00:00:00Z"},
                        {"at":"2026-12-02T09:00:00Z","left":80}
                    ]},
                    {"label":"Broken","left":"lots"},
                    {"label":"Over","left":180}
                ]
            }),
            now,
        )
        .unwrap();
        assert_eq!(usage.provider.as_deref(), Some("claude"));
        assert_eq!(usage.accounts, Some(vec![2, 3]));
        assert_eq!(usage.read_at, Some(at("2026-12-01T11:58:00Z")));
        let limits: Vec<_> = usage
            .limits
            .iter()
            .map(|limit| (limit.label.as_str(), limit.left, limit.resets_at))
            .collect();
        assert_eq!(
            limits,
            vec![
                ("5-hour", 72.4, Some(at("2026-12-01T15:40:00Z"))),
                // The step that has passed counts; the next one is when it changes again.
                ("Weekly", 40.0, Some(at("2026-12-02T09:00:00Z"))),
                ("Over", 100.0, None),
            ]
        );
        assert!(talk_usage_at(&json!({"state":"made-up"}), now).is_none());
        assert!(talk_usage_at(&Value::Null, now).is_none());
    }
}
