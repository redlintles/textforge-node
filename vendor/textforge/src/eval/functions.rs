//! Functions: `<<name arguments>>` in a parameter or inside `[[ ]]`.
//!
//! A call is replaced by what the function returns about the text the running
//! instruction receives (inside `on*`, the section): an integer, a text or a
//! boolean. The registry is [`FUNCTIONS`]; [`GlobalFunctions`] in the static
//! context is the handle the engine looks names up through. Pipelines, text or
//! bytecode, store only the call as written: the function runs when the
//! pipeline runs, and an unknown name or a wrong number of arguments is an
//! error when the pipeline is loaded. See `docs/functions.md`.
//!
//! ```
//! use textforge::api::TextForgeBuilderMethods;
//! use textforge::api::processor::{TextForgeProcessor, TextForgeProcessorMethods};
//!
//! let mut processor = TextForgeProcessor::new();
//! let id = processor
//!     .create_pipeline()
//!     .add_to_end(" (<<count \"a\">> a, [[ <<count \"a\">> + 1 ]] with one more)")?
//!     .build()?;
//! assert_eq!(processor.process_all(&id, "banana")?, "banana (3 a, 4 with one more)");
//! # Ok::<(), textforge::errors::TextForgeError>(())
//! ```
//!
//! [`GlobalFunctions`]: crate::context::static_context::GlobalFunctions
use std::{collections::HashSet, sync::Arc};

use evalexpr::Value;
use regex::Regex;

use crate::{
    context::builtins::VarReader,
    errors::{TextForgeError, TextForgeErrorCode, input_excerpt, plural},
    eval::template::Template,
    utils::{
        lines::lines,
        sections::{char_section, line_section},
    },
};

/// What an argument holds. Literal arguments are converted when the call is
/// compiled (a pattern is compiled once); arguments that read variables or
/// call functions are converted each time the call runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArgKind {
    /// A regular expression.
    Pattern,
    /// A regular expression that must match at the start of the text.
    StartPattern,
    /// A regular expression that must match at the end of the text.
    EndPattern,
    /// A non-negative integer: an index or an occurrence number.
    Index,
    /// A capture group: its number or its name.
    Group,
}

/// A converted argument.
#[derive(Clone, Debug)]
enum Arg {
    Regex(Arc<Regex>),
    Index(usize),
    Name(String),
}

type Run = fn(&[Arg], &str) -> Result<Value, TextForgeError>;

/// One function of the registry.
pub(crate) struct FunctionSpec {
    name: &'static str,
    args: &'static [ArgKind],
    /// Arguments that must be given; the rest of `args` are optional.
    required: usize,
    /// How the call is written, for messages and documentation.
    signature: &'static str,
    run: Run,
}

impl FunctionSpec {
    /// The name the function is called by.
    pub(crate) fn name(&self) -> &'static str {
        self.name
    }

    /// How a call is written (`getck <start> <end>`).
    pub(crate) fn signature(&self) -> &'static str {
        self.signature
    }
}

use ArgKind::{EndPattern, Group, Index, Pattern, StartPattern};

