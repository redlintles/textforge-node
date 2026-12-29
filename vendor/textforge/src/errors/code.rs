//! [`TextForgeErrorCode`]: what went wrong, with its number and message.
use std::{borrow::Cow, fmt::Display};

use colored::Color;

/// The kind of an error, each with a message.
/// [`get_error_code`](Self::get_error_code) gives its stable number.
///
/// New codes are added in minor versions, so a `match` on this enum needs a
/// wildcard arm (`#[non_exhaustive]` since 0.5.0).
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum TextForgeErrorCode {
    /// A file does not exist.
    FileNotFound(Cow<'static, str>),
    /// A bytecode parameter has an unknown type.
    BytecodeParamNotRecognized(Cow<'static, str>),
    /// An unknown instruction mnemonic or opcode.
    TokenNotFound(Cow<'static, str>),
    /// An unknown pipeline identifier.
    TokenArrayNotFound(Cow<'static, str>),
    /// `cblk` names a block that was not defined.
    BlockNotFound(Cow<'static, str>),
    /// A variable that was not defined.
    VariableNotFound(Cow<'static, str>),
    /// An attempt to change a variable defined with `val`.
    NonMutableVariableError(Cow<'static, str>),
    /// A file could not be read.
    FileReadingError(Cow<'static, str>),
    /// A file could not be written.
    FileWritingError(Cow<'static, str>),
    /// A file could not be opened.
    FileOpeningError(Cow<'static, str>),
    /// A bytecode file or record is missing.
    BytecodeNotFound(Cow<'static, str>),
    /// A `.textforge` line could not be parsed.
    TextParsingError(Cow<'static, str>),
    /// A bytecode file is malformed.
    BytecodeParsingError(Cow<'static, str>),
    /// A bytecode parameter is malformed.
    BytecodeParamParsingError(Cow<'static, str>),
    /// An index that is not valid for the instruction.
    InvalidIndex(Cow<'static, str>),
    /// An index or line past the end of the text.
    IndexOutOfRange(Cow<'static, str>),
    /// Operands an operation cannot use.
    InvalidOperands(Cow<'static, str>),
    /// Parameters an instruction cannot use.
    InvalidParameters(Cow<'static, str>),
    /// A rule was broken: a reserved name, a nesting limit, a safety limit, and so on.
    ValidationError(Cow<'static, str>),
    /// The wrong number of parameters.
    InvalidArgumentNumber(Cow<'static, str>),
    /// A division by zero.
    ZeroDivisionError(Cow<'static, str>),
    /// A value could not be converted to the expected type.
    TryIntoFailError(Cow<'static, str>),
    /// A value of the wrong type for a parameter.
    IncompatibleTypeError(Cow<'static, str>),
    /// An instruction that needs an execution context ran without one.
    RequiredContextError(Cow<'static, str>),
    /// An unknown watcher name.
    WatcherNotFoundError(Cow<'static, str>),
    /// A pipeline or report could not be serialized.
    SerializationError(Cow<'static, str>),
    /// Any other error.
    GenericError(Cow<'static, str>),
    /// A block defined inside a block.
    NestedBlocksNotAllowedError(Cow<'static, str>),
    /// Bytes that are not valid UTF-8.
    InvalidUtf8Error(Cow<'static, str>),
    /// An expression that cannot be parsed or evaluated.
    InvalidExprError(Cow<'static, str>),
    /// A safety limit was reached (`max_iterations`, `max_generated_bytes`):
    /// the only error [`tryi`](crate::tokens::instructions::tryi::Tryi) never
    /// ignores. Before 0.4.0 it was a [`ValidationError`](Self::ValidationError).
    LimitExceededError(Cow<'static, str>),
    /// A call `<<name ...>>` to a function that does not exist. Detected when
    /// the pipeline is loaded. Before 0.5.0 `<<` was always text.
    FunctionNotFound(Cow<'static, str>),
    /// A function called with too few or too many arguments. Detected when
    /// the pipeline is loaded.
    FunctionArityError(Cow<'static, str>),
}

/// One plain line: `error[12] IndexOutOfRange: message`.
impl Display for TextForgeErrorCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "error[{}] {}: {}",
            self.get_error_code(),
            self.name(),
            self.message()
        )
    }
}

impl TextForgeErrorCode {
    /// The stable number of this kind of error (1–31).
    pub fn get_error_code(&self) -> u16 {
        match self {
            Self::FileNotFound(_) => 1u16,
            Self::TokenNotFound(_) => 2u16,
            Self::TokenArrayNotFound(_) => 3u16,
            Self::FileReadingError(_) => 4u16,
            Self::FileWritingError(_) => 5u16,
            Self::FileOpeningError(_) => 6u16,
            Self::BytecodeNotFound(_) => 7u16,
            Self::BlockNotFound(_) => 8u16,
            Self::VariableNotFound(_) => 9u16,
            Self::NonMutableVariableError(_) => 10u16,
            Self::InvalidOperands(_) => 11u16,
            Self::IndexOutOfRange(_) => 12u16,
            Self::InvalidIndex(_) => 13u16,
            Self::InvalidParameters(_) => 14u16,
            Self::InvalidArgumentNumber(_) => 15u16,
            Self::BytecodeParamNotRecognized(_) => 16u16,
            Self::TextParsingError(_) => 17u16,
            Self::BytecodeParsingError(_) => 18u16,
            Self::BytecodeParamParsingError(_) => 19u16,
            Self::ValidationError(_) => 20u16,
            Self::ZeroDivisionError(_) => 21u16,
            Self::TryIntoFailError(_) => 22u16,
            Self::IncompatibleTypeError(_) => 23u16,
            Self::RequiredContextError(_) => 24u16,
            Self::WatcherNotFoundError(_) => 25u16,
            Self::SerializationError(_) => 26u16,
            Self::GenericError(_) => 27u16,
            Self::NestedBlocksNotAllowedError(_) => 28u16,
            Self::InvalidUtf8Error(_) => 29u16,
            Self::InvalidExprError(_) => 30u16,
            Self::LimitExceededError(_) => 31u16,
            Self::FunctionNotFound(_) => 32u16,
            Self::FunctionArityError(_) => 33u16,
        }
    }

    /// The stable name of this kind of error, as reports show it
    /// (`IndexOutOfRange`).
    ///
    /// ```
    /// use textforge::errors::TextForgeErrorCode;
    /// assert_eq!(TextForgeErrorCode::IndexOutOfRange("".into()).name(), "IndexOutOfRange");
    /// ```
    pub fn name(&self) -> &'static str {
        match self {
            Self::FileNotFound(_) => "FileNotFound",
            Self::TokenNotFound(_) => "TokenNotFound",
            Self::TokenArrayNotFound(_) => "TokenArrayNotFound",
            Self::FileReadingError(_) => "FileReadingError",
            Self::FileWritingError(_) => "FileWritingError",
            Self::FileOpeningError(_) => "FileOpeningError",
            Self::BytecodeNotFound(_) => "BytecodeNotFound",
            Self::BlockNotFound(_) => "BlockNotFound",
            Self::VariableNotFound(_) => "VariableNotFound",
            Self::NonMutableVariableError(_) => "NonMutableVariableError",
            Self::InvalidOperands(_) => "InvalidOperands",
            Self::IndexOutOfRange(_) => "IndexOutOfRange",
            Self::InvalidIndex(_) => "InvalidIndex",
            Self::InvalidParameters(_) => "InvalidParameters",
            Self::InvalidArgumentNumber(_) => "InvalidArgumentNumber",
            Self::BytecodeParamNotRecognized(_) => "BytecodeParamNotRecognized",
            Self::TextParsingError(_) => "TextParsingError",
            Self::BytecodeParsingError(_) => "BytecodeParsingError",
            Self::BytecodeParamParsingError(_) => "BytecodeParamParsingError",
            Self::ValidationError(_) => "ValidationError",
            Self::ZeroDivisionError(_) => "ZeroDivisionError",
            Self::TryIntoFailError(_) => "TryIntoFailError",
            Self::IncompatibleTypeError(_) => "IncompatibleTypeError",
            Self::RequiredContextError(_) => "RequiredContextError",
            Self::WatcherNotFoundError(_) => "WatcherNotFoundError",
            Self::SerializationError(_) => "SerializationError",
            Self::GenericError(_) => "GenericError",
            Self::NestedBlocksNotAllowedError(_) => "NestedBlocksNotAllowedError",
            Self::InvalidUtf8Error(_) => "InvalidUtf8Error",
            Self::InvalidExprError(_) => "InvalidExprError",
            Self::LimitExceededError(_) => "LimitExceededError",
            Self::FunctionNotFound(_) => "FunctionNotFound",
            Self::FunctionArityError(_) => "FunctionArityError",
        }
    }

    /// Whether [`tryi`](crate::tokens::instructions::tryi::Tryi) may ignore
    /// this kind of error when the instruction it wraps raises it. Only the
    /// safety limits are not ignorable: the user sets them for the whole run
    /// (`.txfrc`, `txf` flags, `ExecutionProfile`), not the pipeline. Errors
    /// of loading (parse, validation, bytecode) never reach `tryi`, since they
    /// happen before the pipeline runs.
    ///
    /// The match has no wildcard on purpose: a new code must decide.
    ///
    /// ```
    /// use textforge::errors::TextForgeErrorCode;
    /// assert!(TextForgeErrorCode::IndexOutOfRange("".into()).ignorable());
    /// assert!(!TextForgeErrorCode::LimitExceededError("".into()).ignorable());
    /// ```
    pub fn ignorable(&self) -> bool {
        match self {
            Self::LimitExceededError(_) => false,
            Self::FileNotFound(_)
            | Self::TokenNotFound(_)
            | Self::TokenArrayNotFound(_)
            | Self::FileReadingError(_)
            | Self::FileWritingError(_)
            | Self::FileOpeningError(_)
            | Self::BytecodeNotFound(_)
            | Self::BlockNotFound(_)
            | Self::VariableNotFound(_)
            | Self::NonMutableVariableError(_)
            | Self::InvalidOperands(_)
            | Self::IndexOutOfRange(_)
            | Self::InvalidIndex(_)
            | Self::InvalidParameters(_)
            | Self::InvalidArgumentNumber(_)
            | Self::BytecodeParamNotRecognized(_)
            | Self::TextParsingError(_)
            | Self::BytecodeParsingError(_)
            | Self::BytecodeParamParsingError(_)
            | Self::ValidationError(_)
            | Self::ZeroDivisionError(_)
            | Self::TryIntoFailError(_)
            | Self::IncompatibleTypeError(_)
            | Self::RequiredContextError(_)
            | Self::WatcherNotFoundError(_)
            | Self::SerializationError(_)
            | Self::GenericError(_)
            | Self::NestedBlocksNotAllowedError(_)
            | Self::InvalidUtf8Error(_)
            | Self::InvalidExprError(_)
            | Self::FunctionNotFound(_)
            | Self::FunctionArityError(_) => true,
        }
    }

    /// A short suggestion for this kind of error, when there is a general one
    /// (reports print it as `Hint:`).
    ///
    /// ```
    /// use textforge::errors::TextForgeErrorCode;
    /// assert!(TextForgeErrorCode::IndexOutOfRange("".into()).hint().unwrap().contains("0"));
    /// ```
    pub fn hint(&self) -> Option<&'static str> {
        Some(match self {
            Self::IndexOutOfRange(_) | Self::InvalidIndex(_) => {
                "indices count characters, words and lines from 0; the last character is __LEN_CHARS__ - 1 and the last line __LINES__ - 1 (see docs/indices-and-ranges.md)"
            }
            Self::VariableNotFound(_) => {
                "define the variable with `var` or `val` before the instruction that reads it"
            }
            Self::NonMutableVariableError(_) => {
                "a variable defined with `val` cannot change; define it with `var` to change it with `mutv` or `eval`"
            }
            Self::BlockNotFound(_) => {
                "define the block with `blk {name} assoc {instruction};` before `cblk`"
            }
            Self::TokenNotFound(_) => {
                "the instruction index lists every instruction (README.md or the `tokens` page on docs.rs)"
            }
            Self::FileNotFound(_) | Self::FileOpeningError(_) => {
                "relative paths start from the directory of the pipeline file (in code, from the working directory)"
            }
            Self::LimitExceededError(_) => {
                "raise the limit or set it to \"unlimited\": .txfrc overrides, the txf flag or ExecutionProfile::limits; tryi does not ignore limits"
            }
            Self::InvalidExprError(_) => {
                "an expression in [[ ]] or eval must produce an integer, text or a boolean; functions (`<<name args>>`) are listed in docs/functions.md"
            }
            Self::NestedBlocksNotAllowedError(_) => {
                "define each block at the top level of the pipeline"
            }
            Self::FunctionNotFound(_) => {
                "docs/functions.md lists the functions; write \\<< to keep `<<` as text"
            }
            Self::FunctionArityError(_) => {
                "docs/functions.md gives the arguments of each function; quote an argument that holds spaces"
            }
            Self::WatcherNotFoundError(_) => "`txf --help` lists the built-in watchers",
            _ => return None,
        })
    }

    /// Kept name, but now returns borrowed data (no allocation).
    pub fn get_message(&self) -> &Cow<'static, str> {
        self.message()
    }

    /// Zero-allocation access to the inner message.
    pub fn message(&self) -> &Cow<'static, str> {
        match self {
            Self::InvalidExprError(x)
            | Self::InvalidUtf8Error(x)
            | Self::FileNotFound(x)
            | Self::IndexOutOfRange(x)
            | Self::InvalidIndex(x)
            | Self::InvalidOperands(x)
            | Self::TextParsingError(x)
            | Self::TokenNotFound(x)
            | Self::BytecodeNotFound(x)
            | Self::BytecodeParsingError(x)
            | Self::InvalidParameters(x)
            | Self::ValidationError(x)
            | Self::InvalidArgumentNumber(x)
            | Self::FileReadingError(x)
            | Self::FileWritingError(x)
            | Self::FileOpeningError(x)
            | Self::BytecodeParamParsingError(x)
            | Self::ZeroDivisionError(x)
            | Self::TokenArrayNotFound(x)
            | Self::BlockNotFound(x)
            | Self::VariableNotFound(x)
            | Self::NonMutableVariableError(x)
            | Self::TryIntoFailError(x)
            | Self::IncompatibleTypeError(x)
            | Self::BytecodeParamNotRecognized(x)
            | Self::WatcherNotFoundError(x)
            | Self::SerializationError(x)
            | Self::GenericError(x)
            | Self::NestedBlocksNotAllowedError(x)
            | Self::LimitExceededError(x)
            | Self::FunctionNotFound(x)
            | Self::FunctionArityError(x)
            | Self::RequiredContextError(x) => x,
        }
    }

    pub(crate) fn severity_color(&self) -> Color {
        match self {
            // "Hard" errors
            Self::InvalidExprError(_)
            | Self::InvalidUtf8Error(_)
            | Self::ZeroDivisionError(_)
            | Self::IncompatibleTypeError(_)
            | Self::InvalidOperands(_)
            | Self::ValidationError(_)
            | Self::InvalidParameters(_)
            | Self::InvalidArgumentNumber(_)
            | Self::BytecodeParsingError(_)
            | Self::BytecodeParamParsingError(_)
            | Self::WatcherNotFoundError(_)
            | Self::SerializationError(_)
            | Self::GenericError(_)
            | Self::NestedBlocksNotAllowedError(_)
            | Self::LimitExceededError(_)
            | Self::FunctionArityError(_)
            | Self::TextParsingError(_) => Color::Red,
            // "Missing things" / lookup failures
            Self::TryIntoFailError(_)
            | Self::FileNotFound(_)
            | Self::FileOpeningError(_)
            | Self::FileReadingError(_)
            | Self::FileWritingError(_)
            | Self::TokenNotFound(_)
            | Self::TokenArrayNotFound(_)
            | Self::BlockNotFound(_)
            | Self::VariableNotFound(_)
            | Self::NonMutableVariableError(_)
            | Self::BytecodeNotFound(_)
            | Self::RequiredContextError(_)
            | Self::FunctionNotFound(_)
            | Self::BytecodeParamNotRecognized(_) => Color::Yellow,

            // Index-ish
            Self::InvalidIndex(_) | Self::IndexOutOfRange(_) => Color::Magenta,
        }
    }
}
