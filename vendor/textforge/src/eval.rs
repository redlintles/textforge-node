//! The value language of parameters: variables and blocks in `{{ }}`,
//! expressions in `[[ ]]` and function calls in `<< >>`. Support code for the
//! engine; not part of the documented API.
#[doc(hidden)]
pub mod expr;
pub(crate) mod functions;
pub(crate) mod template;
