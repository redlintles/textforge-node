//! Helpers: support code for the engine and for custom instructions. Errors
//! are in [`crate::errors`].
#[doc(hidden)]
pub mod apply;
/// Old path of [`crate::cli`], kept so existing code still compiles; it
/// will be removed in 1.0.
#[cfg(feature = "cli")]
pub use crate::cli;
/// Old path of [`crate::errors`], kept so existing code still compiles; it
/// will be removed in 1.0.
pub use crate::errors;

/// Old path of [`crate::eval::expr`], kept so existing code still compiles.
#[doc(hidden)]
pub use crate::eval::expr;
#[doc(hidden)]
pub mod regexes;
#[doc(hidden)]
pub mod transforms;
#[doc(hidden)]
pub mod validations;

#[cfg(feature = "test_access")]
#[doc(hidden)]
pub mod test_helpers;

pub(crate) mod lines;

pub(crate) mod allocation;
pub(crate) mod sections;