/// Every function, in the order `docs/functions.md` lists them.
pub(crate) static FUNCTIONS: &[FunctionSpec] = &[
    // Extraction: texts.
    FunctionSpec {
        name: "getck",
        args: &[Index, Index],
        required: 2,
        signature: "getck <start> <end>",
        run: getck,
    },
    FunctionSpec {
        name: "getln",
        args: &[Index],
        required: 1,
        signature: "getln <line>",
        run: getln,
    },
    FunctionSpec {
        name: "getlni",
        args: &[Index, Index],
        required: 2,
        signature: "getlni <start> <end>",
        run: getlni,
    },
    FunctionSpec {
        name: "getpt",
        args: &[Pattern, Index],
        required: 1,
        signature: "getpt <pattern> [occurrence]",
        run: getpt,
    },
    FunctionSpec {
        name: "getgp",
        args: &[Pattern, Group, Index],
        required: 2,
        signature: "getgp <pattern> <group> [occurrence]",
        run: getgp,
    },
    // Search: integers.
    FunctionSpec {
        name: "count",
        args: &[Pattern],
        required: 1,
        signature: "count <pattern>",
        run: count,
    },
    FunctionSpec {
        name: "findpt",
        args: &[Pattern],
        required: 1,
        signature: "findpt <pattern>",
        run: findpt,
    },
    FunctionSpec {
        name: "rfindpt",
        args: &[Pattern],
        required: 1,
        signature: "rfindpt <pattern>",
        run: rfindpt,
    },
    FunctionSpec {
        name: "findln",
        args: &[Pattern],
        required: 1,
        signature: "findln <pattern>",
        run: findln,
    },
    FunctionSpec {
        name: "countln",
        args: &[Pattern],
        required: 1,
        signature: "countln <pattern>",
        run: countln,
    },
    // Measures: integers.
    FunctionSpec {
        name: "words",
        args: &[],
        required: 0,
        signature: "words",
        run: words,
    },
    FunctionSpec {
        name: "bytes",
        args: &[],
        required: 0,
        signature: "bytes",
        run: bytes,
    },
    FunctionSpec {
        name: "chars",
        args: &[],
        required: 0,
        signature: "chars",
        run: chars,
    },
    FunctionSpec {
        name: "lines",
        args: &[],
        required: 0,
        signature: "lines",
        run: line_count,
    },
    FunctionSpec {
        name: "maxlnlen",
        args: &[],
        required: 0,
        signature: "maxlnlen",
        run: maxlnlen,
    },
    FunctionSpec {
        name: "uniqln",
        args: &[],
        required: 0,
        signature: "uniqln",
        run: uniqln,
    },
    // Predicates: booleans.
    FunctionSpec {
        name: "has",
        args: &[Pattern],
        required: 1,
        signature: "has <pattern>",
        run: has,
    },
    FunctionSpec {
        name: "startswith",
        args: &[StartPattern],
        required: 1,
        signature: "startswith <pattern>",
        run: has,
    },
    FunctionSpec {
        name: "endswith",
        args: &[EndPattern],
        required: 1,
        signature: "endswith <pattern>",
        run: has,
    },
    FunctionSpec {
        name: "isempty",
        args: &[],
        required: 0,
        signature: "isempty",
        run: isempty,
    },
];

/// The function called `name`.
pub(crate) fn find(name: &str) -> Option<&'static FunctionSpec> {
    FUNCTIONS.iter().find(|function| function.name == name)
}

// ---------------------------------------------------------------------------
// The functions
// ---------------------------------------------------------------------------

fn int(value: usize) -> Result<Value, TextForgeError> {
    i64::try_from(value).map(Value::Int).map_err(|_| {
        TextForgeError::new(
            TextForgeErrorCode::InvalidOperands(
                format!("{value} is too large for an integer").into(),
            ),
            "",
            "",
        )
    })
}

fn regex(args: &[Arg], index: usize) -> &Regex {
    match args.get(index) {
        Some(Arg::Regex(pattern)) => pattern,
        // `compile` converts every pattern argument before a function runs.
        _ => &crate::utils::regexes::EMPTY_RE,
    }
}

fn index(args: &[Arg], position: usize) -> usize {
    match args.get(position) {
        Some(Arg::Index(value)) => *value,
        _ => 0,
    }
}

/// What a search returns when the pattern has no such match: the boolean
/// `false`, so `<<findpt "x">>` can be tested with `[[ ... == false ]]`
/// instead of failing. A `false` where an integer is needed (`onln
/// <<findln "x">>`) is an `IncompatibleTypeError`.
const NOT_FOUND: Value = Value::Boolean(false);

fn getck(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    let range = char_section(text, index(args, 0), index(args, 1), "getck")?;
    Ok(Value::String(text[range].to_owned()))
}

fn getln(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    let line = index(args, 0);
    let range = line_section(text, line, line, "getln")?;
    Ok(Value::String(text[range].to_owned()))
}

fn getlni(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    let range = line_section(text, index(args, 0), index(args, 1), "getlni")?;
    Ok(Value::String(text[range].to_owned()))
}

fn getpt(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    Ok(match regex(args, 0).find_iter(text).nth(index(args, 1)) {
        Some(found) => Value::String(found.as_str().to_owned()),
        None => NOT_FOUND,
    })
}

