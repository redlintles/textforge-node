//! Pipeline validation and the catalog of text functions (core 0.5.0).
//! TypeScript exposes these as static methods of `Processor`.
use crate::paths::FilePath;
use crate::processor::ErrorData;
use crate::*;
/// One problem validation found; `line` counts from 1, `instruction` from 0.
///
/// ```
/// use textforge::api::portable::PortableProcessor;
/// let report = PortableProcessor::validate_text("ate '{{missing}}';", None);
/// assert_eq!(report.diagnostics[0].line, Some(1));
/// assert_eq!(report.diagnostics[0].instruction, Some(0));
/// ```
#[napi(object, use_nullable = true)]
pub struct NativeDiagnostic {
    pub severity: String,
    pub line: Option<i64>,
    pub instruction: Option<i64>,
    pub error: ErrorData,
}
/// Everything validation found, in the order of the pipeline.
///
/// ```
/// use textforge::api::portable::PortableProcessor;
/// let report = PortableProcessor::validate_text("tua;", None);
/// assert!(report.valid);
/// assert_eq!(report.instructions, 1);
/// ```
#[napi(object)]
pub struct NativeValidation {
    pub valid: bool,
    pub instructions: i64,
    pub diagnostics: Vec<NativeDiagnostic>,
}
/// JavaScript numbers hold integers up to 2^53 - 1 exactly; no pipeline that fits in
/// memory has more lines, but fail instead of rounding.
fn position(value: u64) -> Result<i64> {
    const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;
    i64::try_from(value)
        .ok()
        .filter(|value| *value <= MAX_SAFE_INTEGER)
        .ok_or_else(|| napi::Error::from_reason("position exceeds Number.MAX_SAFE_INTEGER"))
}
impl TryFrom<p::PortableValidation> for NativeValidation {
    type Error = napi::Error;
    fn try_from(report: p::PortableValidation) -> Result<Self> {
        Ok(Self {
            valid: report.valid,
            instructions: position(report.instructions)?,
            diagnostics: report
                .diagnostics
                .into_iter()
                .map(|diagnostic| {
                    Ok(NativeDiagnostic {
                        severity: diagnostic.severity.to_string(),
                        line: diagnostic.line.map(position).transpose()?,
                        instruction: diagnostic.instruction.map(position).transpose()?,
                        error: diagnostic.error.into(),
                    })
                })
                .collect::<Result<_>>()?,
        })
    }
}
/// JavaScript: `Processor.validateText('tua;')`.
#[napi]
pub fn validate_text(source: String, base_dir: Option<&FilePath>) -> Result<NativeValidation> {
    p::PortableProcessor::validate_text(&source, base_dir.map(|path| &path.inner)).try_into()
}
/// JavaScript: `Processor.validateFile('pipeline.textforge')`.
#[napi]
pub fn validate_file(env: Env, path: &FilePath) -> Result<NativeValidation> {
    p::PortableProcessor::validate_file(&path.inner)
        .map_err(|e| error(env, e))?
        .try_into()
}
/// JavaScript: `Processor.validateBytecode(readFileSync('pipeline.textforgebc'))`.
#[napi]
pub fn validate_bytecode(bytes: Buffer) -> Result<NativeValidation> {
    p::PortableProcessor::validate_bytecode(&bytes).try_into()
}
/// JavaScript: `Processor.functionNames()`.
#[napi]
pub fn function_names() -> Vec<String> {
    p::PortableProcessor::function_names()
}
/// JavaScript: `Processor.functionSignature('getck')`.
#[napi]
pub fn function_signature(name: String) -> Option<String> {
    p::PortableProcessor::function_signature(&name)
}
