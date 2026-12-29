//! `--read-mode`: the whole input, line by line or in chunks, in memory.
use std::{borrow::Cow, io::Write, path::Path, str::FromStr};

use crate::{
    api::processor::TextForgeProcessor,
    errors::{TextForgeError, TextForgeErrorCode},
};

/// How `txf` feeds the input to a pipeline (`--read-mode`).
///
/// ```
/// use textforge::cli::ReadMode;
///
/// assert_eq!("all".parse::<ReadMode>(), Ok(ReadMode::All));
/// assert_eq!("line".parse::<ReadMode>(), Ok(ReadMode::Line));
/// assert_eq!("chunk-4096".parse::<ReadMode>(), Ok(ReadMode::Chunk(4096)));
/// assert!("chunk-0".parse::<ReadMode>().is_err());
/// assert!("lines".parse::<ReadMode>().is_err());
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadMode {
    /// The whole input is one text (`all`, the default).
    All,
    /// The pipeline runs once per line (`line`).
    Line,
    /// The pipeline runs once per piece of this many characters (`chunk-N`).
    Chunk(usize),
}

impl FromStr for ReadMode {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "all" => Ok(ReadMode::All),
            "line" => Ok(ReadMode::Line),
            _ => match text.strip_prefix("chunk-") {
                Some(number) => match number.parse::<usize>() {
                    Ok(0) => Err("the chunk size must be at least 1 character".to_owned()),
                    Ok(size) => Ok(ReadMode::Chunk(size)),
                    Err(_) => Err(
                        "the chunk size after `chunk-` must be a whole number of characters, as in chunk-4096"
                            .to_owned(),
                    ),
                },
                None => Err(
                    "unknown read mode; use all, line or chunk-N (for example chunk-4096)"
                        .to_owned(),
                ),
            },
        }
    }
}