fn getgp(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    let pattern = regex(args, 0);
    let occurrence = index(args, 2);
    let group_error = |message: String| {
        TextForgeError::new(
            TextForgeErrorCode::InvalidParameters(message.into()),
            "getgp",
            input_excerpt(text),
        )
    };
    // The group must exist in the pattern, whatever the text.
    let exists = match args.get(1) {
        Some(Arg::Index(number)) => *number < pattern.captures_len(),
        Some(Arg::Name(name)) => pattern.capture_names().flatten().any(|group| group == name),
        _ => false,
    };
    let group = match args.get(1) {
        Some(Arg::Index(number)) => number.to_string(),
        Some(Arg::Name(name)) => name.clone(),
        _ => String::new(),
    };
    if !exists {
        return Err(group_error(format!(
            "`getgp`: the pattern `{}` has no group `{group}` (groups are numbered from 1; 0 is the whole match)",
            pattern.as_str()
        )));
    }
    let Some(captures) = pattern.captures_iter(text).nth(occurrence) else {
        return Ok(NOT_FOUND);
    };
    let value = match args.get(1) {
        Some(Arg::Index(number)) => captures.get(*number),
        Some(Arg::Name(name)) => captures.name(name),
        _ => None,
    };
    // A group that took no part in the match found nothing either.
    Ok(value.map_or(NOT_FOUND, |found| Value::String(found.as_str().to_owned())))
}

fn count(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(regex(args, 0).find_iter(text).count())
}

fn findpt(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    match regex(args, 0).find(text) {
        Some(found) => int(text[..found.start()].chars().count()),
        None => Ok(NOT_FOUND),
    }
}

fn rfindpt(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    match regex(args, 0).find_iter(text).last() {
        Some(found) => int(text[..found.start()].chars().count()),
        None => Ok(NOT_FOUND),
    }
}

fn findln(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    let pattern = regex(args, 0);
    match lines(text).position(|(content, _)| pattern.is_match(content)) {
        Some(line) => int(line),
        None => Ok(NOT_FOUND),
    }
}

fn countln(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    let pattern = regex(args, 0);
    int(lines(text)
        .filter(|(content, _)| pattern.is_match(content))
        .count())
}

fn words(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(text.split_whitespace().count())
}

fn bytes(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(text.len())
}

fn chars(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(text.chars().count())
}

fn line_count(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(crate::context::builtins::count_lines(text))
}

fn maxlnlen(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(lines(text)
        .map(|(content, _)| content.chars().count())
        .max()
        .unwrap_or(0))
}

fn uniqln(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    int(lines(text)
        .map(|(content, _)| content)
        .collect::<HashSet<_>>()
        .len())
}

fn has(args: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    Ok(Value::Boolean(regex(args, 0).is_match(text)))
}

fn isempty(_: &[Arg], text: &str) -> Result<Value, TextForgeError> {
    Ok(Value::Boolean(text.is_empty()))
}

// ---------------------------------------------------------------------------
// Syntax
// ---------------------------------------------------------------------------

fn identifier_len(bytes: &[u8]) -> usize {
    match bytes.first() {
        Some(first) if first.is_ascii_alphabetic() || *first == b'_' => bytes
            .iter()
            .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
            .count(),
        _ => 0,
    }
}

/// Whether `bytes[at..]` opens a call: `<<`, a name, then a space, a tab or
/// the closing `>>`.
fn opens_call(bytes: &[u8], at: usize) -> bool {
    if !bytes[at..].starts_with(b"<<") {
        return false;
    }
    let name = identifier_len(&bytes[at + 2..]);
    let after = at + 2 + name;
    name > 0
        && (bytes[after..].starts_with(b">>") || matches!(bytes.get(after), Some(b' ' | b'\t')))
}

