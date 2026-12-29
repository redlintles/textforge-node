//! Validate a pipeline without running it.
//!
//! [`validate_text`], [`validate_file`] and `validate_bytecode` (feature
//! `bytecode`) read a pipeline, text or bytecode, and report **every** problem
//! they find in one [`ValidationReport`], instead of stopping at the first one
//! as loading does. Nothing is executed and no text is processed; joined
//! pipelines (`ppjn`) are loaded, as loading does, to check that they exist and
//! do not form a cycle. A registered pipeline (built with the builder, for
//! example) is checked with
//! [`TextForgeProcessor::validate_pipeline`](crate::api::processor::TextForgeProcessor::validate_pipeline).
//!
//! **Errors** are problems that make the pipeline fail to load, or make an
//! instruction fail whenever it runs, whatever the text:
//!
//! - lines that do not parse, unknown instructions, wrong parameters, broken
//!   structure (the errors of loading, each with its line);
//! - parameters written literally that the instruction rejects: an invalid
//!   regex (`raw "(" "x";`), a missing keyword;
//! - expressions with invalid syntax (`[[ 1 + ]]`) or that always fail
//!   (`[[ 1 / 0 ]]`, `[[ 2.5 ]]`), function calls to unknown functions;
//! - a variable read (`{{name}}`, `[[ name ]]`, `mutv name`) that no
//!   instruction of the pipeline ever defines, or that it defines only after
//!   the read; a block (`cblk`) or replacement map (`rmape`) never defined, or
//!   defined after it is used (inside a block, which runs when it is called,
//!   order is not checked);
//! - a `val` defined again, or a name defined after `val` made it immutable;
//!   a `val` inside an `iter` that repeats (it fails on the second turn);
//! - `mutv` of a name defined with `val`.
//!
//! **Warnings** are likely mistakes that do not always fail:
//!
//! - instructions after a top-level `end`, which never run;
//! - an empty pipeline.
//!
//! When some instruction defines a variable whose name is itself computed
//! (`var {{prefix}}_x = 1`), a name that is never defined literally is only a
//! warning, since the computed name may be it.
//!
//! ```
//! use textforge::api::validation::{validate_text, Severity};
//!
//! let report = validate_text("var n = 1;\nraw '(' 'x';\nate '{{m}}';\n", None);
//! assert!(!report.is_valid());
//! let lines: Vec<_> = report.errors().map(|d| d.line).collect();
//! assert_eq!(lines, [Some(2), Some(3)]);
//!
//! let report = validate_text("var n = 1;\nate ' [[ n + 1 ]]';\n", None);
//! assert!(report.is_valid());
//! assert_eq!(report.instructions, 2);
//! ```
use std::{
    collections::HashSet,
    fmt::{self, Display},
    path::{Path, PathBuf},
};

use crate::{
    context::builtins::Builtin,
    errors::{TextForgeError, TextForgeErrorCode},
    eval::{
        expr::has_markers,
        template::{CompiledExpr, Template},
    },
    parser::{params::TextForgeParamTypes, resolve_var::TokenWrapper, resolve_var::ValType},
};

/// How serious a [`Diagnostic`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Severity {
    /// The pipeline fails to load, or the instruction fails whenever it runs.
    Error,
    /// A likely mistake that does not always fail.
    Warning,
}

impl Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        })
    }
}

/// One problem found by validation.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Diagnostic {
    /// Error or warning.
    pub severity: Severity,
    /// The line of the text pipeline (counting from 1, as editors do), when
    /// the pipeline is text.
    pub line: Option<usize>,
    /// The index of the top-level instruction (counting from 0), when the
    /// problem belongs to one.
    pub instruction: Option<usize>,
    /// What is wrong: the code and message the error would have, or for a
    /// warning the code of the error it can lead to.
    pub error: TextForgeError,
}