/// Runs pipeline `identifier` on `input` the way `txf` does.
///
/// `input_file` is the file the input was read from, exposed to the pipeline as
/// `__INPUT_FILE__` (empty when `None`). With `debug`, the step-by-step trace of
/// every run is written there; nothing is written for a run that fails.
///
/// ```
/// use textforge::api::{TextForgeBuilderMethods, processor::TextForgeProcessor};
/// use textforge::cli::{ReadMode, process_input};
///
/// let mut processor = TextForgeProcessor::new();
/// let id = processor.create_pipeline().add_to_beginning("> ")?.build()?;
/// let output = process_input(&mut processor, &id, "a\nb\n".to_owned(), ReadMode::Line, None, None)?;
/// assert_eq!(output, "> a\n> b\n");
/// # Ok::<(), textforge::errors::TextForgeError>(())
/// ```
pub fn process_input(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: String,
    read_mode: ReadMode,
    input_file: Option<&Path>,
    debug: Option<&mut (dyn Write + '_)>,
) -> Result<String, TextForgeError> {
    // The static context with the input file is built once for all the runs
    // (one per line or chunk), then the pipeline gets its own back.
    let Some(path) = input_file else {
        return process_pieces(processor, identifier, input, read_mode, debug);
    };
    let previous = processor.statics_for_input(identifier, path);
    let result = process_pieces(processor, identifier, input, read_mode, debug);
    if let Some(previous) = previous {
        processor.restore_statics(identifier, previous);
    }
    result
}

/// [`process_input`] once the input file is in the pipeline's context.
pub(super) fn process_pieces(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: String,
    read_mode: ReadMode,
    mut debug: Option<&mut (dyn Write + '_)>,
) -> Result<String, TextForgeError> {
    match read_mode {
        // An empty input still runs the pipeline: `atb`, `apl`, `ppf` and others
        // produce text from nothing. Before 0.3.2 it returned an empty result.
        ReadMode::All => run_piece(
            processor,
            identifier,
            Cow::Owned(input),
            debug.as_deref_mut(),
        ),
        ReadMode::Line | ReadMode::Chunk(_) => {
            // Lines follow `docs/lines.md`: LF, CRLF, CR, VT, FF, NEL, LS and
            // PS end a line, as for `__LINES__` and the line instructions
            // (before 0.3.2 only LF and CRLF did). Each line is processed
            // without its line break, which is written back as it was. Chunks
            // keep a CRLF whole. `stream::piece_end` decides where each piece
            // ends, for this text in memory and for `process_stream`.
            let piece = match read_mode {
                ReadMode::Chunk(0) => {
                    return Err(TextForgeError::new(
                        TextForgeErrorCode::ZeroDivisionError(
                            "the chunk size must be at least 1 character".into(),
                        ),
                        Cow::Borrowed("txf"),
                        crate::errors::input_excerpt(&input),
                    ));
                }
                ReadMode::Chunk(_) => "chunk",
                _ => "line",
            };
            let mut output = String::with_capacity(input.len());
            for (index, (content, line_break)) in
                super::stream::pieces(&input, read_mode).enumerate()
            {
                announce(debug.as_deref_mut(), piece, index)?;
                let processed = run_piece(
                    processor,
                    identifier,
                    Cow::Borrowed(content),
                    debug.as_deref_mut(),
                )
                .map_err(|mut e| {
                    e.instruction =
                        format!("input {piece} {} › {}", index + 1, e.instruction).into();
                    e
                })?;
                output.push_str(&processed);
                output.push_str(line_break);
            }
            Ok(output)
        }
    }
}

/// In a trace of `line` or `chunk` mode, the piece the next run belongs to
/// (`=== input line 2 ===`). Before 0.3.2 the traces followed one another
/// with nothing between them.
pub(super) fn announce(
    debug: Option<&mut (dyn Write + '_)>,
    piece: &str,
    index: usize,
) -> Result<(), TextForgeError> {
    let Some(log) = debug else {
        return Ok(());
    };
    writeln!(log, "=== input {piece} {} ===", index + 1).map_err(|error| {
        TextForgeError::new(
            TextForgeErrorCode::FileWritingError(
                format!("cannot write the debug log: {error}").into(),
            ),
            "txf",
            "",
        )
    })
}

/// One run of the pipeline, with or without a trace.
pub(super) fn run_piece(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    piece: Cow<'_, str>,
    debug: Option<&mut (dyn Write + '_)>,
) -> Result<String, TextForgeError> {
    // The input file is already in the pipeline's context (see process_input).
    match debug {
        Some(log) => processor.process_debug_from(identifier, &piece, None, log),
        None => processor.process_text_from(identifier, piece, None),
    }
}

/// [`process_input`] with the trace, if any, on standard output.
pub(super) fn process_to_stdout(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: &str,
    read_mode: ReadMode,
    debug: bool,
) -> Result<String, TextForgeError> {
    let mut stdout = std::io::stdout().lock();
    let log = debug.then_some(&mut stdout as &mut dyn Write);
    process_input(
        processor,
        identifier,
        input.to_owned(),
        read_mode,
        None,
        log,
    )
}

/// Runs a pipeline on the whole input at once (`--read-mode all`), printing
/// the trace with `debug`. See [`process_input`] to pass the input file.
pub fn process_input_single_chunk(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: &str,
    debug: bool,
) -> Result<String, TextForgeError> {
    process_to_stdout(processor, identifier, input, ReadMode::All, debug)
}

/// `input` without its final line break, and that line break.
///
/// A line break is any terminator of `docs/lines.md`: LF, CRLF (taken whole),
/// CR, VT, FF, NEL, LINE SEPARATOR or PARAGRAPH SEPARATOR. Up to 0.3.2 only LF
/// and CRLF were recognized.
///
/// Files usually end with a line break, which is a character like any other to
/// the instructions: `dll` would delete it and `ate` would write after it.
/// `txf --chomp` sets it aside with this function and puts it back on the
/// result.
///
/// ```
/// use textforge::cli::split_final_newline;
///
/// assert_eq!(split_final_newline("abc\r\n"), ("abc", "\r\n"));
/// assert_eq!(split_final_newline("a\n\n"), ("a\n", "\n"));
/// assert_eq!(split_final_newline("abc"), ("abc", ""));
/// assert_eq!(split_final_newline("abc\r"), ("abc", "\r"));
/// assert_eq!(split_final_newline("abc\u{2028}"), ("abc", "\u{2028}"));
/// assert_eq!(split_final_newline(""), ("", ""));
/// ```
pub fn split_final_newline(input: &str) -> (&str, &str) {
    let Some(last) = input.chars().next_back() else {
        return (input, "");
    };
    if !crate::utils::lines::is_break(last) {
        return (input, "");
    }
    let mut body = &input[..input.len() - last.len_utf8()];
    if last == '\n' {
        body = body.strip_suffix('\r').unwrap_or(body);
    }
    input.split_at(body.len())
}

/// Runs a pipeline on each line of the input (`--read-mode line`), printing
/// the trace with `debug`. See [`process_input`] to pass the input file.
pub fn process_input_line_by_line(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: &str,
    debug: bool,
) -> Result<String, TextForgeError> {
    process_to_stdout(processor, identifier, input, ReadMode::Line, debug)
}

/// Runs a pipeline on consecutive chunks of `chunk_size` characters
/// (`--read-mode chunk-N`), printing the trace with `debug`. See
/// [`process_input`] to pass the input file.
pub fn process_input_by_chunks(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: &str,
    chunk_size: usize,
    debug: bool,
) -> Result<String, TextForgeError> {
    if input.is_empty() {
        return Ok(String::new());
    }
    process_to_stdout(
        processor,
        identifier,
        input,
        ReadMode::Chunk(chunk_size),
        debug,
    )
}

#[cfg(feature = "test_access")]
#[cfg(test)]
mod tests;
