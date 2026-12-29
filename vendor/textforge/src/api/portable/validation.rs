//! Pipeline validation for language adapters: the portable form of
//! [`crate::api::validation`].
use super::{BindingError, ErrorStage, FilePath, PortableProcessor, processor::persistence};
use crate::api::validation::{self, Severity, ValidationReport};

/// One problem found by validation, as owned data (see
/// [`crate::api::validation::Diagnostic`]).
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PortableDiagnostic {
    /// Error or warning.
    pub severity: Severity,
    /// Line of the text pipeline, counting from 1.
    pub line: Option<u64>,
    /// Index of the top-level instruction, counting from 0.
    pub instruction: Option<u64>,
    /// Code, message, instruction and the rest, as for any error (stage
    /// `Validation`).
    pub error: BindingError,
}

/// Everything validation found (see [`ValidationReport`]).
///
/// ```
/// use textforge::api::portable::PortableProcessor;
///
/// let report = PortableProcessor::validate_text("tua;\nate '{{missing}}';\n", None);
/// assert!(!report.valid);
/// assert_eq!(report.diagnostics[0].line, Some(2));
/// assert_eq!(report.diagnostics[0].error.details.kind, "VariableNotFound");
/// ```
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct PortableValidation {
    /// Whether there is no error (warnings allowed).
    pub valid: bool,
    /// Top-level instructions read.
    pub instructions: u64,
    /// Errors and warnings, in the order of the pipeline.
    pub diagnostics: Vec<PortableDiagnostic>,
}

impl From<ValidationReport> for PortableValidation {
    fn from(report: ValidationReport) -> Self {
        let as_u64 = |value: usize| u64::try_from(value).unwrap_or(u64::MAX);
        PortableValidation {
            valid: report.is_valid(),
            instructions: as_u64(report.instructions),
            diagnostics: report
                .diagnostics
                .into_iter()
                .map(|diagnostic| PortableDiagnostic {
                    severity: diagnostic.severity,
                    line: diagnostic.line.map(as_u64),
                    instruction: diagnostic.instruction.map(as_u64),
                    error: BindingError::from_core(ErrorStage::Validation, diagnostic.error),
                })
                .collect(),
        }
    }
}

impl PortableProcessor {
    /// Validates a text pipeline (the content of a `.textforge` file) without
    /// running it; joined pipelines are looked for relative to `base_dir`, or
    /// to the working directory.
    pub fn validate_text(source: &str, base_dir: Option<&FilePath>) -> PortableValidation {
        validation::validate_text(source, base_dir.map(FilePath::as_path)).into()
    }

    /// Validates the pipeline file at `path`, text or bytecode (told apart by
    /// its first bytes). The error is a file that cannot be read.
    pub fn validate_file(path: &FilePath) -> Result<PortableValidation, BindingError> {
        validation::validate_file(path.as_path())
            .map(Into::into)
            .map_err(persistence)
    }

    /// Validates a bytecode pipeline (the content of a `.textforgebc` file).
    #[cfg(feature = "bytecode")]
    pub fn validate_bytecode(bytes: &[u8]) -> PortableValidation {
        validation::validate_bytecode(bytes).into()
    }

    /// Validates registered pipeline `id` without running it.
    pub fn validate_pipeline(&self, id: &str) -> Result<PortableValidation, BindingError> {
        self.core
            .validate_pipeline(id)
            .map(Into::into)
            .map_err(super::processor::execution)
    }
}