/// The index after the quote that closes the one before `start`, or `None`
/// when it is never closed. In double quotes a backslash escapes the next byte.
fn skip_quoted(bytes: &[u8], start: usize, quote: u8) -> Option<usize> {
    let mut i = start;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if quote == b'"' => i += 2,
            byte if byte == quote => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// The byte length of the call that starts at `at` (`<<name …>>`, through
/// its matching `>>`), or `None` when `at` does not start a valid call: `<<`
/// without a name right after it, or without a matching `>>`. Quoted text
/// and nested calls are skipped while looking for the end.
pub(crate) fn call_len(input: &str, at: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    if !opens_call(bytes, at) {
        return None;
    }
    let mut depth = 1usize;
    let mut i = at + 2;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => i = skip_quoted(bytes, i + 1, bytes[i])?,
            b'\\' => i += 2,
            b'<' if opens_call(bytes, i) => {
                depth += 1;
                i += 2;
            }
            b'>' if bytes[i..].starts_with(b">>") => {
                depth -= 1;
                i += 2;
                if depth == 0 {
                    return Some(i - at);
                }
            }
            _ => i += 1,
        }
    }
    None
}

/// The index of the `]]` that closes an expression whose content starts at
/// `start`: the first one outside the function calls it contains.
pub(crate) fn expression_close(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut i = start;
    while i + 1 < bytes.len() {
        if bytes[i] == b'<'
            && let Some(len) = call_len(input, i)
        {
            i += len;
            continue;
        }
        if bytes[i] == b']' && bytes[i + 1] == b']' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn syntax_error(call: &str, message: &str) -> TextForgeError {
    TextForgeError::new(
        TextForgeErrorCode::TextParsingError(format!("in `{call}`: {message}").into()),
        "",
        call.to_owned(),
    )
}

/// Split the arguments of a call (the text after its name) into words, with
/// the quoting rules of a pipeline line: spaces separate, quotes group,
/// `\n` `\t` `\r` `\0` are control characters inside double quotes and errors
/// outside them, single quotes are literal. Nested calls and `[[ ]]`
/// expressions are copied as written, spaces included, for their own parse.
fn split_args(call: &str, args: &str) -> Result<Vec<String>, TextForgeError> {
    let bytes = args.as_bytes();
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut i = 0;
    while i < bytes.len() {
        // An expression is copied whole. (Checked before the `match`: an
        // `if let` guard is not stable in Rust 1.89, which the crate supports.)
        if bytes[i..].starts_with(b"[[")
            && let Some(close) = expression_close(args, i + 2)
        {
            in_word = true;
            word.push_str(&args[i..close + 2]);
            i = close + 2;
            continue;
        }
        match bytes[i] {
            b' ' | b'\t' => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
                i += 1;
            }
            b'\n' | b'\r' => {
                return Err(syntax_error(
                    call,
                    "a line break outside quotes cannot be an argument; write it inside double quotes",
                ));
            }
            b'\'' => {
                in_word = true;
                let end = skip_quoted(bytes, i + 1, b'\'')
                    .ok_or_else(|| syntax_error(call, "a quoted argument is not closed"))?;
                word.push_str(&args[i + 1..end - 1]);
                i = end;
            }
            b'"' => {
                in_word = true;
                i = double_quoted(call, args, i + 1, &mut word)?;
            }
            b'\\' => {
                in_word = true;
                let next = args[i + 1..].chars().next();
                match next {
                    None => {
                        word.push('\\');
                        i += 1;
                    }
                    Some(c @ ('n' | 't' | 'r' | '0')) => {
                        return Err(syntax_error(
                            call,
                            &format!("`\\{c}` is only an escape inside double quotes"),
                        ));
                    }
                    Some(c) => {
                        word.push(c);
                        i += 1 + c.len_utf8();
                    }
                }
            }
            b'<' if opens_call(bytes, i) => {
                in_word = true;
                let len = call_len(args, i)
                    .ok_or_else(|| syntax_error(call, "a nested call has no `>>`"))?;
                word.push_str(&args[i..i + len]);
                i += len;
            }
            _ => {
                in_word = true;
                let c = args[i..].chars().next().unwrap_or_default();
                word.push(c);
                i += c.len_utf8();
            }
        }
    }
    if in_word {
        words.push(word);
    }
    Ok(words)
}

/// Copy a double-quoted argument starting at `start` (after the quote) with
/// the escapes of a double-quoted pipeline parameter; returns the index after
/// the closing quote.
fn double_quoted(
    call: &str,
    args: &str,
    start: usize,
    word: &mut String,
) -> Result<usize, TextForgeError> {
    let bytes = args.as_bytes();
    let mut i = start;
    loop {
        let offset = bytes[i..]
            .iter()
            .position(|&b| matches!(b, b'"' | b'\\'))
            .ok_or_else(|| syntax_error(call, "a quoted argument is not closed"))?;
        word.push_str(&args[i..i + offset]);
        i += offset;
        if bytes[i] == b'"' {
            return Ok(i + 1);
        }
        let escaped = *bytes
            .get(i + 1)
            .ok_or_else(|| syntax_error(call, "a quoted argument is not closed"))?;
        match escaped {
            b'n' => word.push('\n'),
            b't' => word.push('\t'),
            b'r' => word.push('\r'),
            b'0' => word.push('\0'),
            b'\\' | b'"' | b'$' | b'`' => word.push(char::from(escaped)),
            _ => {
                // Other escapes keep the backslash (`"\d"` is `\d`).
                word.push('\\');
                i += 1;
                continue;
            }
        }
        i += 2;
    }
}

// ---------------------------------------------------------------------------
// Compiled calls
// ---------------------------------------------------------------------------

#[derive(Debug)]
enum CompiledArg {
    Ready(Arg),
    /// An argument that reads variables or calls functions.
    Dynamic(ArgKind, Template),
}

/// An argument of one run: converted at compile time, or rendered now.
enum Part<'a> {
    Ready(&'a Arg),
    Text(ArgKind, String),
}

#[derive(Debug)]
struct Compiled {
    spec: &'static FunctionSpec,
    args: Vec<CompiledArg>,
    /// Whether every argument is ready: the call is its own cache key.
    literal: bool,
}

impl std::fmt::Debug for FunctionSpec {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.name)
    }
}

