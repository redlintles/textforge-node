//! Parameter templates compiled once, when a pipeline is registered.
//!
//! [`interpolate_with`](super::expr::interpolate_with) scans its input with
//! `INTERP_RE` and compiles every `[[ ]]` expression on each call. A
//! registered pipeline runs the same parameter text many times, so
//! [`Template::parse`] does that work once: it splits the text into literal
//! pieces, variable reads, function calls (`<<name args>>`) and expressions
//! whose operator trees are already built. [`Template::render`] then produces exactly what `interpolate_with`
//! would, with the same errors, in the same order.
use std::borrow::Cow;

use evalexpr::{DefaultNumericTypes, HashMapContext, Node, Value};

use crate::{
    context::builtins::VarReader,
    errors::{TextForgeError, TextForgeErrorCode},
    eval::{
        expr::{
            check_result, describe_eval_error, eval_error_code, evaluate_tree,
            expand_string_escapes, is_literal_brackets, value_to_plain_string,
        },
        functions::{CompiledCall, call_len, expression_close},
    },
    parser::params::TextForgeParamTypes,
};

/// Prefix of the evalexpr variables that stand for the function calls of an
/// expression. A `.` cannot appear in a TextForge variable name, so no
/// variable of the pipeline can collide with one.
const CALL_PLACEHOLDER: &str = "tf.call.";

/// Location of interpolation errors (as in `interpolate_with`): empty, so the
/// pipeline fills it with the source line of the instruction. Up to 0.3.1 it
/// was the internal name `api::expr`.
const STAGE: &str = "";

/// One `[[ ]]` expression with its operator tree built in advance.
#[derive(Debug)]
pub(crate) struct CompiledExpr {
    source: Box<str>,
    tree: Result<Node<DefaultNumericTypes>, TextForgeErrorCode>,
    /// Result of an expression that reads no variable and calls no function:
    /// it cannot change between runs, so it is evaluated once.
    constant: Option<Result<Value, TextForgeErrorCode>>,
    /// The `<<name args>>` calls of the expression, each replaced in the tree
    /// by a variable (`tf.call.0`, …) bound to its result when it runs.
    calls: Vec<PlaceholderCall>,
}

/// A function call of an expression and the variable that stands for it.
type PlaceholderCall = (Box<str>, CompiledCall);