impl Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.line, self.instruction) {
            (Some(line), _) => write!(f, "line {line}: ")?,
            (None, Some(index)) => write!(f, "instruction {index}: ")?,
            (None, None) => {}
        }
        write!(
            f,
            "{}[{}] {}: {}",
            self.severity,
            self.error.error_code.get_error_code(),
            self.error.error_code.name(),
            self.error.error_code.message()
        )?;
        if !self.error.instruction.is_empty() {
            write!(f, " (in: {})", self.error.instruction)?;
        }
        Ok(())
    }
}

/// Everything validation found, in the order of the pipeline.
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct ValidationReport {
    /// The problems, errors and warnings, ordered by line or instruction.
    pub diagnostics: Vec<Diagnostic>,
    /// How many top-level instructions were read (lines that did not parse
    /// are not counted).
    pub instructions: usize,
}

impl ValidationReport {
    /// Whether the pipeline has no error (warnings allowed).
    pub fn is_valid(&self) -> bool {
        self.errors().next().is_none()
    }

    /// The errors.
    pub fn errors(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
    }

    /// The warnings.
    pub fn warnings(&self) -> impl Iterator<Item = &Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Warning)
    }
}

/// One instruction read, with where it came from.
struct Located {
    token: TokenWrapper,
    line: Option<usize>,
    /// The line as written, for text pipelines.
    written: Option<String>,
}

/// Validate a text pipeline held in `source` (the content of a `.textforge`
/// file). Joined pipelines (`ppjn`) are looked for relative to `base_dir`, or
/// to the working directory when it is `None`, as for pipelines built in code.
pub fn validate_text(source: &str, base_dir: Option<&Path>) -> ValidationReport {
    let base = base_dir.unwrap_or(Path::new("."));
    text_report(source, base, &[], None)
}

/// Validate the pipeline file at `path`, text or bytecode: a file that starts
/// with the bytecode magic number is bytecode, anything else is text.
/// Joined pipelines are looked for relative to the file's directory.
///
/// # Errors
///
/// Only when the file cannot be read; problems of the pipeline are in the
/// report.
pub fn validate_file(path: &Path) -> Result<ValidationReport, TextForgeError> {
    let bytes = std::fs::read(path).map_err(|error| {
        TextForgeError::new(
            TextForgeErrorCode::FileReadingError(
                format!(
                    "cannot read the pipeline file `{}`: {error}",
                    path.display()
                )
                .into(),
            ),
            "validation",
            path.display().to_string(),
        )
    })?;
    if bytes.starts_with(&crate::parser::joins::BYTECODE_MAGIC) {
        #[cfg(feature = "bytecode")]
        return Ok(validate_bytecode(&bytes));
        #[cfg(not(feature = "bytecode"))]
        return Ok(single_error(TextForgeError::new(
            TextForgeErrorCode::BytecodeParsingError(
                "this is a bytecode pipeline; validating it needs the `bytecode` feature".into(),
            ),
            "validation",
            path.display().to_string(),
        )));
    }
    let text = String::from_utf8(bytes).map_err(|error| {
        TextForgeError::new(
            TextForgeErrorCode::InvalidUtf8Error(
                format!("the pipeline file `{}` is not valid UTF-8", path.display()).into(),
            ),
            "validation",
            path.display().to_string(),
        )
        .with_cause(error)
    })?;
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let base = canonical
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    Ok(text_report(
        &text,
        &base,
        std::slice::from_ref(&canonical),
        Some(&path.display().to_string()),
    ))
}

/// Validate a bytecode pipeline (the content of a `.textforgebc` file). Every
/// instruction is decoded on its own, so one that cannot be decoded does not
/// hide the problems of the others.
#[cfg(feature = "bytecode")]
pub fn validate_bytecode(bytes: &[u8]) -> ValidationReport {
    let records = match crate::bytecode::reader::read_bytecode_records(bytes) {
        Ok(records) => records,
        Err(error) => return single_error(error),
    };
    let mut report = ValidationReport::default();
    let mut read = Vec::new();
    for (index, record) in records.into_iter().enumerate() {
        match record {
            Ok(token) => read.push((
                index,
                Located {
                    token,
                    line: None,
                    written: None,
                },
            )),
            Err(error) => report.diagnostics.push(Diagnostic {
                severity: Severity::Error,
                line: None,
                instruction: Some(index),
                error,
            }),
        }
    }
    report.instructions = read.len();
    analyze(&read, &mut report);
    sort(&mut report);
    report
}

