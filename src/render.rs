use crate::git;
use crate::snapshot::{Period, Snapshot};
use crate::speed::Rates;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
enum Field {
    Model,
    GitBranch,
    Provider,
    Reasoning,
    Tps,
    AverageTps,
    OutputTokens,
    ContextRemaining,
    FiveHourLimit,
    WeeklyLimit,
    AgentState,
    #[serde(other)]
    Unknown,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Layout {
    #[default]
    Powerline,
    Strip,
    Row,
    Column,
    Plain,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Model,
    Throughput,
    Limits,
    Agent,
}

impl Section {
    fn palette(self) -> (&'static str, &'static str, &'static str) {
        match self {
            // Backgrounds use distinct 256-color palette entries. Named
            // accents also survive on terminals that only offer 16 colors.
            Self::Model => ("#005F5F", "#D7FFFA", "cyan"),
            Self::Throughput => ("#005F00", "#E6FFE1", "green"),
            Self::Limits => ("#5F5F00", "#FFF0C3", "yellow"),
            Self::Agent => ("#5F005F", "#F2E3FF", "magenta"),
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Config {
    fields: Option<Vec<Field>>,
    colors: HashMap<Field, Option<String>>,
    use_colors: bool,
    layout: Layout,
    gap: u8,
    wrap: bool,
    show_missing: bool,
    powerline_glyphs: bool,
}

const POWERLINE_FIELDS: &[Field] = &[
    Field::Model,
    Field::GitBranch,
    Field::ContextRemaining,
    Field::Tps,
];
const DETAILED_FIELDS: &[Field] = &[
    Field::Model,
    Field::Provider,
    Field::Reasoning,
    Field::Tps,
    Field::AverageTps,
    Field::OutputTokens,
    Field::ContextRemaining,
    Field::FiveHourLimit,
    Field::WeeklyLimit,
    Field::AgentState,
];

impl Default for Config {
    fn default() -> Self {
        Self {
            fields: None,
            colors: HashMap::new(),
            use_colors: true,
            layout: Layout::default(),
            gap: 2,
            wrap: true,
            show_missing: true,
            powerline_glyphs: false,
        }
    }
}

impl Config {
    pub fn render(&self, snapshot: Snapshot<'_>, rates: Rates) -> Value {
        let powerline = matches!(self.layout, Layout::Powerline);
        let strip = matches!(self.layout, Layout::Strip);
        let defaults = if powerline {
            POWERLINE_FIELDS
        } else {
            DETAILED_FIELDS
        };
        let mut fields = Vec::new();
        for &field in self.fields.as_deref().unwrap_or(defaults) {
            if field != Field::Unknown && !fields.contains(&field) {
                fields.push(field);
            }
        }
        let rendered: Vec<_> = fields
            .into_iter()
            .filter_map(|field| {
                let value = field
                    .value(&snapshot, &rates, powerline)
                    .map(|value| display_text(&value))
                    .filter(|value| !value.is_empty())
                    .or_else(|| {
                        (self.show_missing && field != Field::GitBranch).then(|| "—".to_owned())
                    })?;
                let label = field.label(strip || powerline);
                let text = if powerline && field == Field::Tps {
                    format!("{value} tok/s")
                } else if powerline && matches!(field, Field::Model | Field::GitBranch) {
                    compact_name(value)
                } else if label.is_empty() {
                    value
                } else {
                    format!("{label} {value}")
                };
                Some((field, text))
            })
            .collect();

        if rendered.is_empty() {
            return Value::Null;
        }
        if powerline {
            return self.render_powerline(&rendered);
        }
        let gap = self.gap.min(8);
        if strip {
            return self.render_strip(&rendered, gap);
        }
        if matches!(self.layout, Layout::Plain) {
            let separator = " ".repeat(usize::from(gap.max(1)));
            let text: Vec<_> = rendered.iter().map(|(_, text)| text.as_str()).collect();
            return Value::String(text.join(&separator));
        }

        let children: Vec<_> = rendered
            .into_iter()
            .map(|(field, label)| {
                // Separate nodes preserve the authored gap even when a field has no color.
                text(&label, self.color(field, field.default_color()))
            })
            .collect();

        if matches!(self.layout, Layout::Column) {
            // Styled text with authored line breaks also works on Codex releases
            // whose UiTree predates the col element.
            let mut column = Vec::new();
            for child in children {
                if !column.is_empty() {
                    column.push(json!("\n".repeat(usize::from(gap) + 1)));
                }
                column.push(child);
            }
            return json!({"type":"text","children":column});
        }
        let wrap = if self.wrap { "wrap" } else { "nowrap" };
        json!({"type":"row","props":{"gap":gap,"wrap":wrap},"children":children})
    }

    fn color(&self, field: Field, default: &'static str) -> Option<&str> {
        if !self.use_colors {
            return None;
        }
        match self.colors.get(&field) {
            Some(None) => None,
            Some(Some(color)) if valid_color(color) => Some(color),
            _ => Some(default),
        }
    }

    fn render_powerline(&self, fields: &[(Field, String)]) -> Value {
        let separator = if self.powerline_glyphs {
            "\u{e0b0}"
        } else {
            "▶"
        };
        let mut segments = Vec::with_capacity(fields.len() * 2);
        for (index, (field, label)) in fields.iter().enumerate() {
            let (background, foreground) = field.powerline_colors();
            let padded = format!("\u{a0}{label}\u{a0}");
            let background = self.use_colors.then_some(background);
            segments.push(json!({
                "type":"row", "props":{"gap":0,"wrap":"nowrap","background":background},
                "children":[text(&padded, self.color(*field, foreground))]
            }));
            let next_background = fields
                .get(index + 1)
                .map(|(field, _)| field.powerline_colors().0);
            let next_background = next_background.filter(|_| self.use_colors);
            segments.push(json!({
                "type":"row", "props":{"gap":0,"wrap":"nowrap","background":next_background},
                "children":[text(separator, background)]
            }));
        }
        json!({"type":"row","props":{"gap":0,"wrap":"nowrap"},"children":segments})
    }

    fn render_strip(&self, fields: &[(Field, String)], gap: u8) -> Value {
        let panels: Vec<_> = fields
            .chunk_by(|a, b| a.0.section() == b.0.section())
            .map(|panel| {
                let (background, foreground, accent) = panel[0].0.section().palette();
                let accent = self.use_colors.then_some(accent);
                // Codex collapses ASCII space at text edges. A nonbreaking space
                // keeps one terminal column of padding against the panel boundary.
                let mut children = vec![text("▏", accent), json!("\u{a0}")];
                for (index, (field, label)) in panel.iter().enumerate() {
                    if index > 0 {
                        children.push(text(" · ", accent));
                    }
                    children.push(text(label, self.color(*field, foreground)));
                }
                children.push(json!("\u{a0}"));
                let background = self.use_colors.then_some(background);
                let base = self.use_colors.then_some("#F4F4F4");
                json!({
                    "type":"row", "props":{"gap":0,"wrap":"nowrap","background":background},
                    "children":[{"type":"text","props":{"color":base},"children":children}]
                })
            })
            .collect();
        let wrap = if self.wrap { "wrap" } else { "nowrap" };
        json!({"type":"row","props":{"gap":gap,"wrap":wrap},"children":panels})
    }
}

impl Field {
    fn label(self, compact: bool) -> &'static str {
        match self {
            Self::Model | Self::Unknown => "",
            Self::GitBranch if compact => "",
            Self::GitBranch => "Branch",
            Self::Provider | Self::Reasoning if compact => "",
            Self::Provider => "Provider",
            Self::Reasoning => "Reasoning",
            Self::Tps => "TPS",
            Self::AverageTps if compact => "Avg",
            Self::AverageTps => "Avg TPS",
            Self::OutputTokens => "Out",
            Self::ContextRemaining => "Ctx",
            Self::FiveHourLimit => "5h",
            Self::WeeklyLimit => "Week",
            Self::AgentState => "Agent",
        }
    }

    fn section(self) -> Section {
        match self {
            Self::Model | Self::GitBranch | Self::Provider | Self::Reasoning | Self::Unknown => {
                Section::Model
            }
            Self::Tps | Self::AverageTps | Self::OutputTokens => Section::Throughput,
            Self::ContextRemaining | Self::FiveHourLimit | Self::WeeklyLimit => Section::Limits,
            Self::AgentState => Section::Agent,
        }
    }

    fn powerline_colors(self) -> (&'static str, &'static str) {
        match self {
            Self::GitBranch => ("#444444", "#EEEEEE"),
            _ => match self.section() {
                Section::Model => ("#5F87AF", "#101820"),
                Section::Throughput => ("#D7AF5F", "#221805"),
                Section::Limits => ("#AFD787", "#1C2616"),
                Section::Agent => ("#AF87AF", "#211626"),
            },
        }
    }

    fn default_color(self) -> &'static str {
        match self {
            Self::Model => "status-model",
            Self::GitBranch => "status-branch",
            Self::Provider | Self::Reasoning | Self::Unknown => "status-metadata",
            Self::Tps | Self::AverageTps | Self::OutputTokens | Self::ContextRemaining => {
                "status-usage"
            }
            Self::FiveHourLimit | Self::WeeklyLimit => "status-limit",
            Self::AgentState => "status-state",
        }
    }

    fn value(self, snapshot: &Snapshot<'_>, rates: &Rates, powerline: bool) -> Option<String> {
        match self {
            Self::Model => Some(snapshot.model().to_owned()),
            Self::GitBranch => snapshot.cwd().and_then(git::branch),
            Self::Provider => snapshot.provider().map(str::to_owned),
            Self::Reasoning => snapshot.reasoning().map(str::to_owned),
            Self::Tps => rates.recent.map(|value| format!("{value:.1}")),
            Self::AverageTps => rates.average.map(|value| format!("{value:.1}")),
            Self::OutputTokens => snapshot.output_tokens().map(|value| value.to_string()),
            Self::ContextRemaining if powerline => snapshot.context_remaining().map(context_bar),
            Self::ContextRemaining => snapshot.context_remaining().map(percentage),
            Self::FiveHourLimit => snapshot.limit_remaining(Period::FiveHour).map(percentage),
            Self::WeeklyLimit => snapshot.limit_remaining(Period::Weekly).map(percentage),
            Self::AgentState => snapshot.agent().map(str::to_owned),
            Self::Unknown => None,
        }
    }
}

fn context_bar(remaining: f64) -> String {
    const CELLS: usize = 8;
    let filled = (remaining * CELLS as f64 / 100.0).round() as usize;
    format!(
        "{}{} {} left",
        "█".repeat(filled),
        "░".repeat(CELLS - filled),
        percentage(remaining)
    )
}

fn compact_name(value: String) -> String {
    const MAX_CHARS: usize = 20;
    match value.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value,
    }
}

fn text(value: &str, color: Option<&str>) -> Value {
    match color {
        Some(color) => json!({"type":"text","props":{"color":color},"children":[value]}),
        None => json!({"type":"text","children":[value]}),
    }
}

fn percentage(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.0}%")
    } else {
        format!("{value:.1}%")
    }
}

