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

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Theme {
    #[default]
    Twilight,
    Classic,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PowerlineStyle {
    #[default]
    Slant,
    Rounded,
    Angled,
    Flat,
}

impl PowerlineStyle {
    fn glyphs(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
            Self::Rounded => (Some("\u{e0b6}"), Some("\u{e0b4}")),
            Self::Angled => (None, Some("\u{e0b0}")),
            Self::Slant => (Some("\u{e0ba}"), Some("\u{e0bc}")),
            Self::Flat => (None, None),
        }
    }
}

const TWILIGHT_STOPS: [[u32; 3]; 4] = [
    [0x4E3357, 0xF8E6FF, 0xD8B4E2],
    [0x633855, 0xFFE4EF, 0xF0ABCB],
    [0x754251, 0xFFECE4, 0xF7B9A8],
    [0x80514C, 0xFFF3E0, 0xFCD2A9],
];

struct PowerlinePalette {
    background: String,
    foreground: String,
    muted: String,
}

impl Theme {
    fn palette(self, field: Field, index: usize, count: usize) -> PowerlinePalette {
        let [background, foreground, muted] = match self {
            Self::Twilight => twilight_colors(index, count),
            Self::Classic => field.classic_colors().map(str::to_owned),
        };
        PowerlinePalette {
            background,
            foreground,
            muted,
        }
    }
}

fn twilight_colors(index: usize, count: usize) -> [String; 3] {
    let position = index as f64 * 3.0 / count.saturating_sub(1).max(1) as f64;
    let start = (position as usize).min(TWILIGHT_STOPS.len() - 2);
    let fraction = position - start as f64;
    std::array::from_fn(|i| {
        let from = TWILIGHT_STOPS[start][i];
        let to = TWILIGHT_STOPS[start + 1][i];
        let channel = |shift: u32| {
            let start = ((from >> shift) & 0xff) as f64;
            let end = ((to >> shift) & 0xff) as f64;
            (start + (end - start) * fraction).round() as u8
        };
        format!("#{:02X}{:02X}{:02X}", channel(16), channel(8), channel(0))
    })
}

