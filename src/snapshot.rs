use crate::quota::ResetTime;
use serde_json::Value;
use std::path::Path;

pub struct Snapshot<'a> {
    thread: &'a Value,
    account: &'a Value,
    app: &'a Value,
    config: &'a Value,
}

impl<'a> Snapshot<'a> {
    pub fn new(value: &'a Value) -> Self {
        Self {
            thread: &value["thread"],
            account: &value["account"],
            app: &value["app"],
            config: &value["config"],
        }
    }

    pub fn id(&self) -> Option<&'a str> {
        self.thread["id"]
            .as_str()
            .filter(|id| !id.trim().is_empty() && id.len() <= 256)
    }

    pub fn model(&self) -> &'a str {
        self.model_name().unwrap_or("Codex")
    }

    fn model_name(&self) -> Option<&'a str> {
        nonempty(&self.thread["model"]["display_name"])
            .or_else(|| nonempty(&self.thread["model"]["id"]))
    }

    pub fn model_with_reasoning(&self) -> Option<String> {
        let mut label = self.model_name()?.to_owned();
        for part in self.model_details() {
            label.push(' ');
            label.push_str(&part);
        }
        Some(label)
    }

    pub fn model_details(&self) -> impl Iterator<Item = String> {
        let reasoning = self
            .reasoning()
            .map(|effort| if effort == "none" { "default" } else { effort });
        let tier = nonempty(&self.thread["model"]["service_tier_display_name"])
            .or_else(|| self.service_tier().filter(|tier| *tier != "Standard"));
        [reasoning, tier]
            .into_iter()
            .flatten()
            .map(str::to_lowercase)
    }

    pub fn service_tier(&self) -> Option<&'a str> {
        let model = &self.thread["model"];
        nonempty(&model["service_tier_display_name"]).or_else(|| {
            match nonempty(&model["service_tier"])? {
                "normal" | "standard" | "default" => Some("Standard"),
                "fast" | "priority" => Some("Fast"),
                "flex" => Some("Flex"),
                other => Some(other),
            }
        })
    }

    pub fn daybreak(&self) -> Option<&'static str> {
        match self.thread["model"]["access_program"].as_str()? {
            "daybreak_blue" | "daybreak_red" => Some("Daybreak on"),
            "standard" => Some("Daybreak off"),
            _ => None,
        }
    }

    pub fn raw_output(&self) -> Option<&'static str> {
        (self.app["display_mode"] == "raw").then_some("raw output")
    }

    pub fn cli_version(&self) -> Option<&'a str> {
        nonempty(&self.app["cli_version"])
    }

    pub fn supports_columns(&self) -> bool {
        // The col element shipped before versioned UI extensions.
        self.app["ui_extensions_version"]
            .as_u64()
            .is_some_and(|v| v >= 1)
            || self.cli_version().is_some_and(|version| {
                let version = version.trim_start_matches('v');
                if let Some(alpha) = version.strip_prefix("0.174.0-alpha.") {
                    return alpha
                        .split('.')
                        .next()
                        .and_then(|n| n.parse::<u32>().ok())
                        .is_some_and(|n| n >= 5);
                }
                let mut parts = version.split('.');
                let major = parts.next().and_then(|n| n.parse::<u32>().ok());
                let minor = parts.next().and_then(|n| n.parse::<u32>().ok());
                matches!((major, minor), (Some(1..), _) | (Some(0), Some(174..)))
            })
    }

    pub fn profile(&self) -> Option<&'a str> {
        nonempty(&self.config["profile"])
    }

    pub fn current_dir(&self) -> Option<&'a str> {
        self.thread["workspace"]["cwd"]
            .as_str()
            .filter(|path| !path.is_empty())
    }

    pub fn cwd(&self) -> Option<&'a Path> {
        self.current_dir()
            .map(Path::new)
            .filter(|path| path.is_absolute())
    }

    pub fn provider(&self) -> Option<&'a str> {
        nonempty(&self.thread["model"]["provider"])
    }

    pub fn reasoning(&self) -> Option<&'a str> {
        nonempty(&self.thread["model"]["reasoning_level"])
    }

    pub fn agent(&self) -> Option<&'a str> {
        nonempty(&self.thread["agent"]["state"])
    }

    pub fn thread_name(&self) -> Option<&'a str> {
        nonempty(&self.thread["name"])
    }

    pub fn workspace_headline(&self) -> Option<&'a str> {
        nonempty(&self.account["workspace"]["headline"])
    }

    pub fn permissions(&self) -> Option<&'a str> {
        let permissions = &self.thread["permissions"];
        nonempty(&permissions["display_name"])
            .or_else(|| nonempty(&permissions["profile_id"]).filter(|id| !id.starts_with(':')))
            .or_else(|| match permissions["type"].as_str()? {
                "disabled" => Some("Full Access"),
                "managed" => Some("Managed sandbox"),
                "external" => Some("External sandbox"),
                _ => None,
            })
    }

    pub fn approval_mode(&self) -> Option<&'a str> {
        let approval = &self.thread["approval"];
        match nonempty(&approval["policy"])? {
            "on-request" => Some(match approval["reviewer"].as_str() {
                Some("auto-review") => "Approve for me",
                Some("user") => "Ask for approval",
                _ => "on-request",
            }),
            policy => Some(policy),
        }
    }

    pub fn input_tokens(&self) -> Option<u64> {
        self.thread["usage"]["total"]["total_input_tokens"].as_u64()
    }

    fn cache_read_input_tokens(&self) -> Option<u64> {
        self.thread["usage"]["total"]["cache_read_input_tokens"].as_u64()
    }

    pub fn cache_hit_rate(&self) -> Option<f64> {
        let total = self.input_tokens()?;
        let cached = self.cache_read_input_tokens()?;
        if total == 0 || cached > total {
            return None;
        }
        Some(100.0 * cached as f64 / total as f64)
    }

    pub fn output_tokens(&self) -> Option<u64> {
        self.thread["usage"]["total"]["output_tokens"].as_u64()
    }

    pub fn used_tokens(&self) -> Option<u64> {
        let cached = self.cache_read_input_tokens()?;
        Some(
            self.input_tokens()?
                .saturating_sub(cached)
                .saturating_add(self.output_tokens()?),
        )
    }

    pub fn context_window_size(&self) -> Option<u64> {
        self.thread["usage"]["context"]["context_window_size"].as_u64()
    }

    pub fn context_tokens(&self) -> Option<u64> {
        self.thread["usage"]["context"]["used_tokens"].as_u64()
    }

    pub fn context_used(&self) -> Option<f64> {
        let context = &self.thread["usage"]["context"];
        let used = context["used_percentage"].as_f64().or_else(|| {
            let window = self.context_window_size().filter(|size| *size > 0)?;
            Some(100.0 * self.context_tokens()? as f64 / window as f64)
        })?;
        Some(used.clamp(0.0, 100.0))
    }

    pub fn context_remaining(&self) -> Option<f64> {
        self.context_used().map(remaining)
    }

    pub fn thread_credits(&self) -> Option<f64> {
        self.cost("total_credits")
    }

    pub fn thread_cost(&self) -> Option<f64> {
        self.cost("total_cost_usd")
    }

    fn cost(&self, key: &str) -> Option<f64> {
        self.thread["usage"]["cost"][key]
            .as_f64()
            .filter(|cost| *cost >= 0.0)
    }

    pub fn limit_remaining(&self, period: Period) -> Option<f64> {
        self.limit_used(period).map(remaining)
    }

    pub fn limit_used(&self, period: Period) -> Option<f64> {
        let (mut exact, conventional) = self.limit_windows(period)?;
        exact
            .find_map(|window| window["used_percent"].as_f64())
            .or_else(|| conventional?["used_percent"].as_f64())
            .map(|percent| percent.clamp(0.0, 100.0))
    }

    pub fn limit_reset(&self, period: Period) -> Option<ResetTime> {
        let (mut exact, conventional) = self.limit_windows(period)?;
        let read = |window: &Value| ResetTime::from_unix(window["resets_at"].as_u64()?);
        // An explicitly matched window is authoritative even if its deadline is missing.
        match exact.next() {
            Some(window) => read(window).or_else(|| exact.find_map(read)),
            None => read(conventional?),
        }
    }

    fn limit_windows(
        &self,
        period: Period,
    ) -> Option<(impl Iterator<Item = &'a Value>, Option<&'a Value>)> {
        let limits = self.account["rate_limits"].as_array()?;
        let official = limits.iter().find(|limit| limit["limit_id"] == "codex");
        // Older or partial snapshots may omit the ID for a single account bucket.
        let limits = official.or_else(|| {
            (limits.len() == 1 && limits[0]["limit_id"].is_null()).then(|| &limits[0])
        })?;
        let primary = &limits["primary_limit"];
        let secondary = &limits["secondary_limit"];
        let conventional = match period {
            Period::FiveHour => primary,
            Period::Weekly => secondary,
        };
        let minutes = period.minutes();
        let exact = [primary, secondary]
            .into_iter()
            .filter(move |window| window["window_minutes"].as_u64() == Some(minutes));
        Some((
            exact,
            conventional["window_minutes"]
                .is_null()
                .then_some(conventional),
        ))
    }
}

