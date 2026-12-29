//! [`TextForgeError`] and what a run adds to it: trace, parameters, cause.
use std::{borrow::Cow, error::Error, fmt::Display};

use super::{ErrorReport, TextForgeErrorCode};

/// An error: what went wrong ([`TextForgeErrorCode`]), where (the instruction or
/// stage) and on what (a parameter, a path or an excerpt of the text).
///
/// Errors raised while a pipeline runs also carry [`details`](Self::details):
/// the instructions they passed through, the parameters of the instruction
/// that failed and the cause. [`Display`] is one plain line;
/// [`report`](Self::report) renders everything, in color on a terminal.
///
/// ```
/// use textforge::api::{processor::{TextForgeProcessor, TextForgeProcessorMethods}, TextForgeBuilderMethods};
/// let mut processor = TextForgeProcessor::new();
/// let id = processor.create_pipeline().delete_chunk(9, 9)?.build()?;
/// let error = processor.process_all(&id, "a").unwrap_err();
/// assert_eq!(error.error_code.get_error_code(), 12);
/// assert!(error.to_string().starts_with("error[12] IndexOutOfRange: "));
/// assert_eq!(error.parameters()[0].name, "start");
/// assert_eq!(error.parameters()[0].value, "9");
/// let report = error.report().color(false).to_string();
/// assert!(report.contains("start = 9"));
/// # Ok::<(), textforge::errors::TextForgeError>(())
/// ```
#[derive(Clone)]
pub struct TextForgeError {
    /// What went wrong, with a message.
    pub error_code: TextForgeErrorCode,
    /// The instruction or stage that reported the error.
    pub instruction: Cow<'static, str>,
    /// What the error is about: a parameter, a path or an excerpt of the text
    /// (see [`input_excerpt`](super::input_excerpt)).
    pub input: Cow<'static, str>,
    /// What the run added while the error left the pipeline: trace,
    /// parameters, cause. `None` for errors that did not pass through a
    /// running instruction (and boxed, so a `Result` stays small).
    pub details: Option<Box<ErrorDetails>>,
}

/// The fields, with `details` only when there are some (so an error without
/// them prints as before 0.4.0).
impl std::fmt::Debug for TextForgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut debug = f.debug_struct("TextForgeError");
        debug
            .field("error_code", &self.error_code)
            .field("instruction", &self.instruction)
            .field("input", &self.input);
        if let Some(details) = &self.details {
            debug.field("details", details);
        }
        debug.finish()
    }
}

/// Two errors are equal when their code, message, instruction and input are:
/// [`details`](TextForgeError::details) are diagnostics and are not compared.
impl PartialEq for TextForgeError {
    fn eq(&self, other: &Self) -> bool {
        self.error_code == other.error_code
            && self.instruction == other.instruction
            && self.input == other.input
    }
}

/// What an error passed through and worked on, collected while it leaves the
/// pipeline (only on the error path: a run that succeeds builds none of it).
/// See [`TextForgeError::trace`], [`TextForgeError::parameters`] and
/// [`TextForgeError::cause`].
///
/// ```
/// use textforge::errors::{TextForgeError, TextForgeErrorCode};
/// let error = TextForgeError::new(TextForgeErrorCode::FileReadingError("cannot read `a.txt`".into()), "apf", "a.txt")
///     .with_cause("permission denied");
/// assert_eq!(error.details.as_ref().unwrap().cause.as_deref(), Some("permission denied"));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ErrorDetails {
    /// The instructions the error passed through, **innermost first** (the
    /// one that failed, then the `iter`, block or joined pipeline around it).
    pub frames: Vec<TraceFrame>,
    /// The parameters of the instruction that failed, with the values it ran
    /// with.
    pub parameters: Vec<ErrorParameter>,
    /// The lower-level error behind this one (the operating system's I/O
    /// error, the regex error, …).
    pub cause: Option<String>,
    /// A note for the next frame, set by the container that knows it (the
    /// iteration of `iter`, the step of a block).
    pending_note: Option<String>,
}

/// One instruction an error passed through. See [`ErrorDetails::frames`].
///
/// ```
/// use textforge::errors::TraceFrame;
/// let frame = TraceFrame::new("dlc 9 9;", Some("clean.textforge:3".into()), None);
/// assert_eq!(frame.location.as_deref(), Some("clean.textforge:3"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct TraceFrame {
    /// The instruction as it ran (the failing one with its resolved values).
    pub instruction: String,
    /// `file:line` of the instruction, when the pipeline came from a file.
    pub location: Option<String>,
    /// What the container was doing (`__COUNTER__ = 1 (iteration 2 of 3)`).
    pub note: Option<String>,
}

impl TraceFrame {
    /// A frame for `instruction`, at `location`, with an optional note.
    pub fn new(
        instruction: impl Into<String>,
        location: Option<String>,
        note: Option<String>,
    ) -> Self {
        Self {
            instruction: instruction.into(),
            location,
            note,
        }
    }
}

