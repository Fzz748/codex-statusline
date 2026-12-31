mod cometix;
mod native;
mod terminal;

use crate::git;
use crate::quota;
use crate::snapshot::{Period, Snapshot};
use crate::speed::Rates;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use terminal::TerminalColors;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
enum Field {
    Model,
    ModelWithReasoning,
    GitBranch,
    BranchChanges,
    ProjectName,
    CurrentDir,
    Hostname,
    Provider,
    Reasoning,
    FastMode,
    Daybreak,
    RawOutput,
    CodexVersion,
    Profile,
    Permissions,
    ApprovalMode,
    Tps,
    AverageTps,
    #[serde(alias = "total_output_tokens")]
    OutputTokens,
    TotalInputTokens,
    CacheHitRate,
    UsedTokens,
    ContextWindowSize,
    ContextRemaining,
    ContextUsed,
    FiveHourLimit,
    FiveHourLimitResetAt,
    FiveHourLimitResetIn,
    WeeklyLimit,
    WeeklyLimitResetAt,
    WeeklyLimitResetIn,
    ThreadId,
    ThreadName,
    ThreadTitle,
    WorkspaceHeadline,
    ThreadCredits,
    EstimatedThreadCost,
    #[serde(alias = "run_state")]
    AgentState,
    #[serde(other)]
    Unknown,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Layout {
    #[default]
    Powerline,
    Cometix,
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
    #[serde(alias = "rounded")]
    Slant,
    Angled,
    Flat,
}

impl PowerlineStyle {
    fn glyphs(self) -> (Option<&'static str>, Option<&'static str>) {
        match self {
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
    fn palette(
        self,
        field: Field,
        index: usize,
        count: usize,
        colors: TerminalColors,
    ) -> PowerlinePalette {
        let [background, foreground, muted] = match (self, colors) {
            (_, TerminalColors::Basic) if field == Field::ContextRemaining => {
                // Keep green, yellow and red legible at every position in the ribbon.
                ["black", "white", "cyan"].map(str::to_owned)
            }
            (Self::Twilight, TerminalColors::Basic) => {
                const SEGMENTS: [[&str; 3]; 3] = [
                    ["magenta", "white", "yellow"],
                    ["blue", "white", "cyan"],
                    ["red", "white", "yellow"],
                ];
                SEGMENTS[index % SEGMENTS.len()].map(str::to_owned)
            }
            (Self::Classic, TerminalColors::Basic) => {
                field.section().basic_palette().map(str::to_owned)
            }
            (Self::Twilight, _) => twilight_colors(index, count),
            (Self::Classic, _) => field.classic_colors().map(str::to_owned),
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
    LastTps(f64),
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
    fn basic_palette(self) -> [&'static str; 3] {
        match self {
            Self::Model => ["blue", "white", "cyan"],
            Self::Throughput => ["yellow", "black", "blue"],
            Self::Limits => ["green", "black", "blue"],
            Self::Agent => ["magenta", "white", "yellow"],
        }
    }

    fn strip_palette(self, colors: TerminalColors) -> [&'static str; 3] {
        if colors == TerminalColors::Basic {
            return self.basic_palette();
        }
        match self {
            Self::Model => ["#005F5F", "#D7FFFA", "cyan"],
            Self::Throughput => ["#005F00", "#E6FFE1", "green"],
            Self::Limits => ["#5F5F00", "#FFF0C3", "yellow"],
            Self::Agent => ["#5F005F", "#F2E3FF", "magenta"],
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(deserialize_with = "plugin_fields")]
    fields: Option<Vec<Field>>,
    #[serde(skip)]
    unique_native_fields: Option<Vec<Field>>,
    colors: HashMap<Field, Option<String>>,
    use_colors: bool,
    #[serde(skip)]
    terminal_colors: TerminalColors,
    layout: Layout,
    gap: u8,
    wrap: bool,
    show_missing: bool,
    theme: Theme,
    powerline_style: PowerlineStyle,
    powerline_glyphs: bool,
    cometix_icons: bool,
    cometix_compact: bool,
    #[serde(skip)]
    checkout: OnceLock<Option<git::CheckoutCache>>,
    #[serde(skip)]
    branch_changes: OnceLock<Option<git::BranchChanges>>,
}

// Up to 24 detailed segments fit within Codex's 256-node UiTree budget,
// including separator rows and the multi-colored context bar.
const DETAILED_SEGMENT_LIMIT: usize = 24;

// Codex 0.171.0's built-in fields, followed by the provider's output speed.
const DEFAULT_FIELDS: &[Field] = &[
    Field::ModelWithReasoning,
    Field::CurrentDir,
    Field::ThreadName,
    Field::Tps,
];

impl Default for Config {
    fn default() -> Self {
        Self {
            fields: None,
            unique_native_fields: None,
            colors: HashMap::new(),
            use_colors: true,
            terminal_colors: TerminalColors::default(),
            layout: Layout::default(),
            gap: 2,
            wrap: true,
            show_missing: true,
            theme: Theme::default(),
            powerline_style: PowerlineStyle::default(),
            powerline_glyphs: true,
            cometix_icons: true,
            cometix_compact: false,
            checkout: OnceLock::new(),
            branch_changes: OnceLock::new(),
        }
    }
}

fn unique_fields(fields: &[Field]) -> Vec<Field> {
    let mut seen = HashSet::new();
    fields
        .iter()
        .copied()
        .filter(|&field| field != Field::Unknown && seen.insert(field))
        .collect()
}

// Explicit plugin JSON has always displayed each recognized field once.
fn plugin_fields<'de, D: Deserializer<'de>>(input: D) -> Result<Option<Vec<Field>>, D::Error> {
    Ok(Option::<Vec<Field>>::deserialize(input)?.map(|fields| unique_fields(&fields)))
}

impl Config {
    pub fn detect_terminal_colors(&mut self) {
        self.terminal_colors = TerminalColors::detect();
    }

    fn colors_enabled(&self) -> bool {
        self.use_colors && self.terminal_colors != TerminalColors::Off
    }

    pub fn render(&self, snapshot: Snapshot<'_>, rates: Rates) -> Value {
        self.render_at(snapshot, rates, quota::now_unix())
    }

    fn render_at(&self, snapshot: Snapshot<'_>, rates: Rates, now: u64) -> Value {
        if matches!(self.layout, Layout::Cometix) {
            return self.render_cometix(&snapshot, &rates, now);
        }
        let fields = self.fields.as_deref().unwrap_or(DEFAULT_FIELDS);
        let tree = self.render_fields(fields, &snapshot, &rates, now);
        if let Some(unique) = &self.unique_native_fields {
            let (nodes, text_bytes) = ui_size(&tree);
            if nodes > 256 || text_bytes > 16 * 1024 {
                return self.render_fields(unique, &snapshot, &rates, now);
            }
        }
        tree
    }

    fn render_fields(
        &self,
        fields: &[Field],
        snapshot: &Snapshot<'_>,
        rates: &Rates,
        now: u64,
    ) -> Value {
        let powerline = matches!(self.layout, Layout::Powerline);
        let strip = matches!(self.layout, Layout::Strip);
        if powerline {
            return self.render_powerline(fields, snapshot, rates, now);
        }
        let rendered: Vec<_> = fields
            .iter()
            .filter_map(|&field| {
                let value = field.value(self, snapshot, rates, now).or_else(|| {
                    (self.show_missing && field.show_placeholder(snapshot)).then(|| "—".to_owned())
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
        if !self.colors_enabled() {
            return None;
        }
        match self.colors.get(&field) {
            Some(None) => None,
            Some(Some(color)) if valid_color(color) => Some(self.terminal_colors.adapt(color)),
            _ => Some(default),
        }
    }

    fn checkout(&self, snapshot: &Snapshot<'_>) -> Option<git::Checkout> {
        let cwd = snapshot.cwd()?;
        self.checkout
            .get_or_init(git::CheckoutCache::start)
            .as_ref()?
            .get(cwd)
    }

    fn render_powerline(
        &self,
        fields: &[Field],
        snapshot: &Snapshot<'_>,
        rates: &Rates,
        now: u64,
    ) -> Value {
        let visible: Vec<_> = fields
            .iter()
            .filter_map(|&field| {
                let value = match field {
                    Field::ContextRemaining => {
                        snapshot.context_remaining().map(PowerlineValue::Context)
                    }
                    Field::Tps => rates
                        .recent
                        .map(PowerlineValue::Tps)
                        .or_else(|| rates.last.map(PowerlineValue::LastTps)),
                    _ => field
                        .value(self, snapshot, rates, now)
                        .map(PowerlineValue::Text),
                };
                let value = value.or_else(|| {
                    (self.show_missing && field.show_placeholder(snapshot))
                        .then_some(PowerlineValue::Missing)
                })?;
                Some((field, value))
            })
            .collect();
        if visible.is_empty() {
            return Value::Null;
        }

        let dense = visible.len() > DETAILED_SEGMENT_LIMIT;
        let palettes: Vec<_> = visible
            .iter()
            .enumerate()
            .map(|(index, (field, _))| {
                self.theme
                    .palette(*field, index, visible.len(), self.terminal_colors)
            })
            .collect();
        let colors_enabled = self.colors_enabled();
        let (left_glyph, right_glyph) = if colors_enabled && self.powerline_glyphs {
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
            let pad_left = colors_enabled && (index > 0 || left_glyph.is_none());
            let pad_right = colors_enabled && left_glyph.is_none();
            // Preserve icons, the context bar and speed styling in crowded layouts.
            let compact = dense
                && !matches!(
                    field,
                    Field::Model | Field::GitBranch | Field::ContextRemaining | Field::Tps
                );
            let padding = compact.then_some((
                if pad_left { "\u{a0}" } else { "" },
                if pad_right { "\u{a0}" } else { "" },
            ));
            let content = self.powerline_content(field, value, palette, padding);
            if colors_enabled {
                let children = if compact {
                    content
                } else {
                    let mut children = Vec::with_capacity(3);
                    if pad_left {
                        children.push(json!("\u{a0}"));
                    }
                    children.push(inline_text(content));
                    if pad_right {
                        children.push(json!("\u{a0}"));
                    }
                    children
                };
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
        if !colors_enabled {
            segments = vec![inline_text(segments)];
        }
        json!({"type":"row","props":{"gap":0,"wrap":"nowrap"},"children":segments})
    }

    fn powerline_content(
        &self,
        field: Field,
        value: PowerlineValue,
        palette: &PowerlinePalette,
        padding: Option<(&str, &str)>,
    ) -> Vec<Value> {
        const BOLD: Option<&str> = Some("bold");
        let muted = self.colors_enabled().then_some(palette.muted.as_str());
        let foreground = self.color(field, &palette.foreground);
        match value {
            PowerlineValue::Context(remaining) => {
                let (active, empty) = context_colors(remaining, self.terminal_colors);
                let color = self.color(field, active);
                let empty_color = self.colors_enabled().then_some(empty);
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
            PowerlineValue::LastTps(value) => vec![
                text(&format!("{value:.1}"), foreground, None),
                text("\u{a0}tok/s\u{a0}last", muted, None),
            ],
            PowerlineValue::Missing if field == Field::ContextRemaining => {
                vec![text("ctx —", muted, None)]
            }
            PowerlineValue::Missing if field == Field::Tps => {
                vec![text("—\u{a0}tok/s", muted, None)]
            }
            PowerlineValue::Text(value) if matches!(field, Field::Model | Field::GitBranch) => {
                let (prefix, weight) = match field {
                    Field::Model => ("✦ ", BOLD),
                    _ if self.powerline_glyphs && self.colors_enabled() => ("\u{e0a0} ", None),
                    _ => ("⎇ ", None),
                };
                vec![
                    text(prefix, muted, None),
                    text(&truncate(value, 20), foreground, weight),
                ]
            }
            PowerlineValue::Text(_) | PowerlineValue::Missing => {
                let (value, weight) = match value {
                    PowerlineValue::Text(value) => (value, field.is_numeric().then_some("bold")),
                    _ => ("—".to_owned(), None),
                };
                let value = if field.is_long() {
                    truncate(value, 32)
                } else {
                    value
                };
                let mut children = Vec::new();
                let label = field.label(true);
                if let Some((left, right)) = padding {
                    let label = if label.is_empty() {
                        String::new()
                    } else {
                        format!("{label} ")
                    };
                    return vec![text(
                        &format!("{left}{label}{value}{right}"),
                        foreground,
                        weight,
                    )];
                }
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
                let [background, foreground, accent] =
                    panel[0].0.section().strip_palette(self.terminal_colors);
                let accent = self.colors_enabled().then_some(accent);
                // Codex collapses ASCII space at text edges. A nonbreaking space
                // keeps one terminal column of padding against the panel boundary.
                let mut children = Vec::new();
                if fields.len() <= DETAILED_SEGMENT_LIMIT {
                    children.push(text("▏", accent, None));
                }
                children.push(json!("\u{a0}"));
                for (index, (field, label)) in panel.iter().enumerate() {
                    if index > 0 {
                        children.push(text(" · ", accent, None));
                    }
                    children.push(text(label, self.color(*field, foreground), None));
                }
                children.push(json!("\u{a0}"));
                let background = self.colors_enabled().then_some(background);
                let base = self.colors_enabled().then_some(
                    if self.terminal_colors == TerminalColors::Basic {
                        foreground
                    } else {
                        "#F4F4F4"
                    },
                );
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
            Self::Model
            | Self::ModelWithReasoning
            | Self::FastMode
            | Self::Daybreak
            | Self::RawOutput
            | Self::CurrentDir
            | Self::ProjectName
            | Self::BranchChanges
            | Self::Hostname
            | Self::CodexVersion
            | Self::WorkspaceHeadline
            | Self::ThreadName
            | Self::ThreadTitle
            | Self::Unknown => "",
            Self::GitBranch if compact => "",
            Self::GitBranch => "Branch",
            Self::Provider | Self::Reasoning if compact => "",
            Self::Provider => "Provider",
            Self::Reasoning => "Reasoning",
            Self::Profile => "Profile",
            Self::Permissions => "Permissions",
            Self::ApprovalMode => "Approval",
            Self::Tps => "TPS",
            Self::AverageTps if compact => "Avg",
            Self::AverageTps => "Avg TPS",
            Self::OutputTokens => "Out",
            Self::TotalInputTokens => "In",
            Self::CacheHitRate => "Cache",
            Self::UsedTokens => "Used",
            Self::ContextWindowSize => "Window",
            Self::ContextRemaining => "Ctx",
            Self::ContextUsed => "Ctx used",
            Self::FiveHourLimit => "5h",
            Self::FiveHourLimitResetAt | Self::FiveHourLimitResetIn => "5h Reset",
            Self::WeeklyLimit => "Week",
            Self::WeeklyLimitResetAt | Self::WeeklyLimitResetIn => "W Reset",
            Self::ThreadId => "Thread",
            Self::ThreadCredits => "Credits",
            Self::EstimatedThreadCost => "Cost",
            Self::AgentState => "Agent",
        }
    }

    fn section(self) -> Section {
        match self {
            Self::Tps
            | Self::AverageTps
            | Self::OutputTokens
            | Self::TotalInputTokens
            | Self::CacheHitRate
            | Self::UsedTokens => Section::Throughput,
            Self::ContextRemaining
            | Self::ContextUsed
            | Self::ContextWindowSize
            | Self::FiveHourLimit
            | Self::FiveHourLimitResetAt
            | Self::FiveHourLimitResetIn
            | Self::WeeklyLimit
            | Self::WeeklyLimitResetAt
            | Self::WeeklyLimitResetIn
            | Self::ThreadCredits
            | Self::EstimatedThreadCost => Section::Limits,
            Self::AgentState
            | Self::Daybreak
            | Self::RawOutput
            | Self::FastMode
            | Self::Permissions
            | Self::ApprovalMode => Section::Agent,
            _ => Section::Model,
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
            Self::AverageTps
                | Self::OutputTokens
                | Self::TotalInputTokens
                | Self::CacheHitRate
                | Self::UsedTokens
                | Self::ContextWindowSize
                | Self::ContextUsed
                | Self::FiveHourLimit
                | Self::WeeklyLimit
                | Self::ThreadCredits
                | Self::EstimatedThreadCost
        )
    }

    fn is_long(self) -> bool {
        matches!(
            self,
            Self::CurrentDir
                | Self::WorkspaceHeadline
                | Self::ThreadId
                | Self::ThreadName
                | Self::ThreadTitle
        )
    }

    fn show_placeholder(self, snapshot: &Snapshot<'_>) -> bool {
        match self {
            Self::GitBranch
            | Self::ProjectName
            | Self::BranchChanges
            | Self::RawOutput
            | Self::ThreadName
            | Self::WorkspaceHeadline
            | Self::Profile => false,
            Self::UsedTokens => snapshot.used_tokens() != Some(0),
            _ => true,
        }
    }

    fn default_color(self) -> &'static str {
        match self {
            Self::Model | Self::ModelWithReasoning => "status-model",
            Self::GitBranch | Self::BranchChanges => "status-branch",
            Self::CurrentDir | Self::ProjectName => "status-path",
            Self::ThreadId | Self::ThreadName | Self::ThreadTitle => "status-thread",
            Self::FastMode
            | Self::Daybreak
            | Self::RawOutput
            | Self::Permissions
            | Self::ApprovalMode => "status-mode",
            Self::Tps
            | Self::AverageTps
            | Self::OutputTokens
            | Self::TotalInputTokens
            | Self::CacheHitRate
            | Self::UsedTokens
            | Self::ContextRemaining
            | Self::ContextUsed
            | Self::ContextWindowSize
            | Self::ThreadCredits
            | Self::EstimatedThreadCost => "status-usage",
            Self::FiveHourLimit
            | Self::WeeklyLimit
            | Self::FiveHourLimitResetAt
            | Self::FiveHourLimitResetIn
            | Self::WeeklyLimitResetAt
            | Self::WeeklyLimitResetIn => "status-limit",
            Self::AgentState => "status-state",
            _ => "status-metadata",
        }
    }

    fn value(
        self,
        config: &Config,
        snapshot: &Snapshot<'_>,
        rates: &Rates,
        now: u64,
    ) -> Option<String> {
        let value = match self {
            Self::Model => Some(snapshot.model().to_owned()),
            Self::ModelWithReasoning => snapshot.model_with_reasoning(),
            Self::GitBranch => config.checkout(snapshot)?.branch,
            Self::ProjectName => config.checkout(snapshot)?.project_name,
            Self::CurrentDir => snapshot.current_dir().map(str::to_owned),
            Self::Hostname => git::hostname().map(str::to_owned),
            Self::Provider => snapshot.provider().map(str::to_owned),
            Self::Reasoning => snapshot.reasoning().map(str::to_owned),
            Self::FastMode => snapshot.service_tier().map(str::to_owned),
            Self::Daybreak => snapshot.daybreak().map(str::to_owned),
            Self::RawOutput => snapshot.raw_output().map(str::to_owned),
            Self::CodexVersion => snapshot.cli_version().map(str::to_owned),
            Self::Profile => snapshot.profile().map(str::to_owned),
            Self::Permissions => snapshot.permissions().map(str::to_owned),
            Self::ApprovalMode => snapshot.approval_mode().map(str::to_owned),
            Self::Tps => rates
                .recent
                .map(|value| format!("{value:.1}"))
                .or_else(|| rates.last.map(|value| format!("{value:.1} last"))),
            Self::AverageTps => rates.average.map(|value| format!("{value:.1}")),
            Self::OutputTokens => snapshot.output_tokens().map(format_tokens),
            Self::TotalInputTokens => snapshot.input_tokens().map(format_tokens),
            Self::CacheHitRate => snapshot.cache_hit_rate().map(percentage),
            Self::UsedTokens => snapshot
                .used_tokens()
                .filter(|&value| value != 0)
                .map(format_tokens),
            Self::ContextWindowSize => snapshot.context_window_size().map(format_tokens),
            Self::ContextRemaining => snapshot.context_remaining().map(percentage),
            Self::ContextUsed => snapshot.context_used().map(percentage),
            Self::FiveHourLimit => snapshot.limit_remaining(Period::FiveHour).map(percentage),
            Self::FiveHourLimitResetAt => snapshot
                .limit_reset(Period::FiveHour)
                .map(|reset| reset.utc(now)),
            Self::FiveHourLimitResetIn => snapshot
                .limit_reset(Period::FiveHour)
                .map(|reset| reset.countdown(now)),
            Self::WeeklyLimit => snapshot.limit_remaining(Period::Weekly).map(percentage),
            Self::WeeklyLimitResetAt => snapshot
                .limit_reset(Period::Weekly)
                .map(|reset| reset.utc(now)),
            Self::WeeklyLimitResetIn => snapshot
                .limit_reset(Period::Weekly)
                .map(|reset| reset.countdown(now)),
            Self::ThreadId => snapshot.id().map(str::to_owned),
            Self::ThreadName => snapshot.thread_name().map(str::to_owned),
            Self::ThreadTitle => snapshot
                .thread_name()
                .or_else(|| snapshot.id())
                .map(str::to_owned),
            Self::WorkspaceHeadline => snapshot.workspace_headline().map(str::to_owned),
            Self::ThreadCredits => snapshot.thread_credits().map(format_credits),
            Self::EstimatedThreadCost => snapshot.thread_cost().map(format_cost),
            Self::AgentState => snapshot.agent().map(str::to_owned),
            Self::BranchChanges => {
                let cwd = snapshot.cwd()?;
                config
                    .branch_changes
                    .get_or_init(git::BranchChanges::start)
                    .as_ref()?
                    .get(cwd)
                    .map(|changes| changes.to_string())
            }
            Self::Unknown => None,
        }?;
        let value = display_text(&value);
        (!value.is_empty()).then_some(value)
    }
}

fn context_colors(remaining: f64, terminal: TerminalColors) -> (&'static str, &'static str) {
    let [healthy, caution, low, empty] = if terminal == TerminalColors::Basic {
        ["green", "yellow", "red", "white"]
    } else {
        ["#A6E3A1", "#F9E2AF", "#F38BA8", "#9B6A75"]
    };
    let active = if remaining > 35.0 {
        healthy
    } else if remaining > 15.0 {
        caution
    } else {
        low
    };
    (active, empty)
}

fn truncate(value: String, max_chars: usize) -> String {
    match value.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", &value[..end]),
        None => value,
    }
}

fn format_tokens(value: u64) -> String {
    let (unit, suffix) = match value {
        0..=999 => return value.to_string(),
        1_000..=999_499 => (1_000.0, "K"),
        999_500..=999_499_999 => (1_000_000.0, "M"),
        999_500_000..=999_499_999_999 => (1_000_000_000.0, "B"),
        _ => (1_000_000_000_000.0, "T"),
    };
    let scaled = value as f64 / unit;
    let precision = if scaled < 10.0 {
        2
    } else if scaled < 100.0 {
        1
    } else {
        0
    };
    format_decimal(scaled, precision, suffix)
}

fn format_credits(value: f64) -> String {
    let micros = u128::from(billing_micros(value));
    let (unit, suffix) = [
        (1_000_000_000_000_000_000, "T"),
        (1_000_000_000_000_000, "B"),
        (1_000_000_000_000, "M"),
        (1_000_000_000, "K"),
    ]
    .into_iter()
    .find(|(unit, _)| micros >= *unit)
    .unwrap_or((1_000_000, ""));
    let tenths = (micros * 10 + unit / 2) / unit;
    let (whole, fraction) = (tenths / 10, tenths % 10);
    if fraction == 0 {
        format!("{whole}{suffix}")
    } else {
        format!("{whole}.{fraction}{suffix}")
    }
}

fn format_cost(value: f64) -> String {
    match billing_micros(value) {
        micros @ 1..=99 => format!("~$0.{micros:06}"),
        micros @ 100..=9_999 => format!("~$0.{:04}", (micros + 50) / 100),
        micros => {
            let cents = micros.saturating_add(5_000) / 10_000;
            format!("~${}.{:02}", cents / 100, cents % 100)
        }
    }
}

fn billing_micros(value: f64) -> u64 {
    // The snapshot sends native integer micros as fractional credits or dollars.
    (value * 1_000_000.0).round() as u64
}

fn format_decimal(value: f64, precision: usize, suffix: &str) -> String {
    let formatted = format!("{value:.precision$}");
    let trimmed = if precision > 0 {
        formatted.trim_end_matches('0').trim_end_matches('.')
    } else {
        &formatted
    };
    format!("{trimmed}{suffix}")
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

fn ui_size(tree: &Value) -> (usize, usize) {
    if let Some(children) = tree["children"].as_array() {
        children
            .iter()
            .map(ui_size)
            .fold((1, 0), |(n, t), (cn, ct)| (n + cn, t + ct))
    } else {
        (
            usize::from(!tree.is_null()),
            tree.as_str().map_or(0, str::len),
        )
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
    fn conditionals_hide_missing_values_while_metrics_preserve_real_zeroes() {
        let mut settings = json!({
            "layout":"plain", "fields":[
                "git_branch", "project_name", "branch_changes", "raw_output", "thread_name",
                "workspace_headline", "profile", "used_tokens", "total_input_tokens",
                "output_tokens", "thread_credits", "estimated_thread_cost", "thread_title"
            ],
        });
        let config: Config = serde_json::from_value(settings.clone()).unwrap();
        let mut data = json!({"app":{"display_mode":"standard"}, "thread":{"id":"a-thread"}});
        let render =
            |config: &Config, data: &Value| config.render(Snapshot::new(data), Rates::default());
        assert_eq!(
            render(&config, &data),
            "Used —  In —  Out —  Credits —  Cost —  a-thread"
        );
        data["thread"]["usage"]["total"] = json!({
            "total_input_tokens":0,"cache_read_input_tokens":0,"output_tokens":0
        });
        assert_eq!(
            render(&config, &data),
            "In 0  Out 0  Credits —  Cost —  a-thread"
        );
        data["thread"]["usage"]["cost"] = json!({"total_credits":0});
        assert_eq!(
            render(&config, &data),
            "In 0  Out 0  Credits 0  Cost —  a-thread"
        );
        data["thread"]["usage"]["cost"] = json!({"total_cost_usd":0});
        data["thread"]["name"] = json!("Named thread");
        assert_eq!(
            render(&config, &data),
            "Named thread  In 0  Out 0  Credits —  Cost ~$0.00  Named thread"
        );
        settings["show_missing"] = json!(false);
        let config: Config = serde_json::from_value(settings).unwrap();
        assert_eq!(
            render(&config, &data),
            "Named thread  In 0  Out 0  Cost ~$0.00  Named thread"
        );
    }

    #[test]
    fn native_aliases_share_the_original_fields_and_colors() {
        let config: Config = serde_json::from_value(json!({
            "layout":"row", "fields":["run_state", "agent_state", "total_output_tokens", "output_tokens"],
            "colors":{"run_state":"green", "total_output_tokens":"blue"}
        })).unwrap();
        let data =
            json!({"thread":{"agent":{"state":"ready"},"usage":{"total":{"output_tokens":1000}}}});
        let tree = config.render(Snapshot::new(&data), Rates::default());
        assert_eq!(
            tree["children"],
            json!([
                text("Agent ready", Some("green"), None),
                text("Out 1K", Some("blue"), None)
            ])
        );
    }

    #[test]
    fn billing_display_rounds_reported_native_micros() {
        assert_eq!(format_credits(0.25), "0.3");
        assert_eq!(format_credits(1250.0), "1.3K");
        assert_eq!(format_cost(0.000049), "~$0.000049");
        assert_eq!(format_cost(0.00495), "~$0.0050");
        assert_eq!(format_cost(0.125), "~$0.13");
    }

    #[test]
    fn cache_hit_rate_is_an_optional_styled_percentage() {
        let data = json!({"thread":{"usage":{"total":{
            "total_input_tokens":3,"cache_read_input_tokens":2
        }}}});
        let default = Config::default().render(Snapshot::new(&data), Rates::default());
        assert!(!default.to_string().contains("Cache"));
        let config: Config = serde_json::from_value(json!({
            "fields":["cache_hit_rate"],"colors":{"cache_hit_rate":"cyan"}
        }))
        .unwrap();
        let tree = config.render(Snapshot::new(&data), Rates::default());
        let spans = &tree["children"][1]["children"][0]["children"];
        assert_eq!(spans[0]["children"][0], "Cache ");
        assert_eq!(spans[1], text("66.7%", Some("cyan"), Some("bold")));
    }

    #[test]
    fn powerline_keeps_long_fields_and_large_selections_within_ui_limits() {
        let repo = git::RepoFixture::new();
        git::run_test_git(&repo.0, &["init", "-b", "main"]);
        git::run_test_git(&repo.0, &["commit", "--allow-empty", "-m", "Base"]);
        let cwd = repo.0.to_string_lossy();
        let mut settings: Value =
            serde_json::from_str(include_str!("../config.full.example.json")).unwrap();
        assert_eq!(settings["fields"].as_array().unwrap().len(), 38);
        settings["layout"] = json!("powerline");
        let mut config: Config = serde_json::from_value(settings).unwrap();
        let data = json!({
            "app":{"display_mode":"raw","cli_version":"0.171.0"},
            "config":{"profile":"development"},
            "account":{"workspace":{"headline":"N".repeat(50)},"rate_limits":[{"limit_id":"codex",
                "primary_limit":{"window_minutes":300,"used_percent":20,"resets_at":1709220600},
                "secondary_limit":{"window_minutes":10080,"used_percent":25,"resets_at":1709825400}
            }]},
            "thread":{"id":"I".repeat(50), "name":"T".repeat(50),
                "workspace":{"cwd":cwd},
                "permissions":{"display_name":"Workspace"},
                "approval":{"policy":"never"},
                "agent":{"state":"working"},
                "model":{"display_name":"Model","reasoning_level":"high","provider":"openai",
                    "service_tier":"fast","access_program":"standard"},
                "usage":{"context":{"context_window_size":1000,"used_percentage":42},
                    "total":{"total_input_tokens":1200,"cache_read_input_tokens":200,"output_tokens":50},
                    "cost":{"total_credits":0,"total_cost_usd":0}}}
        });
        let rates = Rates {
            recent: Some(40.0),
            average: Some(35.0),
            ..Rates::default()
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
        for field in [Field::BranchChanges, Field::GitBranch, Field::ProjectName] {
            while field
                .value(&config, &Snapshot::new(&data), &rates, 1709220000)
                .is_none()
            {
                assert!(
                    std::time::Instant::now() < deadline,
                    "branch metadata stayed unavailable"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        fn has_text(tree: &Value, needle: &str) -> bool {
            tree.as_str().is_some_and(|text| text.contains(needle))
                || tree["children"]
                    .as_array()
                    .is_some_and(|children| children.iter().any(|child| has_text(child, needle)))
        }
        for (style, expected_children) in [
            (PowerlineStyle::Slant, 77),
            (PowerlineStyle::Angled, 76),
            (PowerlineStyle::Flat, 38),
        ] {
            config.powerline_style = style;
            let tree = config.render(Snapshot::new(&data), Rates { ..rates });
            let (count, _) = ui_size(&tree);
            assert!(count < 256, "footer used {count} UiTree nodes");
            // Even counting JSON framing and styling metadata, the wire value
            // remains well below the 64 KiB serialized UiTree limit.
            assert!(tree.to_string().len() < 65_536);
            assert_eq!(
                tree["children"].as_array().unwrap().len(),
                expected_children
            );
            for letter in ["I", "N", "T"] {
                assert!(has_text(&tree, &(letter.repeat(32) + "…")));
            }
            let shortened = cwd.chars().take(32).collect::<String>() + "…";
            assert!(has_text(&tree, &shortened));
        }
    }

    #[test]
    fn oversized_native_repetitions_fit_node_and_text_limits_and_keep_tps() {
        let data = json!({"thread":{"name":"名".repeat(96)}});
        for layout in [Layout::Powerline, Layout::Plain] {
            let unique = vec![Field::ThreadName, Field::Tps];
            let mut fields = vec![Field::ThreadName; 100];
            fields.push(Field::Tps);
            let mut config = Config {
                layout,
                fields: Some(fields),
                unique_native_fields: Some(unique.clone()),
                ..Config::default()
            };
            let tree = config.render(Snapshot::new(&data), Rates::default());
            config.fields = Some(unique);
            assert_eq!(tree, config.render(Snapshot::new(&data), Rates::default()));
            let (nodes, bytes) = ui_size(&tree);
            assert!(nodes <= 256 && bytes <= 16 * 1024);
        }
    }

    #[test]
    fn quota_fields_are_opt_in_and_count_down_on_each_render() {
        let config: Config = serde_json::from_value(json!({
            "layout":"plain",
            "fields":["five_hour_limit","five_hour_limit_reset_at","five_hour_limit_reset_in",
                "weekly_limit_reset_at","weekly_limit_reset_in"]
        }))
        .unwrap();
        let data = json!({"account":{"rate_limits":[{"limit_id":"codex",
            "primary_limit":{"window_minutes":10080,"used_percent":39,"resets_at":null},
            "secondary_limit":{"window_minutes":300,"used_percent":18,"resets_at":1709220600}
        }]}});
        let render = |now| config.render_at(Snapshot::new(&data), Rates::default(), now);
        assert_eq!(
            render(1709219850),
            "5h 82%  5h Reset 15:30 UTC  5h Reset 12m 30s  W Reset —  W Reset —"
        );
        assert_eq!(
            render(1709220565),
            "5h 82%  5h Reset 15:30 UTC  5h Reset 35s  W Reset —  W Reset —"
        );
        assert_eq!(
            render(1709220601),
            "5h 82%  5h Reset 15:30 UTC  5h Reset Due  W Reset —  W Reset —"
        );
        let default =
            Config::default().render_at(Snapshot::new(&data), Rates::default(), 1709220601);
        assert!(!default.to_string().contains("Reset"));
    }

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
    fn default_and_legacy_rounded_configs_render_tightly_padded_slant_segments() {
        let data = json!({"thread":{"model":{"display_name":"Example"},
            "usage":{"context":{"used_percentage":75}}}});
        for mut settings in [json!({}), json!({"powerline_style":"rounded"})] {
            settings["fields"] = json!(["model", "context_remaining", "tps"]);
            let config: Config = serde_json::from_value(settings).unwrap();
            let tree = config.render(
                Snapshot::new(&data),
                Rates {
                    recent: Some(30.0),
                    ..Rates::default()
                },
            );
            let children = tree["children"].as_array().unwrap();
            assert_eq!(children.len(), 7);
            assert_eq!(
                children[0],
                segment_row(None, vec![text("\u{e0ba}", Some("#4E3357"), None)])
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
                assert_eq!(bridge["children"][0]["children"][0], "\u{e0bc}");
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
        let palette = Theme::Twilight.palette(Field::GitBranch, 0, 1, TerminalColors::Rich);
        for (powerline_glyphs, icon) in [(true, "\u{e0a0} "), (false, "⎇ ")] {
            let config = Config {
                powerline_glyphs,
                ..Config::default()
            };
            assert_eq!(
                config.powerline_content(
                    Field::GitBranch,
                    PowerlineValue::Text("main".into()),
                    &palette,
                    None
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
    fn basic_powerline_keeps_caps_and_context_legible_in_both_themes() {
        for (theme, backgrounds) in [
            ("twilight", ["magenta", "black", "red"]),
            ("classic", ["blue", "black", "yellow"]),
        ] {
            let mut config: Config = serde_json::from_value(json!({
                "theme":theme, "fields":["model","context_remaining","tps"]
            }))
            .unwrap();
            config.terminal_colors = TerminalColors::Basic;
            for (remaining, active) in [(50, "green"), (35, "yellow"), (15, "red")] {
                let data =
                    json!({"thread":{"usage":{"context":{"used_percentage":100-remaining}}}});
                let tree = config.render(Snapshot::new(&data), Rates::default());
                assert!(!tree.to_string().contains('#'));
                let segments = tree["children"].as_array().unwrap();
                assert_eq!(segments.len(), 7);
                assert_eq!(
                    segments[0],
                    segment_row(None, vec![text("\u{e0ba}", Some(backgrounds[0]), None)])
                );
                for (i, background) in backgrounds.iter().enumerate() {
                    assert_eq!(segments[1 + 2 * i]["props"]["background"], *background);
                    assert_eq!(
                        segments[2 + 2 * i],
                        segment_row(
                            backgrounds.get(i + 1).copied(),
                            vec![text("\u{e0bc}", Some(background), None)]
                        )
                    );
                }
                let bar = &segments[3]["children"][1]["children"];
                assert_eq!(bar[0]["props"]["color"], active);
                assert_eq!(bar[1]["props"]["color"], "white");
                assert_eq!(
                    bar[3],
                    text(&format!("{remaining}%"), Some(active), Some("bold"))
                );
            }
        }
    }

    #[test]
    fn basic_palette_keeps_named_and_null_overrides_and_adapts_hex() {
        let mut config: Config = serde_json::from_value(json!({
            "fields":["model","provider","context_remaining"], "layout":"strip",
            "colors":{"model":"status-model", "provider":null, "context_remaining":"#FF0000"}
        }))
        .unwrap();
        config.terminal_colors = TerminalColors::Basic;
        let data = json!({"thread":{"model":{"provider":"local"}, "usage":{"context":{"used_percentage":50}}}});
        let tree = config.render(Snapshot::new(&data), Rates::default());
        assert!(!tree.to_string().contains('#'));
        let model_panel = &tree["children"][0];
        assert_eq!(model_panel["props"]["background"], "blue");
        let labels = &model_panel["children"][0]["children"];
        assert_eq!(labels[2]["props"]["color"], "status-model");
        assert!(labels[4].get("props").is_none());
        let context_panel = &tree["children"][1];
        assert_eq!(context_panel["props"]["background"], "green");
        assert_eq!(
            context_panel["children"][0]["children"][2]["props"]["color"],
            "red"
        );
    }

    #[test]
    fn terminal_off_matches_explicit_monochrome_in_every_layout() {
        let data = json!({"thread":{"usage":{"context":{"used_percentage":59}}}});
        for layout in ["powerline", "strip", "row", "column", "plain"] {
            let settings = json!({"layout":layout, "fields":["context_remaining","tps"], "colors":{"context_remaining":"green"}});
            let mut off: Config = serde_json::from_value(settings).unwrap();
            off.terminal_colors = TerminalColors::Off;
            let tree = off.render(Snapshot::new(&data), Rates::default());
            off.terminal_colors = TerminalColors::Rich;
            off.use_colors = false;
            assert_eq!(tree, off.render(Snapshot::new(&data), Rates::default()));
        }
        let config = Config {
            terminal_colors: TerminalColors::Off,
            ..Config::default()
        };
        let palette = Theme::Twilight.palette(Field::GitBranch, 0, 1, TerminalColors::Off);
        assert_eq!(
            config.powerline_content(
                Field::GitBranch,
                PowerlineValue::Text("main".into()),
                &palette,
                None
            ),
            [text("⎇ ", None, None), text("main", None, None)]
        );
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
            "fields":["model", "context_remaining", "tps"],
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
                ..Rates::default()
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
    fn tps_marks_the_last_measurement_and_prefers_a_live_sample() {
        let snapshot = Snapshot::new(&Value::Null);
        let last = Rates {
            last: Some(12.5),
            ..Rates::default()
        };
        let plain: Config =
            serde_json::from_value(json!({"layout":"plain","fields":["tps"]})).unwrap();
        assert_eq!(
            plain.render(Snapshot::new(&Value::Null), Rates { ..last }),
            "TPS 12.5 last"
        );
        let powerline = Config::default();
        let tree = powerline.render(snapshot, Rates { ..last });
        let tps = &tree["children"][5]["children"][1]["children"];
        assert_eq!(tps[0]["children"][0], "12.5");
        assert!(tps[0]["props"]["weight"].is_null());
        assert_eq!(tps[1]["children"][0], "\u{a0}tok/s\u{a0}last");
        assert_eq!(
            plain.render(
                Snapshot::new(&Value::Null),
                Rates {
                    recent: Some(20.0),
                    ..last
                }
            ),
            "TPS 20.0"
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