/// Replace each function call of `source` (outside its quoted texts) by a
/// placeholder variable; `None` when it has none.
fn extract_calls(source: &str) -> Option<(String, Vec<PlaceholderCall>)> {
    if !source.contains("<<") {
        return None;
    }
    let bytes = source.as_bytes();
    let mut rewritten = String::with_capacity(source.len());
    let mut calls = Vec::new();
    let mut start = 0;
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_string = !in_string,
            b'\\' if in_string => i += 1,
            b'<' if !in_string => {
                if let Some(len) = call_len(source, i) {
                    rewritten.push_str(&source[start..i]);
                    let name = format!("{CALL_PLACEHOLDER}{}", calls.len());
                    // Spaces keep the placeholder apart from what surrounds it.
                    rewritten.push(' ');
                    rewritten.push_str(&name);
                    rewritten.push(' ');
                    calls.push((name.into(), CompiledCall::new(&source[i..i + len])));
                    i += len;
                    start = i;
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if calls.is_empty() {
        return None;
    }
    rewritten.push_str(&source[start..]);
    Some((rewritten, calls))
}

impl CompiledExpr {
    pub(crate) fn new(source: &str) -> Self {
        let (calls, tree) = match extract_calls(source) {
            Some((rewritten, calls)) => (
                calls,
                evalexpr::build_operator_tree::<DefaultNumericTypes>(&expand_string_escapes(
                    &rewritten,
                ))
                .map_err(|error| {
                    TextForgeErrorCode::InvalidExprError(describe_eval_error(&error).into())
                }),
            ),
            None => (
                Vec::new(),
                evalexpr::build_operator_tree::<DefaultNumericTypes>(&expand_string_escapes(
                    source,
                ))
                .map_err(|error| {
                    TextForgeErrorCode::InvalidExprError(describe_eval_error(&error).into())
                }),
            ),
        };
        let constant = tree.as_ref().ok().and_then(|tree| {
            let pure = tree.iter_read_variable_identifiers().next().is_none()
                && tree.iter_function_identifiers().next().is_none();
            pure.then(|| {
                tree.eval_with_context(&HashMapContext::<DefaultNumericTypes>::new())
                    .map_err(|error| eval_error_code(&error))
            })
        });
        CompiledExpr {
            source: source.into(),
            tree,
            constant,
            calls,
        }
    }

    /// The loading errors of the function calls of the expression.
    pub(crate) fn check(&self) -> Result<(), TextForgeError> {
        self.calls.iter().try_for_each(|(_, call)| call.check())
    }

    /// The variables the expression reads (not its call placeholders), and
    /// those read by the arguments of its calls.
    pub(crate) fn variables(&self, out: &mut Vec<String>) {
        if let Ok(tree) = &self.tree {
            out.extend(
                tree.iter_read_variable_identifiers()
                    .filter(|name| !name.starts_with(CALL_PLACEHOLDER))
                    .map(str::to_owned),
            );
        }
        for (_, call) in &self.calls {
            call.variables(out);
        }
    }

    /// What will fail whenever the expression runs, whatever the text and the
    /// variables: invalid syntax, or a constant expression that fails
    /// (`1 / 0`) or gives a value that is not a TextForge value (`2.5`).
    pub(crate) fn problems(&self, out: &mut Vec<TextForgeError>) {
        let stage = "expression";
        match &self.tree {
            Err(message) => out.push(self.error(message, stage)),
            Ok(_) => match &self.constant {
                Some(Err(message)) => out.push(self.error(message, stage)),
                Some(Ok(value)) => {
                    if let Err(error) = check_result(value.clone(), &self.source) {
                        out.push(error);
                    }
                }
                None => {}
            },
        }
        for (_, call) in &self.calls {
            call.problems(out);
        }
    }

    fn error(&self, code: &TextForgeErrorCode, stage: &'static str) -> TextForgeError {
        TextForgeError::new(
            code.clone(),
            Cow::from(stage),
            Cow::from(self.source.to_string()),
        )
    }

    /// Same result and errors as `evaluate_with(source, reader, stage)`.
    pub(crate) fn evaluate(
        &self,
        reader: &VarReader,
        stage: &'static str,
    ) -> Result<Value, TextForgeError> {
        if let Some(constant) = &self.constant {
            let value = constant
                .clone()
                .map_err(|message| self.error(&message, stage))?;
            return check_result(value, &self.source);
        }
        let tree = self
            .tree
            .as_ref()
            .map_err(|message| self.error(message, stage))?;
        let mut bound = Vec::with_capacity(self.calls.len());
        for (name, call) in &self.calls {
            bound.push((name.as_ref(), call.evaluate(reader)?));
        }
        evaluate_tree(tree, &self.source, reader, stage, bound)
    }
}

#[derive(Debug)]
enum Segment {
    Text(Box<str>),
    Var(Box<str>),
    Expr(CompiledExpr),
    Call(Box<CompiledCall>),
}

/// A parameter text split into literal text, `{{var}}` reads and `[[expr]]`
/// expressions (escapes resolved; stray delimiters are literal text).
#[derive(Debug)]
pub(crate) struct Template {
    segments: Vec<Segment>,
}

fn is_name_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

const PAIRS: [&[u8]; 6] = [b"{{", b"}}", b"[[", b"]]", b"<<", b">>"];

impl Template {
    /// Split `input` the way `INTERP_RE` does. `None` when the text holds no
    /// delimiter at all, so the caller keeps using the text as it is.
    ///
    /// At each position the first matching alternative wins, as in the regex:
    /// an escaped pair, `{{name}}`, `[[expr]]` (shortest), then a stray pair,
    /// which stays in the text.
    pub(crate) fn parse(input: &str) -> Option<Self> {
        if !PAIRS
            .iter()
            .any(|pair| input.contains(std::str::from_utf8(pair).unwrap_or_default()))
        {
            return None;
        }
        let bytes = input.as_bytes();
        let mut segments = Vec::new();
        let mut text = String::new();
        let mut start = 0;
        let mut i = 0;
        while i < bytes.len() {
            let rest = &bytes[i..];
            let pair = |at: usize| PAIRS.iter().any(|pair| rest[at..].starts_with(pair));
            // Literal text up to `i`, then whatever the match produced.
            let flush = |text: &mut String, start: usize| text.push_str(&input[start..i]);
            if rest[0] == b'\\' && pair(1) {
                flush(&mut text, start);
                text.push_str(&input[i + 1..i + 3]);
                i += 3;
                start = i;
                continue;
            }
            if rest.starts_with(b"{{") {
                let name_len = rest[2..]
                    .iter()
                    .take_while(|byte| is_name_byte(**byte))
                    .count();
                if name_len > 0 && is_name_start(rest[2]) && rest[2 + name_len..].starts_with(b"}}")
                {
                    flush(&mut text, start);
                    if !text.is_empty() {
                        segments.push(Segment::Text(std::mem::take(&mut text).into()));
                    }
                    segments.push(Segment::Var(input[i + 2..i + 2 + name_len].into()));
                    i += 4 + name_len;
                    start = i;
                } else {
                    // Not a variable read: the pair is ordinary text.
                    i += 2;
                }
                continue;
            }
            if rest.starts_with(b"<<") {
                match call_len(input, i) {
                    Some(len) => {
                        flush(&mut text, start);
                        if !text.is_empty() {
                            segments.push(Segment::Text(std::mem::take(&mut text).into()));
                        }
                        segments.push(Segment::Call(Box::new(CompiledCall::new(
                            &input[i..i + len],
                        ))));
                        i += len;
                        start = i;
                    }
                    // Not a call: one `<` of ordinary text, so `<<<f>>` is
                    // a `<` followed by a call.
                    None => i += 1,
                }
                continue;
            }
            if rest.starts_with(b"[[") {
                let close = expression_close(input, i + 2).map(|close| close - i - 2);
                match close {
                    Some(end) if is_literal_brackets(&input[i + 2..i + 2 + end]) => {
                        // Empty or a POSIX class: ordinary text, both ends.
                        i += 4 + end;
                    }
                    Some(end) => {
                        flush(&mut text, start);
                        if !text.is_empty() {
                            segments.push(Segment::Text(std::mem::take(&mut text).into()));
                        }
                        segments.push(Segment::Expr(CompiledExpr::new(&input[i + 2..i + 2 + end])));
                        i += 4 + end;
                        start = i;
                    }
                    None => i += 2,
                }
                continue;
            }
            if rest.starts_with(b"}}") || rest.starts_with(b"]]") {
                // A closing pair that closes nothing is ordinary text.
                i += 2;
                continue;
            }
            i += 1;
        }
        text.push_str(&input[start..]);
        if !text.is_empty() {
            segments.push(Segment::Text(text.into()));
        }
        Some(Template { segments })
    }

    /// Whether rendering reads nothing that can change between runs: only
    /// literal text and constant expressions.
    pub(crate) fn is_constant(&self) -> bool {
        self.segments.iter().all(|segment| match segment {
            Segment::Text(_) => true,
            Segment::Var(_) => false,
            Segment::Expr(expression) => expression.constant.is_some(),
            Segment::Call(_) => false,
        })
    }

    /// The variables the template reads: `{{name}}`, the identifiers of its
    /// expressions and the variables in the arguments of its calls.
    pub(crate) fn variables(&self, out: &mut Vec<String>) {
        for segment in &self.segments {
            match segment {
                Segment::Text(_) => {}
                Segment::Var(name) => out.push(name.to_string()),
                Segment::Expr(expression) => expression.variables(out),
                Segment::Call(call) => call.variables(out),
            }
        }
    }

    /// What fails whenever the template is resolved, as
    /// [`CompiledExpr::problems`] and [`CompiledCall::problems`] say.
    pub(crate) fn problems(&self, out: &mut Vec<TextForgeError>) {
        for segment in &self.segments {
            match segment {
                Segment::Text(_) | Segment::Var(_) => {}
                Segment::Expr(expression) => expression.problems(out),
                Segment::Call(call) => call.problems(out),
            }
        }
    }

    /// The errors loading reports: unknown functions, wrong numbers of
    /// arguments and invalid literal arguments of the calls it holds.
    pub(crate) fn check(&self) -> Result<(), TextForgeError> {
        self.segments.iter().try_for_each(|segment| match segment {
            Segment::Text(_) | Segment::Var(_) => Ok(()),
            Segment::Expr(expression) => expression.check(),
            Segment::Call(call) => call.check(),
        })
    }

    /// Like [`render`](Self::render), but a template that is one `{{ }}`,
    /// `[[ ]]` or `<< >>` giving a boolean renders to that boolean.
    pub(crate) fn render_value(
        &self,
        reader: &VarReader,
    ) -> Result<TextForgeParamTypes, TextForgeError> {
        if let [segment] = self.segments.as_slice() {
            let value = match segment {
                Segment::Text(text) => return Ok(TextForgeParamTypes::String(text.to_string())),
                Segment::Var(name) => {
                    let value: TextForgeParamTypes = reader.value(name)?.into_owned().into();
                    return match value {
                        TextForgeParamTypes::Bool(_) => Ok(value),
                        other => Ok(TextForgeParamTypes::String(other.try_into()?)),
                    };
                }
                Segment::Expr(expression) => match expression.evaluate(reader, STAGE)? {
                    Value::Boolean(value) => Some(value),
                    other => return Ok(TextForgeParamTypes::String(value_to_plain_string(&other))),
                },
                Segment::Call(call) => match call.evaluate(reader)? {
                    Value::Boolean(value) => Some(value),
                    other => return Ok(TextForgeParamTypes::String(value_to_plain_string(&other))),
                },
            };
            if let Some(value) = value {
                return Ok(TextForgeParamTypes::Bool(value));
            }
        }
        self.render(reader).map(TextForgeParamTypes::String)
    }

    /// Same output and errors as `interpolate_with(source, reader)`.
    pub(crate) fn render(&self, reader: &VarReader) -> Result<String, TextForgeError> {
        let mut out = String::new();
        for segment in &self.segments {
            match segment {
                Segment::Text(text) => out.push_str(text),
                Segment::Var(name) => {
                    let value: TextForgeParamTypes = reader.value(name)?.into_owned().into();
                    let as_string: String = value.try_into()?;
                    out.push_str(&as_string);
                }
                Segment::Expr(expression) => {
                    out.push_str(&value_to_plain_string(&expression.evaluate(reader, STAGE)?));
                }
                Segment::Call(call) => {
                    out.push_str(&value_to_plain_string(&call.evaluate(reader)?));
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