/// Validate instructions already read (a registered pipeline).
pub(crate) fn validate_tokens(tokens: &[TokenWrapper]) -> ValidationReport {
    let mut report = ValidationReport {
        instructions: tokens.len(),
        ..ValidationReport::default()
    };
    let read: Vec<(usize, Located)> = tokens
        .iter()
        .enumerate()
        .map(|(index, token)| {
            (
                index,
                Located {
                    token: token.without_preparation(),
                    line: None,
                    written: None,
                },
            )
        })
        .collect();
    analyze(&read, &mut report);
    sort(&mut report);
    report
}

fn single_error(error: TextForgeError) -> ValidationReport {
    ValidationReport {
        diagnostics: vec![Diagnostic {
            severity: Severity::Error,
            line: None,
            instruction: None,
            error,
        }],
        instructions: 0,
    }
}

fn text_report(
    source: &str,
    base: &Path,
    chain: &[PathBuf],
    file: Option<&str>,
) -> ValidationReport {
    let mut report = ValidationReport::default();
    let mut read = Vec::new();
    for (number, raw) in source.lines().enumerate() {
        let line = number + 1;
        let raw = if number == 0 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        if crate::text::reader::is_blank_or_comment(raw.trim()) {
            continue;
        }
        let index = read.len();
        let parsed = crate::text::reader::read_from_text(raw).and_then(|mut token| {
            // Joined pipelines load now, as when the file is loaded.
            crate::parser::joins::link(std::slice::from_mut(&mut token), base, chain)?;
            Ok(token)
        });
        match parsed {
            Ok(mut token) => {
                if let Some(file) = file {
                    token.set_source(file, line);
                }
                read.push((
                    index,
                    Located {
                        token,
                        line: Some(line),
                        written: Some(raw.trim().to_owned()),
                    },
                ));
            }
            Err(mut error) => {
                if error.instruction.is_empty() {
                    error.instruction = raw.trim().to_owned().into();
                }
                report.diagnostics.push(Diagnostic {
                    severity: Severity::Error,
                    line: Some(line),
                    instruction: None,
                    error,
                });
            }
        }
    }
    report.instructions = read.len();
    analyze(&read, &mut report);
    sort(&mut report);
    report
}

fn sort(report: &mut ValidationReport) {
    // Stable: problems of one line keep the order they were found in.
    report.diagnostics.sort_by_key(|diagnostic| {
        (
            diagnostic.line.unwrap_or(usize::MAX),
            diagnostic.instruction.unwrap_or(usize::MAX),
        )
    });
}

// ---------------------------------------------------------------------------
// Analysis
// ---------------------------------------------------------------------------

/// Names the whole pipeline defines anywhere (first pass).
#[derive(Default)]
struct Facts {
    variables: HashSet<String>,
    blocks: HashSet<String>,
    maps: HashSet<String>,
    /// Some definition computes its name (`var {{x}} = 1`).
    computed_names: bool,
}

/// What is defined so far, in the order of the pipeline (second pass).
#[derive(Default)]
struct Scope {
    variables: HashSet<String>,
    immutable: HashSet<String>,
    blocks: HashSet<String>,
    maps: HashSet<String>,
}

/// Where the walk is inside the pipeline.
#[derive(Clone, Copy, Default)]
struct Place {
    /// Inside the instructions of a block (`blk … assoc`): they run when the
    /// block is called, so order is not checked there.
    in_block: bool,
    /// Inside `iter`: the number of turns when it is written literally
    /// (`Some(0)` for an expression), or `None` outside any `iter`.
    iteration: Option<usize>,
    /// Nested inside another instruction.
    nested: bool,
}