/// One parameter of the instruction that failed. See
/// [`ErrorDetails::parameters`].
///
/// ```
/// use textforge::errors::ErrorParameter;
/// let parameter = ErrorParameter::new("start", "9", Some("[[n + 1]]".into()));
/// assert_eq!(parameter.written.as_deref(), Some("[[n + 1]]"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ErrorParameter {
    /// The name of the parameter in the instruction's syntax (`start`), or
    /// `parameter N` when it has none.
    pub name: String,
    /// The value the instruction ran with, after interpolation.
    pub value: String,
    /// The parameter as written in the pipeline, when it differs from the
    /// value (a variable or an expression).
    pub written: Option<String>,
}

impl ErrorParameter {
    /// A parameter `name` with `value`, written as `written` when it differs.
    pub fn new(name: impl Into<String>, value: impl Into<String>, written: Option<String>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
            written,
        }
    }
}

impl Error for TextForgeError {}

/// One plain line, without color: `error[12] IndexOutOfRange: message (in:
/// instruction)`. Use [`TextForgeError::report`] for the full report.
impl Display for TextForgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.error_code)?;
        if !self.instruction.is_empty() {
            write!(f, " (in: {})", self.instruction)?;
        }
        Ok(())
    }
}

impl TextForgeError {
    /// Builds an error from its code, the reporting instruction and its input.
    pub fn new<I, T>(error_code: TextForgeErrorCode, instruction: I, input: T) -> Self
    where
        I: Into<Cow<'static, str>>,
        T: Into<Cow<'static, str>>,
    {
        TextForgeError {
            error_code,
            instruction: instruction.into(),
            input: input.into(),
            details: None,
        }
    }

    // Cheap helpers (do not change public fields; just convenience)
    /// The reporting instruction, as `&str`.
    pub fn instruction_str(&self) -> &str {
        self.instruction.as_ref()
    }
    /// The input, as `&str`.
    pub fn input_str(&self) -> &str {
        self.input.as_ref()
    }

    /// The details, created empty when the error has none yet.
    pub(crate) fn details_mut(&mut self) -> &mut ErrorDetails {
        self.details.get_or_insert_with(Box::default)
    }

    /// The instructions the error passed through, **outermost first**, the
    /// last one being the instruction that failed. Empty for errors that were
    /// not raised by a running instruction.
    pub fn trace(&self) -> impl DoubleEndedIterator<Item = &TraceFrame> {
        self.details
            .iter()
            .flat_map(|details| details.frames.iter().rev())
    }

    /// The parameters of the instruction that failed (empty when unknown).
    pub fn parameters(&self) -> &[ErrorParameter] {
        self.details
            .as_ref()
            .map_or(&[], |details| details.parameters.as_slice())
    }

    /// The lower-level error behind this one, when there is one.
    pub fn cause(&self) -> Option<&str> {
        self.details.as_ref()?.cause.as_deref()
    }

    /// This error, caused by `cause` (an I/O error, a regex error, …).
    pub fn with_cause(mut self, cause: impl Display) -> Self {
        self.details_mut().cause = Some(cause.to_string());
        self
    }

    /// Whether [`tryi`](crate::tokens::instructions::tryi::Tryi) may ignore
    /// this error: every error an instruction raises while it runs, except a
    /// safety limit ([`TextForgeErrorCode::LimitExceededError`]).
    pub fn is_ignorable(&self) -> bool {
        self.error_code.ignorable()
    }

    /// The full report: kind, message, trace, parameters, input, cause and a
    /// hint, in color when the terminal supports it (see [`ErrorReport`]).
    pub fn report(&self) -> ErrorReport<'_> {
        ErrorReport {
            error: self,
            ignored: false,
            color: colored::control::SHOULD_COLORIZE.should_colorize(),
        }
    }

    /// Note what the enclosing container was doing (the iteration, the step),
    /// for the container's own frame; an inner container's note is kept.
    pub(crate) fn with_note(mut self, note: impl FnOnce() -> String) -> Self {
        let details = self.details_mut();
        if details.pending_note.is_none() {
            details.pending_note = Some(note());
        }
        self
    }

    /// Add the frame of an instruction the error is leaving (innermost
    /// first), with the pending note, and its parameters when the instruction
    /// is the one that failed.
    pub(crate) fn push_frame(
        &mut self,
        instruction: String,
        location: Option<String>,
        parameters: impl FnOnce() -> Vec<ErrorParameter>,
    ) {
        let details = self.details_mut();
        let note = details.pending_note.take();
        if details.frames.is_empty() && details.parameters.is_empty() {
            details.parameters = parameters();
        }
        details.frames.push(TraceFrame {
            instruction,
            location,
            note,
        });
    }
}
