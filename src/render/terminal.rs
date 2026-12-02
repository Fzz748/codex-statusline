use std::env;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum TerminalColors {
    #[default]
    Rich,
    Basic,
    Off,
}

impl TerminalColors {
    pub(super) fn detect() -> Self {
        Self::from_env(|name| env::var(name).ok())
    }

    // MCP stdout is a pipe. Its is_terminal() result says nothing about the TUI.
    fn from_env(get: impl Fn(&str) -> Option<String>) -> Self {
        if get("NO_COLOR").is_some_and(|value| !value.is_empty() && value != "0") {
            return Self::Off;
        }
        if let Some(force) = get("FORCE_COLOR") {
            return match force.as_str() {
                "0" | "false" => Self::Off,
                value if value.parse::<u32>().is_ok_and(|level| level >= 2) => Self::Rich,
                _ => Self::Basic,
            };
        }
        if get("WT_SESSION").is_some() {
            return Self::Rich;
        }
        let term = get("TERM").unwrap_or_default();
        if term == "dumb" {
            return Self::Off;
        }
        if matches!(get("COLORTERM").as_deref(), Some("truecolor" | "24bit"))
            || matches!(
                get("TERM_PROGRAM").as_deref(),
                Some("iTerm.app" | "Apple_Terminal")
            )
            || ["256", "256color", "direct", "truecolor"]
                .iter()
                .any(|suffix| term.ends_with(suffix))
        {
            Self::Rich
        } else {
            Self::Basic
        }
    }

    pub(super) fn adapt(self, color: &str) -> &str {
        if self != Self::Basic {
            return color;
        }
        let Some(hex) = color.strip_prefix('#').filter(|value| value.len() == 6) else {
            return color;
        };
        let Ok(rgb) = u32::from_str_radix(hex, 16) else {
            return color;
        };
        // UiTree accepts eight named ANSI colors. The terminal chooses their
        // actual shades; use xterm's default palette to approximate overrides.
        const ANSI: [(&str, [u8; 3]); 8] = [
            ("black", [0, 0, 0]),
            ("red", [205, 0, 0]),
            ("green", [0, 205, 0]),
            ("yellow", [205, 205, 0]),
            ("blue", [0, 0, 238]),
            ("magenta", [205, 0, 205]),
            ("cyan", [0, 205, 205]),
            ("white", [229, 229, 229]),
        ];
        let [_, red, green, blue] = rgb.to_be_bytes();
        ANSI.iter()
            .min_by_key(|(_, candidate)| {
                candidate
                    .iter()
                    .zip([red, green, blue])
                    .map(|(a, b)| i32::from(a.abs_diff(b)).pow(2))
                    .sum::<i32>()
            })
            .unwrap()
            .0
    }
}

#[cfg(test)]
mod tests {
    use super::TerminalColors::{self, *};

    #[test]
    fn uses_only_color_hints_available_to_the_provider() {
        let cases: &[(&[(&str, &str)], TerminalColors)] = &[
            (&[], Basic),
            (&[("TERM", "xterm")], Basic),
            (&[("TERM", "dumb")], Off),
            (&[("WT_SESSION", "test")], Rich),
            (&[("COLORTERM", "truecolor")], Rich),
            (&[("COLORTERM", "24bit")], Rich),
            (&[("TERM", "tmux-256color")], Rich),
            (&[("TERM_PROGRAM", "iTerm.app")], Rich),
            (&[("TERM_PROGRAM", "Apple_Terminal")], Rich),
            (&[("FORCE_COLOR", "3")], Rich),
            (&[("FORCE_COLOR", "2")], Rich),
            (&[("FORCE_COLOR", "1"), ("WT_SESSION", "test")], Basic),
            (&[("FORCE_COLOR", "false")], Off),
            (&[("NO_COLOR", "1"), ("FORCE_COLOR", "3")], Off),
        ];
        for &(environment, expected) in cases {
            let result = TerminalColors::from_env(|name| {
                environment
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, val)| val.to_string())
            });
            assert_eq!(result, expected, "{environment:?}");
        }
    }

    #[test]
    fn approximates_only_literal_colors_for_a_basic_terminal() {
        assert_eq!(Basic.adapt("#DB32D8"), "magenta");
        assert_eq!(Basic.adapt("#faf9f1"), "white");
        assert_eq!(Basic.adapt("status-limit"), "status-limit");
        assert_eq!(Rich.adapt("#DB32D8"), "#DB32D8");
    }
}
