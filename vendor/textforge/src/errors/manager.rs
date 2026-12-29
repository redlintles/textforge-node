//! The deprecated [`ErrorManager`].
#![allow(deprecated)]

use colored::Colorize;

use super::TextForgeError;

/// Collects the errors reported while a processor works; it can also print
/// them or panic on the first one.
///
/// Deprecated since 0.4.0: the processor no longer records into it (it kept
/// every error for the lifetime of the processor, and nothing read them).
/// Errors ignored by [`tryi`](crate::tokens::instructions::tryi::Tryi) are
/// kept per run and shown by the debug methods; render an error with
/// [`TextForgeError::report`].
#[deprecated(
    since = "0.4.0",
    note = "the processor no longer records errors here; use the error a method returns and TextForgeError::report"
)]
#[derive(Default, Clone)]
pub struct ErrorManager {
    pub(super) panic_with_error: bool,
    pub(super) show_warnings: bool,
    pub(super) error_vec: Vec<TextForgeError>,
}

#[allow(deprecated)]
impl ErrorManager {
    /// Panic on the next error added.
    pub fn will_panic(&mut self, val: bool) {
        self.panic_with_error = val;
    }

    /// Print each error added (and enable colored output).
    pub fn will_log(&mut self, val: bool) {
        self.show_warnings = val;

        // Tie "log mode" to color output by default.
        colored::control::set_override(val);
    }

    /// Records an error.
    pub fn add_error(&mut self, err: TextForgeError) {
        self.error_vec.push(err);
    }

    /// Whether any error was recorded.
    pub fn has_errors(&self) -> bool {
        !self.error_vec.is_empty()
    }

    /// Optional: reserve capacity when you expect many errors in a big pipeline.
    pub fn reserve_errors(&mut self, additional: usize) {
        self.error_vec.reserve(additional);
    }

    /// Keeps existing API: prints to stdout.
    /// Internally uses a writer so it can be unit-tested and buffered.
    pub fn print_errors(&self) {
        use std::io::{self, BufWriter};
        let stdout = io::stdout();
        let mut w = BufWriter::new(stdout.lock());
        let _ = self.write_errors(&mut w);
    }

    /// Internal helper: write formatted errors into any writer (test-friendly).
    pub(super) fn write_errors<W: std::io::Write>(&self, mut w: W) -> std::io::Result<()> {
        for (index, error) in self.error_vec.iter().enumerate() {
            writeln!(
                w,
                "[{}] {} {}\n\t{} {}\n\t{} {}\n\t{} {}",
                index.to_string().blue(),
                "Code:".bold().red(),
                error.error_code.get_error_code().to_string().red().bold(),
                "Instruction:".bold().cyan(),
                error.instruction.as_ref().cyan(),
                "Message:".bold().yellow(),
                // IMPORTANT: avoid allocating; get_message returns &Cow now.
                error.error_code.get_message().as_ref().yellow(),
                "Processing:".bold().dimmed(),
                error.input.as_ref().dimmed()
            )?;
        }
        Ok(())
    }

    /// Optional: consistent behavior when you want to both store and act on an error.
    /// Does not change any existing behavior unless you choose to use it.
    pub fn handle_error(&mut self, err: TextForgeError) {
        self.add_error(err.clone());

        if self.show_warnings {
            println!("{err}");
        }

        if self.panic_with_error {
            panic!("{err}");
        }
    }
}