/// The literal text of parameter `index`, when it is plain text.
fn literal_name(token: &TokenWrapper, index: usize) -> Option<&str> {
    match token.get_params().get(index) {
        Some(ValType::Literal(TextForgeParamTypes::String(text))) if !has_markers(text) => {
            Some(text)
        }
        _ => None,
    }
}

/// The index of the parameter that names what the instruction defines or
/// uses (a variable, a block, a map), if it has one.
fn name_parameter(instruction: &str) -> Option<usize> {
    match instruction {
        "var" | "val" | "mutv" | "blk" | "cblk" | "rmapd" | "rmape" => Some(0),
        "eval" => Some(1),
        _ => None,
    }
}

fn collect(token: &TokenWrapper, facts: &mut Facts) {
    let instruction = token.get_string_repr();
    if let Some(index) = name_parameter(instruction) {
        match (instruction, literal_name(token, index)) {
            ("var" | "val" | "eval", Some(name)) => {
                facts.variables.insert(name.to_owned());
            }
            ("blk", Some(name)) => {
                facts.blocks.insert(name.to_owned());
            }
            ("rmapd", Some(name)) => {
                facts.maps.insert(name.to_owned());
            }
            ("var" | "val" | "eval" | "blk" | "rmapd", None) => facts.computed_names = true,
            _ => {}
        }
    }
    for parameter in token.get_params() {
        if let ValType::Literal(TextForgeParamTypes::Token(child)) = parameter {
            collect(child, facts);
        }
    }
}

struct Analysis<'a> {
    facts: Facts,
    scope: Scope,
    report: &'a mut ValidationReport,
    line: Option<usize>,
    index: usize,
    /// The top-level instruction as written, when known.
    written: Option<String>,
}