/// One `<<name arguments>>` call, compiled when its parameter is parsed.
/// A call that cannot be compiled (unknown function, wrong number of
/// arguments, invalid literal argument) keeps its error: [`Self::check`]
/// reports it when the pipeline is loaded, and running it reports it again.
#[derive(Debug)]
pub(crate) struct CompiledCall {
    source: Box<str>,
    compiled: Result<Compiled, TextForgeError>,
}

impl CompiledCall {
    /// Compile `source`, a whole call as [`call_len`] delimits it.
    pub(crate) fn new(source: &str) -> Self {
        CompiledCall {
            source: source.into(),
            compiled: compile(source),
        }
    }

    /// The error that loading reports: unknown function, wrong number of
    /// arguments, an invalid literal argument, here or in a nested call.
    pub(crate) fn check(&self) -> Result<(), TextForgeError> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        for arg in &compiled.args {
            if let CompiledArg::Dynamic(_, template) = arg {
                template.check()?;
            }
        }
        Ok(())
    }

    /// The variables the arguments of the call read.
    pub(crate) fn variables(&self, out: &mut Vec<String>) {
        if let Ok(compiled) = &self.compiled {
            for arg in &compiled.args {
                if let CompiledArg::Dynamic(_, template) = arg {
                    template.variables(out);
                }
            }
        }
    }

    /// What fails whenever the call runs: its loading error, or a problem in
    /// the expressions of its arguments.
    pub(crate) fn problems(&self, out: &mut Vec<TextForgeError>) {
        match &self.compiled {
            Err(error) => out.push(error.clone()),
            Ok(compiled) => {
                for arg in &compiled.args {
                    if let CompiledArg::Dynamic(_, template) = arg {
                        template.problems(out);
                    }
                }
            }
        }
    }

    /// Run the call on the text `reader` knows.
    pub(crate) fn evaluate(&self, reader: &VarReader) -> Result<Value, TextForgeError> {
        let compiled = self.compiled.as_ref().map_err(Clone::clone)?;
        if compiled.literal {
            return reader.cached_call(&self.source, || {
                let args = compiled
                    .args
                    .iter()
                    .filter_map(|arg| match arg {
                        CompiledArg::Ready(arg) => Some(arg.clone()),
                        CompiledArg::Dynamic(..) => None,
                    })
                    .collect::<Vec<_>>();
                (compiled.spec.run)(&args, reader.current_text()?)
            });
        }
        // Render the arguments that change between runs; the key of the
        // cache is the call as written and those texts.
        let mut parts = Vec::with_capacity(compiled.args.len());
        let mut key = self.source.to_string();
        for arg in &compiled.args {
            parts.push(match arg {
                CompiledArg::Ready(arg) => Part::Ready(arg),
                CompiledArg::Dynamic(kind, template) => {
                    let text = template.render(reader)?;
                    key.push('\0');
                    key.push_str(&text);
                    Part::Text(*kind, text)
                }
            });
        }
        reader.cached_call(&key, || {
            let args = parts
                .iter()
                .map(|part| match part {
                    Part::Ready(arg) => Ok((*arg).clone()),
                    Part::Text(kind, text) => convert(*kind, text, &self.source),
                })
                .collect::<Result<Vec<_>, _>>()?;
            (compiled.spec.run)(&args, reader.current_text()?)
        })
    }
}

