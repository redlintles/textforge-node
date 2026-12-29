//! [`ErrorReport`]: an error rendered for people, in color on a terminal.
use std::fmt::Display;

use colored::Color;

use super::{TextForgeError, TraceFrame};

/// The report of a [`TextForgeError`], from [`TextForgeError::report`]: a
/// traceback in the manner of Python and Java, for people. Its layout may
/// change between versions; programs should read the error's fields.
///
/// ```
/// use textforge::errors::{TextForgeError, TextForgeErrorCode};
/// let error = TextForgeError::new(
///     TextForgeErrorCode::IndexOutOfRange("index 9 is past the end".into()), "dls 9;", "abc",
/// );
/// let report = error.report().color(false).to_string();
/// assert!(report.starts_with("error[12] IndexOutOfRange: index 9 is past the end"));
/// assert!(report.contains("--> dls 9;"));
/// assert!(error.report().ignored(true).color(false).to_string().starts_with("warning[12]"));
/// ```
pub struct ErrorReport<'a> {
    pub(super) error: &'a TextForgeError,
    pub(super) ignored: bool,
    pub(super) color: bool,
}

/// Widest instruction shown in a trace line.
const MAX_TRACE_INSTRUCTION_CHARS: usize = 70;

impl ErrorReport<'_> {
    /// Report the error as one `tryi` ignored: a `warning`, and what happened
    /// instead.
    pub fn ignored(mut self, ignored: bool) -> Self {
        self.ignored = ignored;
        self
    }

    /// Color the report (`true`) or write plain text (`false`). By default it
    /// follows `colored` (`NO_COLOR`, `CLICOLOR`, whether stdout is a terminal).
    pub fn color(mut self, color: bool) -> Self {
        self.color = color;
        self
    }

    /// `text` in the SGR style `style` (`"1;31"`: bold red) when coloring.
    /// Written directly, so `color(true)` colors whatever `colored` decides.
    fn paint(&self, text: &str, style: &str) -> String {
        if self.color {
            format!("\x1b[{style}m{text}\x1b[0m")
        } else {
            text.to_owned()
        }
    }
}

/// The SGR foreground code of `color`.
fn sgr(color: Color) -> &'static str {
    match color {
        Color::Red => "31",
        Color::Yellow => "33",
        Color::Magenta => "35",
        _ => "39",
    }
}

fn shorten(text: &str, max: usize) -> String {
    let text = text.trim_end_matches(['\n', ';']).trim_end();
    match text.char_indices().nth(max) {
        None => format!("{text};"),
        Some((cut, _)) => format!("{}…", &text[..cut]),
    }
}

impl Display for ErrorReport<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let error = self.error;
        let code = &error.error_code;
        let (word, color) = if self.ignored {
            ("warning", Color::Yellow)
        } else {
            ("error", code.severity_color())
        };
        let label = format!("{word}[{}]", code.get_error_code());
        write!(
            f,
            "{} {}",
            self.paint(&label, &format!("1;{}", sgr(color))),
            self.paint(code.name(), "1")
        )?;
        if self.ignored {
            write!(f, " {}", self.paint("(ignored by tryi)", "33"))?;
        }
        write!(f, ": {}", code.message())?;
        if !error.instruction.is_empty() {
            write!(f, "\n  {} {}", self.paint("-->", "1;36"), error.instruction)?;
        }

        let frames: Vec<&TraceFrame> = error.trace().collect();
        if !frames.is_empty() {
            // An inner instruction is on its container's source line.
            let mut locations = Vec::with_capacity(frames.len());
            let mut last = None;
            for frame in &frames {
                if frame.location.is_some() {
                    last = frame.location.clone();
                }
                locations.push(last.clone().unwrap_or_default());
            }
            let width = locations
                .iter()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(0);
            write!(f, "\n\n  {}", self.paint("Trace (outermost first):", "1"))?;
            for (index, (frame, location)) in frames.iter().zip(&locations).enumerate() {
                let failed = index + 1 == frames.len();
                let arrow = if failed {
                    self.paint("→", "1;31")
                } else {
                    " ".to_owned()
                };
                let location = format!("{location:<width$}");
                write!(
                    f,
                    "\n    {arrow} {}{}{}",
                    if width > 0 {
                        format!("{}  ", self.paint(&location, "2"))
                    } else {
                        String::new()
                    },
                    self.paint(
                        &shorten(&frame.instruction, MAX_TRACE_INSTRUCTION_CHARS),
                        "33"
                    ),
                    match (&frame.note, failed) {
                        (Some(note), _) => format!("  {}", self.paint(&format!("· {note}"), "2")),
                        (None, true) => format!("  {}", self.paint("← failed here", "31")),
                        (None, false) => String::new(),
                    }
                )?;
            }
        }

        let parameters = error.parameters();
        if !parameters.is_empty() {
            let width = parameters
                .iter()
                .map(|p| p.name.chars().count())
                .max()
                .unwrap_or(0);
            write!(f, "\n\n  {}", self.paint("Parameters:", "1"))?;
            for parameter in parameters {
                let name = format!("{:<width$}", parameter.name);
                write!(f, "\n    {} = {}", self.paint(&name, "36"), parameter.value)?;
                if let Some(written) = &parameter.written {
                    write!(f, "   {}", self.paint(&format!("(written {written})"), "2"))?;
                }
            }
        }

        if !error.input.is_empty() {
            write!(
                f,
                "\n\n  {} {}",
                self.paint("Input:", "1"),
                self.paint(&error.input.escape_debug().to_string(), "2")
            )?;
        }
        if let Some(cause) = error.cause() {
            write!(f, "\n\n  {} {cause}", self.paint("Caused by:", "1;33"))?;
        }
        if let Some(hint) = code.hint() {
            write!(f, "\n\n  {} {hint}", self.paint("Hint:", "1;32"))?;
        }
        if self.ignored {
            write!(
                f,
                "\n\n  {}",
                self.paint(
                    "The instruction was skipped: the text and the variables are as they were before it, and the pipeline continued.",
                    "33",
                )
            )?;
        }
        Ok(())
    }
}