enum PowerlineValue {
    Text(String),
    Context(f64),
    Tps(f64),
    Missing,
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
    theme: Theme,
    powerline_style: PowerlineStyle,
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
            theme: Theme::default(),
            powerline_style: PowerlineStyle::default(),
            powerline_glyphs: true,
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
        if powerline {
            return self.render_powerline(fields, &snapshot, &rates);
        }
        let rendered: Vec<_> = fields
            .into_iter()
            .filter_map(|field| {
                let value = field.value(&snapshot, &rates).or_else(|| {
                    (self.show_missing && field != Field::GitBranch).then(|| "—".to_owned())
                })?;
                let label = field.label(strip);
                let text = if label.is_empty() {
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
                text(&label, self.color(field, field.default_color()), None)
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

    fn color<'a>(&'a self, field: Field, default: &'a str) -> Option<&'a str> {
        if !self.use_colors {
            return None;
        }
        match self.colors.get(&field) {
            Some(None) => None,
            Some(Some(color)) if valid_color(color) => Some(color),
            _ => Some(default),
        }
    }

    fn render_powerline(
        &self,
        fields: Vec<Field>,
        snapshot: &Snapshot<'_>,
        rates: &Rates,
    ) -> Value {
        let visible: Vec<_> = fields
            .into_iter()
            .filter_map(|field| {
                let value = match field {
                    Field::ContextRemaining => {
                        snapshot.context_remaining().map(PowerlineValue::Context)
                    }
                    Field::Tps => rates.recent.map(PowerlineValue::Tps),
                    _ => field.value(snapshot, rates).map(PowerlineValue::Text),
                };
                let value = value.or_else(|| {
                    (self.show_missing && field != Field::GitBranch)
                        .then_some(PowerlineValue::Missing)
                })?;
                Some((field, value))
            })
            .collect();
        if visible.is_empty() {
            return Value::Null;
        }

        let palettes: Vec<_> = visible
            .iter()
            .enumerate()
            .map(|(index, (field, _))| self.theme.palette(*field, index, visible.len()))
            .collect();
        let (left_glyph, right_glyph) = if self.use_colors && self.powerline_glyphs {
            self.powerline_style.glyphs()
        } else {
            (None, None)
        };
        let mut segments = Vec::new();
        if let Some(glyph) = left_glyph {
            segments.push(segment_row(
                None,
                vec![text(glyph, Some(&palettes[0].background), None)],
            ));
        }
        for (index, ((field, value), palette)) in visible.into_iter().zip(&palettes).enumerate() {
            let content = self.powerline_content(field, value, palette);
            if self.use_colors {
                // Rounded and slant caps already fill one column at each end.
                let mut children = Vec::with_capacity(3);
                if index > 0 || left_glyph.is_none() {
                    children.push(json!("\u{a0}"));
                }
                children.push(inline_text(content));
                if left_glyph.is_none() {
                    children.push(json!("\u{a0}"));
                }
                segments.push(segment_row(Some(&palette.background), children));
                if let Some(glyph) = right_glyph {
                    let next_background = palettes
                        .get(index + 1)
                        .map(|palette| palette.background.as_str());
                    segments.push(segment_row(
                        next_background,
                        vec![text(glyph, Some(&palette.background), None)],
                    ));
                }
            } else {
                // Assemble a single text run so Codex preserves the spaces at each dot.
                if index > 0 {
                    segments.push(json!(" · "));
                }
                segments.extend(content);
            }
        }
        if !self.use_colors {
            segments = vec![inline_text(segments)];
        }
        json!({"type":"row","props":{"gap":0,"wrap":"nowrap"},"children":segments})
    }

    fn powerline_content(
        &self,
        field: Field,
        value: PowerlineValue,
        palette: &PowerlinePalette,
    ) -> Vec<Value> {
        const BOLD: Option<&str> = Some("bold");
        let muted = self.use_colors.then_some(palette.muted.as_str());
        let foreground = self.color(field, &palette.foreground);
        match value {
            PowerlineValue::Context(remaining) => {
                let color = self.color(field, context_color(remaining));
                let empty_color = self.use_colors.then_some("#9B6A75");
                let filled = (remaining * 5.0 / 100.0).round() as usize;
                let mut bar = Vec::new();
                if filled > 0 {
                    bar.push(text(&"━".repeat(filled), color, None));
                }
                if filled < 5 {
                    bar.push(text(&"─".repeat(5 - filled), empty_color, None));
                }
                bar.push(json!(" "));
                bar.push(text(&percentage(remaining), color, BOLD));
                bar
            }
            PowerlineValue::Tps(value) if value > 0.0 => vec![
                text(&format!("{value:.1}"), foreground, BOLD),
                text("\u{a0}tok/s", muted, None),
            ],
            PowerlineValue::Tps(value) => {
                vec![text(&format!("{value:.1}\u{a0}tok/s"), muted, None)]
            }
            PowerlineValue::Missing if field == Field::ContextRemaining => {
                vec![text("ctx —", muted, None)]
            }
            PowerlineValue::Missing if field == Field::Tps => {
                vec![text("—\u{a0}tok/s", muted, None)]
            }
            PowerlineValue::Text(value) if matches!(field, Field::Model | Field::GitBranch) => {
                let (prefix, weight) = match field {
                    Field::Model => ("✦ ", BOLD),
                    _ if self.powerline_glyphs => ("\u{e0a0} ", None),
                    _ => ("⎇ ", None),
                };
                vec![
                    text(prefix, muted, None),
                    text(&compact_name(value), foreground, weight),
                ]
            }
            PowerlineValue::Text(_) | PowerlineValue::Missing => {
                let (value, weight) = match value {
                    PowerlineValue::Text(value) => (value, field.is_numeric().then_some("bold")),
                    _ => ("—".to_owned(), None),
                };
                let mut children = Vec::new();
                let label = field.label(true);
                if !label.is_empty() {
                    children.push(text(&format!("{label} "), muted, None));
                }
                children.push(text(&value, foreground, weight));
                children
            }
        }
    }

    fn render_strip(&self, fields: &[(Field, String)], gap: u8) -> Value {
        let panels: Vec<_> = fields
            .chunk_by(|a, b| a.0.section() == b.0.section())
            .map(|panel| {
                let (background, foreground, accent) = panel[0].0.section().palette();
                let accent = self.use_colors.then_some(accent);
                // Codex collapses ASCII space at text edges. A nonbreaking space
                // keeps one terminal column of padding against the panel boundary.
                let mut children = vec![text("▏", accent, None), json!("\u{a0}")];
                for (index, (field, label)) in panel.iter().enumerate() {
                    if index > 0 {
                        children.push(text(" · ", accent, None));
                    }
                    children.push(text(label, self.color(*field, foreground), None));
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

    fn classic_colors(self) -> [&'static str; 3] {
        match self {
            Self::GitBranch => ["#444444", "#EEEEEE", "#BBBBBB"],
            _ => match self.section() {
                Section::Model => ["#5F87AF", "#101820", "#23384A"],
                Section::Throughput => ["#D7AF5F", "#221805", "#594310"],
                Section::Limits => ["#AFD787", "#1C2616", "#324021"],
                Section::Agent => ["#AF87AF", "#211626", "#462D4A"],
            },
        }
    }

    fn is_numeric(self) -> bool {
        matches!(
            self,
            Self::AverageTps | Self::OutputTokens | Self::FiveHourLimit | Self::WeeklyLimit
        )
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

    fn value(self, snapshot: &Snapshot<'_>, rates: &Rates) -> Option<String> {
        let value = match self {
            Self::Model => Some(snapshot.model().to_owned()),
            Self::GitBranch => snapshot.cwd().and_then(git::branch),
            Self::Provider => snapshot.provider().map(str::to_owned),
            Self::Reasoning => snapshot.reasoning().map(str::to_owned),
            Self::Tps => rates.recent.map(|value| format!("{value:.1}")),
            Self::AverageTps => rates.average.map(|value| format!("{value:.1}")),
            Self::OutputTokens => snapshot.output_tokens().map(|value| value.to_string()),
            Self::ContextRemaining => snapshot.context_remaining().map(percentage),
            Self::FiveHourLimit => snapshot.limit_remaining(Period::FiveHour).map(percentage),
            Self::WeeklyLimit => snapshot.limit_remaining(Period::Weekly).map(percentage),
            Self::AgentState => snapshot.agent().map(str::to_owned),
            Self::Unknown => None,
        }?;
        let value = display_text(&value);
        (!value.is_empty()).then_some(value)
    }
}

fn context_color(remaining: f64) -> &'static str {
    if remaining > 35.0 {
        "#A6E3A1"
    } else if remaining > 15.0 {
        "#F9E2AF"
    } else {
        "#F38BA8"
    }
}

fn compact_name(value: String) -> String {
    const MAX_CHARS: usize = 20;
    match value.char_indices().nth(MAX_CHARS) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value,
    }
}

fn text(value: &str, color: Option<&str>, weight: Option<&str>) -> Value {
    let mut props = serde_json::Map::new();
    if let Some(color) = color {
        props.insert("color".to_owned(), json!(color));
    }
    if let Some(weight) = weight {
        props.insert("weight".to_owned(), json!(weight));
    }
    if props.is_empty() {
        json!({"type":"text","children":[value]})
    } else {
        json!({"type":"text","props":props,"children":[value]})
    }
}

fn segment_row(background: Option<&str>, children: Vec<Value>) -> Value {
    json!({"type":"row","props":{"gap":0,"wrap":"nowrap","background":background},"children":children})
}

fn inline_text(children: Vec<Value>) -> Value {
    json!({"type":"text","children":children})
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
    fn capped_powerline_bridges_visible_segments_with_tight_padding() {
        let data = json!({"thread":{"model":{"display_name":"Example"},
            "usage":{"context":{"used_percentage":75}}}});
        for (settings, left, right) in [
            (json!({}), "\u{e0ba}", "\u{e0bc}"),
            (json!({"powerline_style":"rounded"}), "\u{e0b6}", "\u{e0b4}"),
        ] {
            let config: Config = serde_json::from_value(settings).unwrap();
            let tree = config.render(
                Snapshot::new(&data),
                Rates {
                    recent: Some(30.0),
                    average: None,
                },
            );
            let children = tree["children"].as_array().unwrap();
            assert_eq!(children.len(), 7);
            assert_eq!(
                children[0],
                segment_row(None, vec![text(left, Some("#4E3357"), None)])
            );
            for (index, segment) in children.iter().enumerate().skip(1).step_by(2) {
                let body = segment["children"].as_array().unwrap();
                if index == 1 {
                    assert_eq!(body.len(), 1);
                } else {
                    assert_eq!(body.len(), 2);
                    assert_eq!(body[0], "\u{a0}");
                }
                assert_eq!(body.last().unwrap()["type"], "text");
                let bridge = &children[index + 1];
                assert_eq!(bridge["children"][0]["children"][0], right);
                assert_eq!(
                    bridge["children"][0]["props"]["color"],
                    segment["props"]["background"]
                );
                let next = children.get(index + 2).unwrap_or(&Value::Null);
                assert_eq!(bridge["props"]["background"], next["props"]["background"]);
            }
            assert_eq!(
                children[1]["children"][0]["children"],
                json!([
                    text("✦ ", Some("#D8B4E2"), None),
                    text("Example", Some("#F8E6FF"), Some("bold"))
                ])
            );
            assert_eq!(
                children[5]["children"][1]["children"],
                json!([
                    text("30.0", Some("#FFF3E0"), Some("bold")),
                    text("\u{a0}tok/s", Some("#FCD2A9"), None)
                ])
            );
        }
    }

    #[test]
    fn branch_icon_follows_the_powerline_glyph_setting() {
        let palette = Theme::Twilight.palette(Field::GitBranch, 0, 1);
        for (powerline_glyphs, icon) in [(true, "\u{e0a0} "), (false, "⎇ ")] {
            let config = Config {
                powerline_glyphs,
                ..Config::default()
            };
            assert_eq!(
                config.powerline_content(
                    Field::GitBranch,
                    PowerlineValue::Text("main".into()),
                    &palette
                ),
                [
                    text(icon, Some("#D8B4E2"), None),
                    text("main", Some("#F8E6FF"), None)
                ]
            );
        }
    }

    #[test]
    fn twilight_interpolates_each_srgb_channel_by_visible_segment_count() {
        let anchor_colors = [
            ["#4E3357", "#F8E6FF", "#D8B4E2"],
            ["#633855", "#FFE4EF", "#F0ABCB"],
            ["#754251", "#FFECE4", "#F7B9A8"],
            ["#80514C", "#FFF3E0", "#FCD2A9"],
        ];
        assert_eq!(twilight_colors(0, 1), anchor_colors[0]);
        for (index, colors) in anchor_colors.into_iter().enumerate() {
            assert_eq!(twilight_colors(index, 4), colors);
        }
        assert_eq!(twilight_colors(1, 3), ["#6C3D53", "#FFE8EA", "#F4B2BA"]);
        for count in 2..=11 {
            assert_eq!(twilight_colors(0, count), anchor_colors[0]);
            assert_eq!(twilight_colors(count - 1, count), anchor_colors[3]);
            for index in 1..count {
                assert_ne!(
                    twilight_colors(index - 1, count)[0],
                    twilight_colors(index, count)[0]
                );
            }
        }
    }

    #[test]
    fn context_bar_tracks_thresholds_and_honors_a_color_override() {
        for (remaining, active_color, filled) in [
            (100, "#A6E3A1", 5),
            (36, "#A6E3A1", 2),
            (35, "#F9E2AF", 2),
            (16, "#F9E2AF", 1),
            (15, "#F38BA8", 1),
            (0, "#F38BA8", 0),
        ] {
            let config: Config =
                serde_json::from_value(json!({"fields":["context_remaining"]})).unwrap();
            let data = json!({"thread":{"usage":{"context":{"used_percentage":100-remaining}}}});
            let tree = config.render(Snapshot::new(&data), Rates::default());
            let mut expected = Vec::new();
            if filled > 0 {
                expected.push(text(&"━".repeat(filled), Some(active_color), None));
            }
            if filled < 5 {
                expected.push(text(&"─".repeat(5 - filled), Some("#9B6A75"), None));
            }
            expected.push(json!(" "));
            expected.push(text(
                &format!("{remaining}%"),
                Some(active_color),
                Some("bold"),
            ));
            assert_eq!(
                tree["children"][1]["children"][0]["children"],
                json!(expected)
            );
        }
        let config: Config = serde_json::from_value(json!({
            "fields":["context_remaining"], "colors":{"context_remaining":"#ABCDEF"}
        }))
        .unwrap();
        let data = json!({"thread":{"usage":{"context":{"used_percentage":60}}}});
        let tree = config.render(Snapshot::new(&data), Rates::default());
        let children = &tree["children"][1]["children"][0]["children"];
        assert_eq!(children[0], text("━━", Some("#ABCDEF"), None));
        assert_eq!(children[1], text("───", Some("#9B6A75"), None));
        assert_eq!(children[3], text("40%", Some("#ABCDEF"), Some("bold")));
    }

    #[test]
    fn powerline_without_glyphs_and_flat_style_join_plain_color_segments() {
        for settings in [
            json!({"powerline_glyphs":false}),
            json!({"powerline_style":"flat"}),
        ] {
            let config: Config = serde_json::from_value(settings).unwrap();
            let tree = config.render(Snapshot::new(&Value::Null), Rates::default());
            assert_eq!(tree["props"], json!({"gap":0,"wrap":"nowrap"}));
            let segments = tree["children"].as_array().unwrap();
            assert_eq!(segments.len(), 3);
            assert_eq!(segments[0]["props"]["background"], "#4E3357");
            assert_eq!(segments[1]["props"]["background"], "#6C3D53");
            assert_eq!(segments[2]["props"]["background"], "#80514C");
            for segment in segments {
                let children = segment["children"].as_array().unwrap();
                assert_eq!(children.len(), 3);
                assert_eq!(children[0], "\u{a0}");
                assert_eq!(children[2], "\u{a0}");
            }
        }
    }

    #[test]
    fn colorless_powerline_uses_spaced_dots_and_has_no_color_or_powerline_glyphs() {
        let config: Config = serde_json::from_value(json!({
            "use_colors":false, "colors":{"model":"red","context_remaining":"green"}
        }))
        .unwrap();
        let tree = config.render(Snapshot::new(&Value::Null), Rates::default());
        assert_eq!(
            tree["children"],
            json!([inline_text(vec![
                text("✦ ", None, None),
                text("Codex", None, Some("bold")),
                json!(" · "),
                text("ctx —", None, None),
                json!(" · "),
                text("—\u{a0}tok/s", None, None)
            ])])
        );
        let serialized = tree.to_string();
        assert!(!serialized.contains("color"));
        assert!(!serialized.contains("background"));
        assert!(!serialized.contains([
            '\u{e0ba}', '\u{e0bc}', '\u{e0b6}', '\u{e0b4}', '\u{e0b0}', '▶'
        ]));
    }

    #[test]
    fn classic_angled_keeps_original_colors_and_muted_idle_tps() {
        let config: Config = serde_json::from_value(json!({
            "theme":"classic", "powerline_style":"angled", "fields":["model","tps"],
            "colors":{"model":"#ABCDEF"}
        }))
        .unwrap();
        let tree = config.render(
            Snapshot::new(&Value::Null),
            Rates {
                recent: Some(0.0),
                average: None,
            },
        );
        let children = tree["children"].as_array().unwrap();
        assert_eq!(children.len(), 4);
        assert_eq!(children[0]["props"]["background"], "#5F87AF");
        assert_eq!(
            children[0]["children"][1]["children"][1],
            text("Codex", Some("#ABCDEF"), Some("bold"))
        );
        assert_eq!(
            children[1],
            segment_row(
                Some("#D7AF5F"),
                vec![text("\u{e0b0}", Some("#5F87AF"), None)]
            )
        );
        assert_eq!(
            children[2]["children"][1]["children"],
            json!([text("0.0\u{a0}tok/s", Some("#594310"), None)])
        );
        assert_eq!(
            children[3],
            segment_row(None, vec![text("\u{e0b0}", Some("#D7AF5F"), None)])
        );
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
