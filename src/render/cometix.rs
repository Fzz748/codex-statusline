//! Two-line Codex footer with usage and time bars inspired by CCometixLine.
use super::{
    Config, Field, TerminalColors, display_text, format_decimal, format_tokens, inline_text,
    segment_row, text, truncate,
};
use crate::snapshot::{Period, Snapshot};
use crate::speed::Rates;
use serde_json::{Value, json};

const PRESET: &[Field] = &[
    Field::ModelWithReasoning,
    Field::ProjectName,
    Field::GitBranch,
    Field::ContextUsed,
    Field::CacheHitRate,
    Field::Tps,
    Field::FiveHourLimit,
    Field::WeeklyLimit,
];

type Color = (&'static str, &'static str);
const BLUE: Color = ("#89BFDD", "cyan");
const GREEN: Color = ("#A4C770", "green");
const GOLD: Color = ("#EACA89", "yellow");
const PURPLE: Color = ("#A790CE", "magenta");
const TEAL: Color = ("#88B2C6", "cyan");
const CREAM: Color = ("#DCD8BD", "white");
const RED: Color = ("#D7737A", "red");
const DIVIDER: Color = ("#828396", "white");
const TRACK: Color = ("#49495C", "black");

impl Config {
    fn shade(&self, (rgb, basic): Color) -> Option<&'static str> {
        if !self.colors_enabled() {
            None
        } else if self.terminal_colors == TerminalColors::Basic {
            Some(basic)
        } else {
            Some(rgb)
        }
    }

    fn cometix_color(&self, field: Field, shade: Color) -> Option<&str> {
        self.color(field, self.shade(shade)?)
    }

    pub(super) fn render_cometix(&self, snapshot: &Snapshot<'_>, rates: &Rates, now: u64) -> Value {
        let fields = self.fields.as_deref().unwrap_or(PRESET);
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        for &field in fields {
            let row = match field {
                Field::Tps
                | Field::AverageTps
                | Field::FiveHourLimit
                | Field::FiveHourLimitResetAt
                | Field::FiveHourLimitResetIn
                | Field::WeeklyLimit
                | Field::WeeklyLimitResetAt
                | Field::WeeklyLimitResetIn => &mut bottom,
                _ => &mut top,
            };
            let item = match field {
                Field::FiveHourLimit => self.quota_item(field, Period::FiveHour, snapshot, now),
                Field::WeeklyLimit => self.quota_item(field, Period::Weekly, snapshot, now),
                _ => self.cometix_item(field, snapshot, rates, now),
            };
            if let Some(item) = item {
                if !row.is_empty() {
                    row.push(text("\u{a0}|\u{a0}", self.shade(DIVIDER), None));
                }
                row.push(item);
            }
        }
        let mut rows: Vec<_> = [top, bottom]
            .into_iter()
            .filter(|row| !row.is_empty())
            .map(|row| json!({"type":"row","props":{"gap":0,"wrap":"wrap"},"children":row}))
            .collect();
        match rows.len() {
            0 => Value::Null,
            1 => rows.pop().unwrap(),
            _ if snapshot.supports_columns() => {
                json!({"type":"col","props":{"gap":0},"children":rows})
            }
            // Codex 0.171–0.173 has horizontal gaps only. A viewport-wide gap
            // forces a break between the two rows even on wide terminals.
            _ => json!({"type":"row","props":{"gap":u16::MAX,"wrap":"wrap"},"children":rows}),
        }
    }

    fn cometix_item(
        &self,
        field: Field,
        snapshot: &Snapshot<'_>,
        rates: &Rates,
        now: u64,
    ) -> Option<Value> {
        let preset = self.fields.is_none();
        let value = match field {
            Field::ModelWithReasoning if preset => {
                let mut label = truncate(display_text(snapshot.model()), 22);
                if !self.cometix_compact
                    && let Some(size) = snapshot.context_window_size().filter(|size| *size > 0)
                {
                    label.push_str(&format!(" {}", format_tokens(size)));
                }
                let details = display_text(&snapshot.model_details().collect::<Vec<_>>().join(" "));
                if !details.is_empty() {
                    label.push_str(&format!(" · {}", truncate(details, 16)));
                }
                Some(label)
            }
            Field::ProjectName if preset => field.value(self, snapshot, rates, now).or_else(|| {
                let name = snapshot
                    .current_dir()?
                    .trim_end_matches(['/', '\\'])
                    .rsplit(['/', '\\'])
                    .next()?;
                let name = display_text(name);
                (!name.is_empty()).then_some(name)
            }),
            Field::Tps => rates
                .recent
                .or(rates.last)
                .map(|v| format_decimal(v, 1, "")),
            Field::AverageTps => rates.average.map(|v| format_decimal(v, 1, "")),
            _ => field.value(self, snapshot, rates, now),
        };
        let mut value = value.or_else(|| {
            (self.show_missing && field.show_placeholder(snapshot)).then(|| "—".into())
        })?;
        let (icon, shade) = match field {
            Field::Model | Field::ModelWithReasoning => ("\u{ec81}", BLUE),
            Field::ProjectName | Field::CurrentDir => ("\u{f024b}", GREEN),
            Field::GitBranch => ("\u{f062c}", BLUE),
            Field::ContextUsed => {
                if !self.cometix_compact
                    && let Some(tokens) = snapshot.context_tokens()
                {
                    value.push_str(&format!(
                        " · {} tokens",
                        format_tokens(tokens).replace('K', "k")
                    ));
                }
                ("\u{f0328}", PURPLE)
            }
            Field::ContextRemaining => {
                value.push_str(" left");
                ("\u{f0328}", PURPLE)
            }
            Field::CacheHitRate => {
                value.push_str(" hit");
                ("\u{f1c0}", TEAL)
            }
            Field::Tps | Field::AverageTps => {
                value.push_str(" tok/s");
                if field == Field::AverageTps {
                    value.push_str(" avg");
                } else if rates.recent.is_none() && rates.last.is_some() {
                    value.push_str(" last");
                }
                ("\u{f04c5}", ("#9380B5", "magenta"))
            }
            _ => {
                let label = field.label(true);
                if !label.is_empty() {
                    value = format!("{label} {value}");
                }
                ("", CREAM)
            }
        };
        let fg = self.cometix_color(field, shade);
        let value = if preset && field == Field::ModelWithReasoning {
            value
        } else {
            truncate(value, if self.cometix_compact { 16 } else { 28 })
        };
        if icon.is_empty() {
            return Some(text(&value, fg, None));
        }
        let icon_fg = if matches!(field, Field::ProjectName | Field::CurrentDir) {
            self.cometix_color(field, GOLD)
        } else {
            fg
        };
        Some(inline_text(vec![
            text(&format!("{icon} "), icon_fg, None),
            text(&value, fg, None),
        ]))
    }

    fn quota_item(
        &self,
        field: Field,
        period: Period,
        snapshot: &Snapshot<'_>,
        now: u64,
    ) -> Option<Value> {
        let (label, reset_at, reset_in) = match period {
            Period::FiveHour => (
                "\u{f0150} 5h",
                Field::FiveHourLimitResetAt,
                Field::FiveHourLimitResetIn,
            ),
            Period::Weekly => (
                "\u{f0a33} 7d",
                Field::WeeklyLimitResetAt,
                Field::WeeklyLimitResetIn,
            ),
        };
        let Some(used) = snapshot.limit_used(period) else {
            return self
                .show_missing
                .then(|| text(&format!("{label} —"), self.cometix_color(field, TEAL), None));
        };
        let reset = snapshot.limit_reset(period);
        let elapsed = reset.and_then(|r| r.elapsed_percent(now, period.minutes()));
        let shade = if used >= 90.0 {
            RED
        } else if used >= 50.0 {
            ("#DFC389", "yellow")
        } else {
            TEAL
        };
        let fg = self.cometix_color(field, shade);
        let mut parts = vec![text(
            &format!("{label}\u{a0}"),
            self.cometix_color(field, TEAL),
            None,
        )];
        parts.extend(self.pace_bar(used, elapsed, fg));
        let mut tail = vec![text(&format!("\u{a0}{used:.0}%"), fg, None)];
        if !self.cometix_compact
            && let Some(reset) = reset
            && !self
                .fields
                .as_ref()
                .is_some_and(|fields| fields.contains(&reset_at) || fields.contains(&reset_in))
        {
            tail.push(text(" · ", self.shade(CREAM), None));
            tail.push(text(
                &reset.short_utc(now, matches!(period, Period::Weekly)),
                fg,
                None,
            ));
        }
        if let Some(elapsed) = elapsed {
            let delta = (used - elapsed).round() as i32;
            let (arrow, color) = match delta.cmp(&0) {
                std::cmp::Ordering::Less => ("⇣", ("#9DBB74", "green")),
                std::cmp::Ordering::Greater => ("⇡", RED),
                std::cmp::Ordering::Equal => ("±", CREAM),
            };
            tail.push(text(
                &format!(" {arrow}{}%", delta.abs()),
                self.shade(color),
                None,
            ));
        }
        parts.push(inline_text(tail));
        Some(segment_row(None, parts))
    }

    fn pace_bar(&self, used: f64, elapsed: Option<f64>, fg: Option<&str>) -> Vec<Value> {
        const CELLS: usize = 10;
        let filled = |percent: f64| (percent * CELLS as f64 / 100.0).round() as usize;
        let upper = filled(used);
        let lower = filled(elapsed.unwrap_or_default());
        // Each half-block has an independent foreground (usage) and background
        // (elapsed time). Group adjacent equal cells to keep UiTree small.
        let mut runs = Vec::new();
        let mut start = 0;
        for end in [upper.min(lower), upper.max(lower), CELLS] {
            if start == end {
                continue;
            }
            let (top, bottom) = (start < upper, start < lower);
            let n = end - start;
            if fg.is_some() {
                let front = if top { fg } else { self.shade(TRACK) };
                let back = self.shade(if bottom { CREAM } else { TRACK });
                runs.push(segment_row(back, vec![text(&"▀".repeat(n), front, None)]));
            } else {
                let cell = match (top, bottom) {
                    (true, true) => "█",
                    (true, false) => "▀",
                    (false, true) => "▄",
                    (false, false) => "░",
                };
                runs.push(json!(cell.repeat(n)));
            }
            start = end;
        }
        runs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::ui_size;

    const NOW: u64 = 1_709_220_600; // Thu Feb 29, 2024 15:30 UTC.

    fn data() -> Value {
        json!({
            "app":{"cli_version":"0.180.0"},
            "thread":{
                "model":{"display_name":"GPT","reasoning_level":"xhigh"},
                "workspace":{"cwd":"demo/project"},
                "usage":{
                    "context":{"context_window_size":1000000,"used_tokens":22700,"used_percentage":2},
                    "total":{"total_input_tokens":100,"cache_read_input_tokens":66,"output_tokens":5}
                }
            },
            "account":{"rate_limits":[{"limit_id":"codex",
                "secondary_limit":{"window_minutes":300,"used_percent":13,"resets_at":NOW + 39*60},
                "primary_limit":{"window_minutes":10080,"used_percent":55,"resets_at":NOW + 6048*60}
            }]}
        })
    }

    fn render(options: Value, data: &Value) -> Value {
        let config: Config = serde_json::from_value(options).unwrap();
        config.render_at(
            Snapshot::new(data),
            Rates {
                recent: Some(43.0),
                ..Rates::default()
            },
            NOW,
        )
    }

    fn content(tree: &Value) -> String {
        if let Some(s) = tree.as_str() {
            return s.replace('\u{a0}', " ");
        }
        tree["children"]
            .as_array()
            .unwrap()
            .iter()
            .map(content)
            .collect()
    }

    #[test]
    fn preset_uses_context_occupancy_and_compares_each_window_to_its_own_clock() {
        let tree = render(json!({"layout":"cometix"}), &data());
        assert_eq!(tree["type"], "col");
        assert_eq!(tree["props"]["gap"], 0);
        assert_eq!(tree["children"].as_array().unwrap().len(), 2);
        assert_eq!(
            content(&tree["children"][0]),
            "\u{ec81} GPT 1M · xhigh | \u{f024b} project | \u{f0328} 2% · 22.7k tokens | \u{f1c0} 66% hit"
        );
        assert_eq!(
            tree["children"][0]["children"][1]["props"]["color"],
            "#828396"
        );
        let bottom = &tree["children"][1];
        assert_eq!(
            content(bottom),
            "\u{f04c5} 43 tok/s | \u{f0150} 5h ▀▀▀▀▀▀▀▀▀▀ 13% · 16:09Z ⇣74% | \u{f0a33} 7d ▀▀▀▀▀▀▀▀▀▀ 55% · Mon 20:18Z ⇡15%"
        );
        let first = &bottom["children"][2]["children"];
        for (i, count, fg, bg) in [
            (1, 1, TEAL.0, CREAM.0),
            (2, 8, TRACK.0, CREAM.0),
            (3, 1, TRACK.0, TRACK.0),
        ] {
            assert_eq!(content(&first[i]), "▀".repeat(count));
            assert_eq!(first[i]["props"]["background"], bg);
            assert_eq!(first[i]["children"][0]["props"]["color"], fg);
        }
    }

    #[test]
    fn compact_monochrome_uses_real_half_blocks_and_preserves_both_windows() {
        let tree = render(
            json!({"layout":"cometix","use_colors":false,"cometix_compact":true}),
            &data(),
        );
        assert!(!tree.to_string().contains("\"color\""));
        assert_eq!(
            content(&tree["children"][0]),
            "\u{ec81} GPT · xhigh | \u{f024b} project | \u{f0328} 2% | \u{f1c0} 66% hit"
        );
        assert_eq!(
            content(&tree["children"][1]),
            "\u{f04c5} 43 tok/s | \u{f0150} 5h █▄▄▄▄▄▄▄▄░ 13% ⇣74% | \u{f0a33} 7d ████▀▀░░░░ 55% ⇡15%"
        );
    }

    #[test]
    fn missing_quota_windows_keep_their_clock_and_calendar_icons() {
        let tree = render(
            json!({"layout":"cometix","fields":["five_hour_limit","weekly_limit"]}),
            &Value::Null,
        );
        assert_eq!(content(&tree), "\u{f0150} 5h — | \u{f0a33} 7d —");
    }

    #[test]
    fn invalid_deadlines_hide_pace_and_never_invent_elapsed_time() {
        for reset in [Value::Null, json!(NOW), json!(NOW - 1), json!(NOW + 18001)] {
            let mut input = data();
            input["account"]["rate_limits"][0]["secondary_limit"]["resets_at"] = reset;
            let tree = render(
                json!({"layout":"cometix","fields":["five_hour_limit"],"use_colors":false}),
                &input,
            );
            let text = content(&tree);
            assert!(text.contains("5h ▀░░░░░░░░░ 13%"));
            assert!(!text.contains(['⇡', '⇣', '±']));
        }
    }

    #[test]
    fn explicit_selection_controls_order_resets_colors_and_empty_rows() {
        let tree = render(
            json!({"layout":"cometix","fields":["five_hour_limit","five_hour_limit_reset_in","weekly_limit","model","reasoning"],"colors":{"model":"red","five_hour_limit":"#987654"}}),
            &data(),
        );
        assert_eq!(content(&tree["children"][0]), "\u{ec81} GPT | xhigh");
        assert!(tree.to_string().contains("\"red\""));
        assert!(tree.to_string().contains("#987654"));
        let bottom = content(&tree["children"][1]);
        assert!(bottom.contains("13% ⇣74% | 5h Reset 39m 0s |"));
        assert!(!bottom.contains("16:09Z"));
        assert!(bottom.contains("Mon 20:18Z"));
        for fields in [json!([]), json!(["five_hour_limit", "cache_hit_rate"])] {
            assert_eq!(
                render(
                    json!({"layout":"cometix","fields":fields,"show_missing":false}),
                    &Value::Null
                ),
                Value::Null
            );
        }
    }

    #[test]
    fn window_edges_clamp_usage_and_preserve_legibility_on_basic_terminals() {
        let mut data = data();
        let limits = &mut data["account"]["rate_limits"][0];
        limits["secondary_limit"] =
            json!({"window_minutes":300,"used_percent":0,"resets_at":NOW+18000});
        limits["primary_limit"] =
            json!({"window_minutes":10080,"used_percent":101,"resets_at":NOW+1});
        let mut config: Config =
            serde_json::from_str(include_str!("../../config.cometix.example.json")).unwrap();
        config.terminal_colors = TerminalColors::Basic;
        let rates = Rates {
            last: Some(3.5),
            ..Rates::default()
        };
        let tree = config.render_at(Snapshot::new(&data), rates, NOW);
        assert!(!tree.to_string().contains('#'));
        let bottom = content(&tree["children"][1]);
        assert!(bottom.contains("3.5 tok/s last"));
        assert!(bottom.contains("0% · 20:30Z ±0%"));
        assert!(bottom.contains("100% · Thu 15:30Z ±0%"));

        config.terminal_colors = TerminalColors::Off;
        let tree = config.render_at(Snapshot::new(&data), Rates::default(), NOW);
        let bottom = content(&tree["children"][1]);
        assert!(bottom.contains("░░░░░░░░░░ 0%"));
        assert!(bottom.contains("██████████ 100%"));
        assert!(!tree.to_string().contains("\"color\""));
    }

    #[test]
    fn full_field_selection_fits_the_ui_budget() {
        let mut options: Value =
            serde_json::from_str(include_str!("../../config.full.example.json")).unwrap();
        options["layout"] = json!("cometix");
        options["show_missing"] = json!(true);
        let tree = render(options, &data());
        let (nodes, bytes) = ui_size(&tree);
        assert!(nodes <= 256 && bytes <= 16 * 1024 && tree.to_string().len() <= 64 * 1024);
    }
}