fn display_text(value: &str) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(96)
        .collect()
}

fn valid_color(value: &str) -> bool {
    matches!(
        value,
        "primary"
            | "surface"
            | "accent"
            | "black"
            | "red"
            | "green"
            | "yellow"
            | "blue"
            | "magenta"
            | "cyan"
            | "white"
            | "status-model"
            | "status-path"
            | "status-branch"
            | "status-state"
            | "status-usage"
            | "status-limit"
            | "status-metadata"
            | "status-mode"
            | "status-thread"
            | "status-progress"
    ) || value
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_preserves_field_order_and_can_disable_all_colors() {
        let config: Config = serde_json::from_value(json!({
            "layout": "strip", "fields": ["model", "tps", "provider"], "use_colors": false, "gap": 1
        }))
        .unwrap();
        let data = json!({"thread":{"model":{"display_name":"Example","provider":"local"}}});
        let result = config.render(Snapshot::new(&data), Rates::default());
        let panels = result["children"].as_array().unwrap();
        assert_eq!(result["props"]["gap"], 1);
        let labels: Vec<_> = panels
            .iter()
            .map(|panel| {
                assert_eq!(panel["props"]["background"], Value::Null);
                let label = &panel["children"][0]["children"][2];
                assert!(label.get("props").is_none());
                label["children"][0].as_str().unwrap()
            })
            .collect();
        assert_eq!(labels, ["Example", "TPS —", "local"]);
    }

    #[test]
    fn powerline_bridges_backgrounds_and_offers_patched_font_glyphs() {
        let config: Config = serde_json::from_value(json!({"powerline_glyphs":true})).unwrap();
        let data = json!({"thread":{"model":{"display_name":"Example"},
            "usage":{"context":{"used_percentage":75}}}});
        let tree = config.render(
            Snapshot::new(&data),
            Rates {
                recent: Some(30.0),
                average: None,
            },
        );
        let children = tree["children"].as_array().unwrap();
        assert_eq!(children.len(), 6);
        assert_eq!(children[1]["children"][0]["children"][0], "\u{e0b0}");
        assert_eq!(
            children[1]["children"][0]["props"]["color"],
            children[0]["props"]["background"]
        );
        assert_eq!(
            children[1]["props"]["background"],
            children[2]["props"]["background"]
        );
        assert_eq!(
            children[2]["children"][0]["children"][0],
            "\u{a0}Ctx ██░░░░░░ 25% left\u{a0}"
        );
        assert_eq!(
            children[4]["children"][0]["children"][0],
            "\u{a0}30.0 tok/s\u{a0}"
        );
        assert_eq!(children[5]["props"]["background"], Value::Null);
    }

    #[test]
    fn config_controls_order_layout_color_and_missing_data() {
        let config: Config = serde_json::from_value(json!({
            "fields": ["provider", "agent_state", "unknown_future_field", "model", "model"],
            "layout": "column", "gap": 1, "show_missing": false,
            "colors": {"agent_state": null, "model": "#a2B4C6"}
        }))
        .unwrap();
        let data = json!({"thread":{"model":{"display_name":"Example\n\u{1b}"},
            "agent":{"state":"waiting"}}});
        assert_eq!(
            config.render(Snapshot::new(&data), Rates::default()),
            json!({
                "type":"text", "children":[
                    {"type":"text", "children":["Agent waiting"]},
                    "\n\n",
                    {"type":"text", "props":{"color":"#a2B4C6"}, "children":["Example"]}
                ]
            })
        );
    }

    #[test]
    fn can_clear_footer_or_return_plain_text() {
        let snapshot = json!({"thread":{"model":{"provider":"openai"}}});
        for (fields, expected) in [
            (json!([]), Value::Null),
            (
                json!(["model", "provider"]),
                json!("Codex  Provider openai"),
            ),
        ] {
            let config: Config = serde_json::from_value(json!({
                "fields": fields, "layout":"plain"
            }))
            .unwrap();
            assert_eq!(
                config.render(Snapshot::new(&snapshot), Rates::default()),
                expected
            );
        }
    }
}