impl Analysis<'_> {
    fn push(&mut self, severity: Severity, error: TextForgeError) {
        self.report.diagnostics.push(Diagnostic {
            severity,
            line: self.line,
            instruction: Some(self.index),
            error,
        });
    }

    /// Name the instruction in `error`: the line as written for text
    /// pipelines (in place of the reporting stage, such as `expression`),
    /// otherwise the instruction rebuilt from its parameters, when the error
    /// names none.
    fn located(&self, mut error: TextForgeError, token: &TokenWrapper) -> TextForgeError {
        if let Some(written) = &self.written {
            error.instruction = written.clone().into();
            return error;
        }
        if error.instruction.is_empty() {
            let written = token
                .to_text_line_unresolved()
                .map(|line| line.trim().to_owned())
                .unwrap_or_else(|_| token.get_string_repr().to_owned());
            error.instruction = written.into();
        }
        error
    }

    fn walk(&mut self, token: &TokenWrapper, place: Place) {
        let instruction = token.get_string_repr();
        if let Some(error) = token.literal_param_error() {
            let error = self.located(error, token);
            self.push(Severity::Error, error);
        }
        let name_index = name_parameter(instruction);

        // Reads: templates in parameters, variable references, the
        // expression of `eval`.
        for (position, parameter) in token.get_params().iter().enumerate() {
            match parameter {
                ValType::VarRef(name) => self.read(name, token, place),
                ValType::Literal(TextForgeParamTypes::String(text)) => {
                    if instruction == "eval" && position == 0 && !text.contains("{{") {
                        let expression = CompiledExpr::new(text);
                        self.expression(|out| expression.problems(out), token);
                        let mut names = Vec::new();
                        expression.variables(&mut names);
                        for name in names {
                            self.read(&name, token, place);
                        }
                        continue;
                    }
                    if Some(position) == name_index && !has_markers(text) {
                        continue;
                    }
                    if let Some(template) = Template::parse(text) {
                        self.expression(|out| template.problems(out), token);
                        let mut names = Vec::new();
                        template.variables(&mut names);
                        for name in names {
                            self.read(&name, token, place);
                        }
                    }
                }
                _ => {}
            }
        }

        // What the instruction defines or uses by name.
        let name = name_index.and_then(|index| literal_name(token, index));
        match (instruction, name) {
            ("var" | "eval", Some(name)) => {
                self.redefinition(name, token);
                self.scope.variables.insert(name.to_owned());
            }
            ("val", Some(name)) => {
                self.redefinition(name, token);
                if let Some(turns) = place.iteration
                    && turns != 1
                {
                    let message = if turns == 0 {
                        format!(
                            "`val {name}` inside `iter` fails from the second turn on: a `val` cannot be defined again; use `var`"
                        )
                    } else {
                        format!(
                            "`val {name}` inside `iter {turns}` fails on the second turn: a `val` cannot be defined again; use `var`"
                        )
                    };
                    let severity = if turns == 0 {
                        Severity::Warning
                    } else {
                        Severity::Error
                    };
                    let error = self.located(
                        TextForgeError::new(
                            TextForgeErrorCode::NonMutableVariableError(message.into()),
                            "",
                            name.to_owned(),
                        ),
                        token,
                    );
                    self.push(severity, error);
                }
                self.scope.variables.insert(name.to_owned());
                self.scope.immutable.insert(name.to_owned());
            }
            ("mutv", Some(name)) => {
                if self.scope.immutable.contains(name) {
                    let error = self.located(
                        TextForgeError::new(
                            TextForgeErrorCode::NonMutableVariableError(
                                format!("`{name}` was defined with `val` and cannot change; define it with `var`").into(),
                            ),
                            "",
                            name.to_owned(),
                        ),
                        token,
                    );
                    self.push(Severity::Error, error);
                } else {
                    self.read(name, token, place);
                }
            }
            ("blk", Some(name)) => {
                self.scope.blocks.insert(name.to_owned());
            }
            ("rmapd", Some(name)) => {
                self.scope.maps.insert(name.to_owned());
            }
            ("cblk", Some(name)) => self.used(name, "block", "blk", token, place),
            ("rmape", Some(name)) => self.used(name, "replacement map", "rmapd", token, place),
            _ => {}
        }

        // Nested instructions.
        for parameter in token.get_params() {
            if let ValType::Literal(TextForgeParamTypes::Token(child)) = parameter {
                let mut inner = place;
                inner.nested = true;
                if instruction == "blk" {
                    inner.in_block = true;
                }
                if instruction == "iter" {
                    let turns = match token.get_params().first() {
                        Some(ValType::Literal(TextForgeParamTypes::Usize(turns))) => *turns,
                        _ => 0,
                    };
                    // Turns of the innermost body; 0 when unknown. Nested
                    // loops repeat their body when either repeats.
                    inner.iteration = Some(match place.iteration {
                        None | Some(1) => turns,
                        Some(outer) if turns == 1 => outer,
                        Some(0) => 0,
                        Some(_) if turns == 0 => 0,
                        Some(outer) => outer.saturating_mul(turns),
                    });
                }
                self.walk(child, inner);
            }
        }
    }

    fn expression(
        &mut self,
        problems: impl FnOnce(&mut Vec<TextForgeError>),
        token: &TokenWrapper,
    ) {
        let mut found = Vec::new();
        problems(&mut found);
        for error in found {
            let error = self.located(error, token);
            self.push(Severity::Error, error);
        }
    }

    /// A definition of `name` after `val` made it immutable fails.
    fn redefinition(&mut self, name: &str, token: &TokenWrapper) {
        if self.scope.immutable.contains(name) {
            let error = self.located(
                TextForgeError::new(
                    TextForgeErrorCode::NonMutableVariableError(
                        format!("`{name}` was defined with `val` and cannot be defined again")
                            .into(),
                    ),
                    "",
                    name.to_owned(),
                ),
                token,
            );
            self.push(Severity::Error, error);
        }
    }

    fn read(&mut self, name: &str, token: &TokenWrapper, place: Place) {
        if Builtin::from_name(name).is_some()
            || (name == "__COUNTER__" && place.iteration.is_some())
            || self.scope.variables.contains(name)
        {
            return;
        }
        let (severity, message) = if self.facts.variables.contains(name) {
            if place.in_block {
                return;
            }
            (
                Severity::Error,
                format!(
                    "the variable `{name}` is read before the instruction that defines it; move the definition above this line"
                ),
            )
        } else if self.facts.computed_names {
            (
                Severity::Warning,
                format!(
                    "no instruction defines the variable `{name}` by name; this fails unless a computed name defines it"
                ),
            )
        } else if name == "__COUNTER__" {
            (
                Severity::Error,
                "`__COUNTER__` only exists inside `iter`".to_owned(),
            )
        } else {
            (
                Severity::Error,
                format!(
                    "no instruction of the pipeline defines the variable `{name}`; reading it fails"
                ),
            )
        };
        let error = self.located(
            TextForgeError::new(
                TextForgeErrorCode::VariableNotFound(message.into()),
                "",
                name.to_owned(),
            ),
            token,
        );
        self.push(severity, error);
    }

    fn used(&mut self, name: &str, kind: &str, definer: &str, token: &TokenWrapper, place: Place) {
        let (defined_here, defined_anywhere) = match definer {
            "blk" => (
                self.scope.blocks.contains(name),
                self.facts.blocks.contains(name),
            ),
            _ => (
                self.scope.maps.contains(name),
                self.facts.maps.contains(name),
            ),
        };
        if defined_here || (defined_anywhere && place.in_block) {
            return;
        }
        let code = |message: String| match definer {
            "blk" => TextForgeErrorCode::BlockNotFound(message.into()),
            _ => TextForgeErrorCode::InvalidParameters(message.into()),
        };
        let (severity, error) = if defined_anywhere {
            (
                Severity::Error,
                code(format!(
                    "the {kind} `{name}` is used before `{definer} {name}` defines it; move the definition above this line"
                )),
            )
        } else if self.facts.computed_names {
            (
                Severity::Warning,
                code(format!(
                    "no `{definer}` defines the {kind} `{name}` by name"
                )),
            )
        } else {
            (
                Severity::Error,
                code(format!(
                    "no `{definer}` of the pipeline defines the {kind} `{name}`"
                )),
            )
        };
        let error = self.located(TextForgeError::new(error, "", name.to_owned()), token);
        self.push(severity, error);
    }
}