#[derive(Clone, Copy)]
pub enum Period {
    FiveHour,
    Weekly,
}

impl Period {
    pub fn minutes(self) -> u64 {
        match self {
            Self::FiveHour => 300,
            Self::Weekly => 10_080,
        }
    }
}

fn nonempty(value: &Value) -> Option<&str> {
    value
        .as_str()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

fn remaining(used: f64) -> f64 {
    (100.0 - used).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tolerates_wrong_types_and_unknown_fields() {
        let data = json!({"account": false, "future": "ignored", "thread": {
            "id": "a", "model": {"display_name": [], "id": "m", "provider": "p"},
            "agent": {"state": "future-state"}, "usage": {"total":{"output_tokens": -2},
            "context":{"used_percentage":"invalid", "used_tokens": 25, "context_window_size":100}}
        }});
        let snapshot = Snapshot::new(&data);
        assert_eq!(snapshot.model(), "m");
        assert_eq!(snapshot.provider(), Some("p"));
        assert_eq!(snapshot.agent(), Some("future-state"));
        assert_eq!(snapshot.output_tokens(), None);
        assert_eq!(snapshot.context_remaining(), Some(75.0));
        assert_eq!(snapshot.limit_remaining(Period::FiveHour), None);
    }

    #[test]
    fn daybreak_maps_only_explicit_access_programs() {
        for (value, expected) in [
            (json!("daybreak_blue"), Some("Daybreak on")),
            (json!("daybreak_red"), Some("Daybreak on")),
            (json!("standard"), Some("Daybreak off")),
            (json!(null), None),
            (json!("future_program"), None),
        ] {
            let data = json!({"thread":{"model":{"access_program":value}}});
            assert_eq!(Snapshot::new(&data).daybreak(), expected);
        }
        assert_eq!(Snapshot::new(&Value::Null).daybreak(), None);
    }

    #[test]
    fn token_totals_and_context_use_independent_snapshot_fields() {
        let mut data = json!({"thread":{"usage":{
            "total":{"total_input_tokens":150,"cache_read_input_tokens":180,"output_tokens":20},
            "context":{"context_window_size":400,"used_tokens":100}
        }}});
        let snapshot = Snapshot::new(&data);
        assert_eq!(snapshot.input_tokens(), Some(150));
        assert_eq!(snapshot.used_tokens(), Some(20));
        assert_eq!(snapshot.context_used(), Some(25.0));
        data["thread"]["usage"]["total"]["cache_read_input_tokens"] = Value::Null;
        assert_eq!(Snapshot::new(&data).used_tokens(), None);
    }

    #[test]
    fn cache_hit_rate_uses_only_reported_cache_reads_and_total_input() {
        for (total, expected) in [
            (
                json!({"total_input_tokens":200,"cache_read_input_tokens":125,
                "cache_write_input_tokens":50,"output_tokens":900}),
                Some(62.5),
            ),
            (
                json!({"total_input_tokens":100,"cache_read_input_tokens":0}),
                Some(0.0),
            ),
            (
                json!({"total_input_tokens":u64::MAX,"cache_read_input_tokens":u64::MAX}),
                Some(100.0),
            ),
            (
                json!({"total_input_tokens":0,"cache_read_input_tokens":0}),
                None,
            ),
            (
                json!({"total_input_tokens":10,"cache_read_input_tokens":11}),
                None,
            ),
            (
                json!({"total_input_tokens":10,"cache_read_input_tokens":null}),
                None,
            ),
            (
                json!({"total_input_tokens":10,"cache_read_input_tokens":"1"}),
                None,
            ),
            (json!({"cache_read_input_tokens":8}), None),
            (Value::Null, None),
        ] {
            let data = json!({"thread":{"usage":{"total":total}}});
            assert_eq!(Snapshot::new(&data).cache_hit_rate(), expected, "{data}");
        }
    }

    #[test]
    fn selects_codex_and_matches_window_duration_before_slot() {
        let data = json!({"account":{"rate_limits":[
            {"limit_id":"other","primary_limit":{"window_minutes":300,"used_percent":5}},
            {"limit_id":"codex","primary_limit":{"window_minutes":10080,"used_percent":17.5},
             "secondary_limit":{"window_minutes":300,"used_percent":110}}
        ]}});
        let snapshot = Snapshot::new(&data);
        assert_eq!(snapshot.limit_remaining(Period::FiveHour), Some(0.0));
        assert_eq!(snapshot.limit_remaining(Period::Weekly), Some(82.5));
    }

    #[test]
    fn infers_traditional_slots_only_when_duration_is_missing() {
        let data = json!({"account":{"rate_limits":[{"limit_id":"codex",
            "primary_limit":{"window_minutes":60,"used_percent":30},
            "secondary_limit":{"window_minutes":null,"used_percent":45}
        }]}});
        let snapshot = Snapshot::new(&data);
        assert_eq!(snapshot.limit_remaining(Period::FiveHour), None);
        assert_eq!(snapshot.limit_remaining(Period::Weekly), Some(55.0));
    }

    #[test]
    fn reset_selection_uses_duration_then_legacy_slots_and_rejects_invalid_values() {
        let mut data = json!({"account":{"rate_limits":[{"limit_id":"codex",
            "primary_limit":{"window_minutes":10080,"resets_at":2000,"used_percent":60},
            "secondary_limit":{"window_minutes":300,"resets_at":1000}
        }]}});
        let snapshot = Snapshot::new(&data);
        assert_eq!(
            snapshot.limit_reset(Period::FiveHour),
            ResetTime::from_unix(1000)
        );
        assert_eq!(
            snapshot.limit_reset(Period::Weekly),
            ResetTime::from_unix(2000)
        );
        data["account"]["rate_limits"][0]["primary_limit"]["window_minutes"] = Value::Null;
        for bad in [
            Value::Null,
            json!("1000"),
            json!(-1),
            json!(0),
            json!(1.5),
            json!(253_402_300_800_u64),
        ] {
            data["account"]["rate_limits"][0]["secondary_limit"]["resets_at"] = bad;
            let snapshot = Snapshot::new(&data);
            assert_eq!(snapshot.limit_reset(Period::FiveHour), None);
            assert_eq!(snapshot.limit_reset(Period::Weekly), None);
            assert_eq!(snapshot.limit_remaining(Period::FiveHour), Some(40.0));
        }
        data["account"]["rate_limits"][0]["secondary_limit"] = json!({"resets_at": 3000});
        let snapshot = Snapshot::new(&data);
        assert_eq!(
            snapshot.limit_reset(Period::FiveHour),
            ResetTime::from_unix(2000)
        );
        assert_eq!(
            snapshot.limit_reset(Period::Weekly),
            ResetTime::from_unix(3000)
        );
    }
}
