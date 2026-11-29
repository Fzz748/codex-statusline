use serde_json::Value;
use std::path::Path;

pub struct Snapshot<'a> {
    thread: &'a Value,
    account: &'a Value,
}

impl<'a> Snapshot<'a> {
    pub fn new(value: &'a Value) -> Self {
        Self {
            thread: &value["thread"],
            account: &value["account"],
        }
    }

    pub fn id(&self) -> Option<&'a str> {
        self.thread["id"]
            .as_str()
            .filter(|id| !id.trim().is_empty() && id.len() <= 256)
    }

    pub fn model(&self) -> &'a str {
        nonempty(&self.thread["model"]["display_name"])
            .or_else(|| nonempty(&self.thread["model"]["id"]))
            .unwrap_or("Codex")
    }

    pub fn cwd(&self) -> Option<&'a Path> {
        self.thread["workspace"]["cwd"]
            .as_str()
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

    pub fn output_tokens(&self) -> Option<u64> {
        self.thread["usage"]["total"]["output_tokens"].as_u64()
    }

    pub fn context_remaining(&self) -> Option<f64> {
        let context = &self.thread["usage"]["context"];
        let used = context["used_percentage"].as_f64().or_else(|| {
            let window = context["context_window_size"].as_u64()?;
            let tokens = context["used_tokens"].as_u64()?;
            (window > 0).then(|| 100.0 * tokens as f64 / window as f64)
        })?;
        Some(remaining(used))
    }

    pub fn limit_remaining(&self, period: Period) -> Option<f64> {
        let limits = self.account["rate_limits"].as_array()?;
        let official = limits.iter().find(|limit| limit["limit_id"] == "codex");
        // Older or partial snapshots may omit the ID for a single account bucket.
        let limits = official.or_else(|| {
            (limits.len() == 1 && limits[0]["limit_id"].is_null()).then(|| &limits[0])
        })?;
        let primary = &limits["primary_limit"];
        let secondary = &limits["secondary_limit"];
        let (minutes, conventional) = match period {
            Period::FiveHour => (300, primary),
            Period::Weekly => (10080, secondary),
        };
        [primary, secondary]
            .into_iter()
            .filter(|window| window["window_minutes"].as_u64() == Some(minutes))
            .find_map(|window| window["used_percent"].as_f64())
            .or_else(|| {
                conventional["window_minutes"]
                    .is_null()
                    .then(|| conventional["used_percent"].as_f64())
                    .flatten()
            })
            .map(remaining)
    }
}

pub enum Period {
    FiveHour,
    Weekly,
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
}