fn compile(source: &str) -> Result<Compiled, TextForgeError> {
    let inner = &source[2..source.len() - 2];
    let name_len = identifier_len(inner.as_bytes());
    let name = &inner[..name_len];
    let spec = find(name).ok_or_else(|| unknown_function(name, source))?;
    let words = split_args(source, &inner[name_len..])?;
    if words.len() < spec.required || words.len() > spec.args.len() {
        let expected = if spec.required == spec.args.len() {
            plural(spec.required, "argument")
        } else {
            format!("{} to {} arguments", spec.required, spec.args.len())
        };
        return Err(TextForgeError::new(
            TextForgeErrorCode::FunctionArityError(
                format!(
                    "`{name}` takes {expected}, but `{source}` gives {}; write it as <<{}>>",
                    words.len(),
                    spec.signature
                )
                .into(),
            ),
            "",
            source.to_owned(),
        ));
    }
    let mut args = Vec::with_capacity(words.len());
    let mut literal = true;
    for (word, kind) in words.iter().zip(spec.args) {
        args.push(match Template::parse(word) {
            Some(template) => {
                literal = false;
                CompiledArg::Dynamic(*kind, template)
            }
            None => CompiledArg::Ready(convert(*kind, word, source)?),
        });
    }
    Ok(Compiled {
        spec,
        args,
        literal,
    })
}

fn convert(kind: ArgKind, text: &str, call: &str) -> Result<Arg, TextForgeError> {
    let pattern = |written: String| {
        Regex::new(&written)
            .map(|pattern| Arg::Regex(Arc::new(pattern)))
            .map_err(|error| crate::errors::regex_error("", text, error))
    };
    match kind {
        Pattern => pattern(text.to_owned()),
        StartPattern => pattern(format!(r"\A(?:{text})")),
        EndPattern => pattern(format!(r"(?:{text})\z")),
        Index => text.parse::<usize>().map(Arg::Index).map_err(|_| {
            TextForgeError::new(
                TextForgeErrorCode::IncompatibleTypeError(
                    format!("in `{call}`, `{text}` must be a non-negative integer").into(),
                ),
                "",
                call.to_owned(),
            )
        }),
        Group => Ok(text
            .parse::<usize>()
            .map_or_else(|_| Arg::Name(text.to_owned()), Arg::Index)),
    }
}

fn unknown_function(name: &str, source: &str) -> TextForgeError {
    let closest = FUNCTIONS
        .iter()
        .map(|function| (edit_distance(name, function.name), function.name))
        .filter(|(distance, _)| *distance <= 2)
        .min();
    let suggestion = match closest {
        Some((_, closest)) => format!("; did you mean `{closest}`?"),
        None => String::new(),
    };
    TextForgeError::new(
        TextForgeErrorCode::FunctionNotFound(
            format!("there is no function named `{name}`{suggestion} (to write `<<` as text, escape it: `\\<<`)").into(),
        ),
        "",
        source.to_owned(),
    )
}

/// Levenshtein distance, for suggesting a function name.
fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests;