fn analyze(read: &[(usize, Located)], report: &mut ValidationReport) {
    let mut facts = Facts::default();
    for (_, located) in read {
        collect(&located.token, &mut facts);
    }
    if read.is_empty() && report.diagnostics.is_empty() {
        report.diagnostics.push(Diagnostic {
            severity: Severity::Warning,
            line: None,
            instruction: None,
            error: TextForgeError::new(
                TextForgeErrorCode::ValidationError(
                    "the pipeline has no instructions: it returns the text unchanged".into(),
                ),
                "",
                "",
            ),
        });
    }
    let mut analysis = Analysis {
        facts,
        scope: Scope::default(),
        report,
        line: None,
        index: 0,
        written: None,
    };
    let mut ended = false;
    for (index, located) in read {
        analysis.line = located.line;
        analysis.index = *index;
        analysis.written = located.written.clone();
        if ended {
            let error = analysis.located(
                TextForgeError::new(
                    TextForgeErrorCode::ValidationError(
                        "this instruction and the ones after it never run: an `end` before them stops the pipeline".into(),
                    ),
                    "",
                    "",
                ),
                &located.token,
            );
            analysis.push(Severity::Warning, error);
            break;
        }
        analysis.walk(&located.token, Place::default());
        if located.token.get_string_repr() == "end" {
            ended = true;
        }
    }
}

#[cfg(test)]
mod tests;
