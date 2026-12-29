//! [`TextForgeError`], its [`TextForgeErrorCode`] and the [`ErrorManager`]
//! that collects errors during processing.
use std::{borrow::Cow, fmt::Display};

mod code;
mod error;
mod manager;
mod report;

pub use code::TextForgeErrorCode;
pub use error::{ErrorDetails, ErrorParameter, TextForgeError, TraceFrame};
#[allow(deprecated)]
pub use manager::ErrorManager;
pub use report::ErrorReport;

/// The error of an instruction run without an execution context (for example
/// through `InstructionMethods::transform(input, None)`): `purpose` says what
/// the context is needed for.
pub(crate) fn context_required(instruction: &'static str, purpose: &str) -> TextForgeError {
    TextForgeError::new(
        TextForgeErrorCode::RequiredContextError(
            format!(
                "`{instruction}` needs an execution context to {purpose}; run it in a pipeline (TextForgeProcessor) instead of calling transform() without a context"
            )
            .into(),
        ),
        instruction,
        "",
    )
}

/// The error for a pattern that is not a valid regular expression.
pub(crate) fn regex_error(
    instruction: &'static str,
    pattern: &str,
    error: impl Display,
) -> TextForgeError {
    TextForgeError::new(
        TextForgeErrorCode::TextParsingError(
            format!("`{pattern}` is not a valid regular expression").into(),
        ),
        instruction,
        pattern.to_owned(),
    )
    .with_cause(error)
}

/// `count` followed by `word`, in the plural unless `count` is 1.
pub(crate) fn plural(count: usize, word: &str) -> String {
    if count == 1 {
        format!("1 {word}")
    } else {
        format!("{count} {word}s")
    }
}

/// Characters of the processed text an error keeps in its `input` field.
pub const INPUT_EXCERPT_CHARS: usize = 80;

/// The beginning of `text` for an error's `input` field: at most
/// [`INPUT_EXCERPT_CHARS`] characters, followed by `… [N bytes]` when the
/// text is longer. Errors about a position in the document use this instead of
/// copying the whole document, which could be hundreds of megabytes.
///
/// ```
/// use textforge::errors::input_excerpt;
/// assert_eq!(input_excerpt("short"), "short");
/// let long = "a".repeat(1000);
/// assert_eq!(input_excerpt(&long), format!("{}… [1000 bytes]", "a".repeat(80)));
/// ```
pub fn input_excerpt(text: &str) -> String {
    match text.char_indices().nth(INPUT_EXCERPT_CHARS) {
        None => text.to_owned(),
        Some((cut, _)) => format!("{}… [{} bytes]", &text[..cut], text.len()),
    }
}

/// The error for an unknown pipeline identifier, built when the closure is called.
pub fn token_array_not_found(identifier: &str) -> impl Fn() -> TextForgeError {
    // Built only when called: lookups that succeed format nothing.
    move || {
        TextForgeError::new(
            TextForgeErrorCode::TokenArrayNotFound(
                format!(
                    "no pipeline is registered with the id `{identifier}`; use the id returned when the pipeline was registered"
                )
                .into(),
            ),
            Cow::Borrowed("processor"),
            Cow::Owned(identifier.to_owned()),
        )
    }
}

#[cfg(feature = "test_access")]
#[cfg(test)]
#[allow(deprecated)]
mod tests;
