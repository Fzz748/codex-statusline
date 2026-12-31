use super::{Config, Field};
use std::collections::HashSet;
use std::error::Error;
use std::{fs, io};
use toml_edit::Document;

impl Config {
    pub(crate) fn inherit_native_fields(&mut self) {
        // Cometix has its own two-line preset when no fields were selected.
        if self.fields.is_some() || matches!(self.layout, super::Layout::Cometix) {
            return;
        }
        match read_status_line() {
            Ok(Some(fields)) => {
                // The native TUI permits repeats. Keep them unless their rendered
                // output exceeds the MCP UiTree budget.
                let unique = super::unique_fields(&fields);
                self.unique_native_fields = (unique.len() < fields.len()).then_some(unique);
                self.fields = Some(fields);
            }
            Ok(None) => {}
            Err(error) => eprintln!("codex-statusline: {error}. Using the default footer fields."),
        }
    }
}

fn read_status_line() -> Result<Option<Vec<Field>>, Box<dyn Error>> {
    let executable = std::env::current_exe().ok();
    let path = crate::codex_home(executable.as_deref())?.join("config.toml");
    let source = match fs::read_to_string(&path) {
        Ok(source) => source,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("cannot read {}: {error}", path.display()).into()),
    };
    // TOML parser diagnostics may quote unrelated configuration values.
    let document =
        Document::parse(source).map_err(|_| format!("invalid TOML in {}", path.display()))?;
    let Some(tui) = document.get("tui") else {
        return Ok(None);
    };
    let tui = tui
        .as_table_like()
        .ok_or("expected a [tui] table in config.toml")?;
    let Some(selection) = tui.get("status_line") else {
        return Ok(None);
    };
    let items = selection
        .as_array()
        .ok_or("expected an array for tui.status_line in config.toml")?;
    let mut fields = Vec::new();
    let mut warned = HashSet::new();
    for item in items {
        match item.as_str() {
            Some("tps") => {} // Always append TPS once, at the end.
            Some(id) => match native_field(id) {
                Some(field) => fields.push(field),
                None if warned.insert(Some(id)) => {
                    eprintln!(
                        "codex-statusline: skipping unsupported tui.status_line field {id:?}"
                    );
                }
                None => {}
            },
            None if warned.insert(None) => {
                eprintln!("codex-statusline: skipping non-string entries in tui.status_line");
            }
            None => {}
        }
    }
    fields.push(Field::Tps);
    Ok(Some(fields))
}

// Native IDs and legacy aliases accepted by the Codex 0.171.0 status-line picker.
fn native_field(id: &str) -> Option<Field> {
    Some(match id {
        "model" | "model-name" => Field::Model,
        "model-with-reasoning" => Field::ModelWithReasoning,
        "reasoning" => Field::Reasoning,
        "current-dir" => Field::CurrentDir,
        "project-name" | "project" | "project-root" => Field::ProjectName,
        "hostname" => Field::Hostname,
        "git-branch" => Field::GitBranch,
        "branch-changes" => Field::BranchChanges,
        "run-state" | "status" => Field::AgentState,
        "permissions" => Field::Permissions,
        "approval-mode" | "approval" => Field::ApprovalMode,
        "context-remaining" => Field::ContextRemaining,
        "context-used" | "context-usage" => Field::ContextUsed,
        "five-hour-limit" => Field::FiveHourLimit,
        "weekly-limit" => Field::WeeklyLimit,
        "codex-version" => Field::CodexVersion,
        "context-window-size" => Field::ContextWindowSize,
        "used-tokens" => Field::UsedTokens,
        "total-input-tokens" => Field::TotalInputTokens,
        "total-output-tokens" => Field::OutputTokens,
        "thread-credits" => Field::ThreadCredits,
        "estimated-thread-cost" => Field::EstimatedThreadCost,
        "thread-id" | "session-id" => Field::ThreadId,
        "fast-mode" => Field::FastMode,
        "daybreak" => Field::Daybreak,
        "raw-output" => Field::RawOutput,
        "thread-name" => Field::ThreadName,
        "thread-title" => Field::ThreadTitle,
        "workspace-headline" => Field::WorkspaceHeadline,
        "profile" => Field::Profile,
        "provider" | "model-provider" => Field::Provider,
        _ => return None,
    })
}
