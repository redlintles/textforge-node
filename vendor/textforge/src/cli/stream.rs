//! The pieces of `--read-mode line` and `--read-mode chunk-N`, cut from a text
//! in memory or read from a stream.
//!
//! [`piece_end`] is the one rule for where a piece ends; [`process_input`]
//! (the whole input in memory) and [`process_stream`] (an input read as it
//! comes) both use it, so they cut the same pieces. A stream is read in
//! blocks and decoded as UTF-8 as it arrives; only the piece being processed
//! and the text read after it stay in memory, and each result is written as
//! soon as its piece has run.
//!
//! [`process_input`]: super::process_input
use std::{
    borrow::Cow,
    io::{Read, Write},
    path::Path,
};

use super::process::{ReadMode, announce, run_piece, split_final_newline};
use crate::{
    api::processor::TextForgeProcessor,
    errors::{TextForgeError, TextForgeErrorCode},
};

/// Bytes asked from the input at a time, at least. When a piece is longer
/// than what is buffered, the next read asks for as much again as is
/// buffered, so a very long line or chunk is scanned a number of times that
/// grows with the logarithm of its length, not with its length.
const BLOCK: usize = 64 * 1024;

/// Where the first piece of `text` ends: `(end of its content, end of the
/// piece)`, which differ by the line break of a line. `None` when `text` is
/// empty, or when the end cannot be told yet and more text may follow
/// (`complete` is false).
///
/// - **Lines** follow `docs/lines.md`: LF, CRLF, CR, VT, FF, NEL, LS and PS
///   end a line, and the break is not part of its content. A CR at the very
///   end of incomplete text may be the first half of a CRLF, so it waits.
/// - **Chunks** have `size` characters (the last one fewer), except that a
///   chunk never ends between the `\r` and the `\n` of a CRLF: it takes the
///   `\n` too.
pub(crate) fn piece_end(text: &str, mode: ReadMode, complete: bool) -> Option<(usize, usize)> {
    if text.is_empty() {
        return None;
    }
    match mode {
        ReadMode::Line => {
            let (content, line_break) = crate::utils::lines::lines(text).next()?;
            if line_break.is_empty() {
                return complete.then_some((text.len(), text.len()));
            }
            let end = content.len() + line_break.len();
            if line_break == "\r" && end == text.len() && !complete {
                return None;
            }
            Some((content.len(), end))
        }
        // Callers reject a size of 0 before cutting.
        ReadMode::Chunk(size) => match text.char_indices().nth(size.max(1) - 1) {
            None => complete.then_some((text.len(), text.len())),
            Some((at, last)) => {
                let end = at + last.len_utf8();
                if last != '\r' {
                    return Some((end, end));
                }
                // A chunk ending in `\r` takes the `\n` of a CRLF, so it needs
                // to see the next character.
                match text[end..].chars().next() {
                    Some('\n') => Some((end + 1, end + 1)),
                    Some(_) => Some((end, end)),
                    None => complete.then_some((end, end)),
                }
            }
        },
        ReadMode::All => complete.then_some((text.len(), text.len())),
    }
}

/// The pieces of a whole text in memory: `(content, line break)`, the break
/// empty for chunks.
pub(crate) fn pieces(text: &str, mode: ReadMode) -> impl Iterator<Item = (&str, &str)> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let (content_end, end) = piece_end(rest, mode, true)?;
        let (piece, tail) = rest.split_at(end);
        rest = tail;
        Some(piece.split_at(content_end))
    })
}

/// What [`PieceReader::step`] found.
enum Step {
    /// The byte range of the next piece in the buffer, and where its content
    /// ends inside it.
    Piece(std::ops::Range<usize>, usize),
    /// What has been read ends inside a piece: read more.
    NeedInput,
    /// The input has ended and every piece has been handed out.
    End,
}

/// A text read from a stream, cut into pieces as it arrives.
///
/// With `hold_final_break` (`txf --chomp` in chunk mode) the line break that
/// ends the input is not part of any piece: [`final_break`](Self::final_break)
/// gives it once the input has ended. While the input has not ended, a break
/// at the end of what has been read is held back, since it may be that one.
pub(crate) struct PieceReader<R: Read> {
    source: R,
    mode: ReadMode,
    hold_final_break: bool,
    /// Decoded text; the part before `start` has been handed out.
    text: String,
    start: usize,
    /// The first bytes of a character whose remaining bytes have not arrived.
    partial: Vec<u8>,
    /// Bytes read so far, for the position of invalid UTF-8.
    offset: u64,
    ended: bool,
    /// How errors name the input (`standard input`, `the input file x`).
    name: String,
}

impl<R: Read> PieceReader<R> {
    pub(crate) fn new(source: R, mode: ReadMode, hold_final_break: bool, name: String) -> Self {
        PieceReader {
            source,
            mode,
            hold_final_break,
            text: String::new(),
            start: 0,
            partial: Vec::new(),
            offset: 0,
            ended: false,
            name,
        }
    }

    /// The next piece, `(content, line break)`, or `None` at the end,
    /// reading as much input as it takes.
    #[cfg(test)]
    pub(crate) fn next_piece(&mut self) -> Result<Option<(&str, &str)>, TextForgeError> {
        loop {
            match self.step() {
                Step::Piece(range, content_end) => {
                    let (content, line_break) = self.text[range].split_at(content_end);
                    return Ok(Some((content, line_break)));
                }
                Step::End => return Ok(None),
                Step::NeedInput => self.fill()?,
            }
        }
    }

    /// The next piece if what has been read is enough to tell where it ends,
    /// otherwise whether more input is needed or the input has ended. The
    /// caller decides what to do before blocking on a read ([`Self::fill`]).
    fn step(&mut self) -> Step {
        let rest = &self.text[self.start..];
        let view = if self.hold_final_break {
            split_final_newline(rest).0
        } else {
            rest
        };
        match piece_end(view, self.mode, self.ended) {
            Some((content_end, end)) => {
                let range = self.start..self.start + end;
                self.start += end;
                Step::Piece(range, content_end)
            }
            None if self.ended => Step::End,
            None => Step::NeedInput,
        }
    }

    /// The line break that ended the input, held back from the pieces; empty
    /// when there was none or when breaks are not held. Meaningful once
    /// [`next_piece`](Self::next_piece) has returned `None`.
    pub(crate) fn final_break(&self) -> &str {
        &self.text[self.start..]
    }

    /// Read at least one more block (or everything, if less is left).
    fn fill(&mut self) -> Result<(), TextForgeError> {
        if self.start > 0 {
            self.text.drain(..self.start);
            self.start = 0;
        }
        // One read: a file fills the block, a pipe or a terminal gives what
        // has arrived, so a slow input is processed as it comes instead of
        // waiting for a whole block.
        let wanted = BLOCK.max(self.text.len());
        let mut block = vec![0; wanted];
        let read = loop {
            match self.source.read(&mut block) {
                Ok(count) => break count,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => {
                    return Err(self.error(format!("cannot read {}: {error}", self.name)));
                }
            }
        };
        if read == 0 {
            self.ended = true;
        }
        block.truncate(read);
        // The bytes of an incomplete character from the previous read come first.
        let carried = self.partial.len();
        let mut bytes = std::mem::take(&mut self.partial);
        bytes.extend_from_slice(&block);
        let valid = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(error) => {
                // An incomplete character at the end waits for its other
                // bytes, unless the input has ended.
                if error.error_len().is_some() || self.ended {
                    let position = self.offset - carried as u64 + error.valid_up_to() as u64;
                    return Err(self.error(format!(
                        "cannot read {} as UTF-8 text: invalid UTF-8 at byte {position}",
                        self.name
                    )));
                }
                error.valid_up_to()
            }
        };
        // `from_utf8` checked the bytes up to `valid`.
        self.text
            .push_str(std::str::from_utf8(&bytes[..valid]).unwrap_or_default());
        self.partial = bytes[valid..].to_vec();
        self.offset += read as u64;
        Ok(())
    }

    fn error(&self, message: String) -> TextForgeError {
        TextForgeError::new(
            TextForgeErrorCode::FileReadingError(message.into()),
            Cow::Borrowed("txf"),
            Cow::Borrowed(""),
        )
    }
}

/// Run pipeline `identifier` on each line or chunk of `input` as it is read,
/// writing each result to `output` as soon as its piece has run (the line
/// break of a line is written back as it was). Memory holds one piece and
/// the text read after it, not the whole input. `txf --read-mode line` and
/// `--read-mode chunk-N` use it; the pieces and results are those of
/// [`process_input`](super::process_input) with the whole input.
///
/// - `mode` must be [`ReadMode::Line`] or [`ReadMode::Chunk`]; with
///   [`ReadMode::All`] the whole input is read and run once.
/// - `chomp` (chunk mode only, as in `txf`) sets the final line break of the
///   input aside and writes it after the last result.
/// - `input_file` is the pipeline's `__INPUT_FILE__`; `name` names the input
///   in read errors.
/// - With `debug` each run writes its trace there, after an
///   `=== input line N ===` heading.
///
/// When a piece fails, the results of the pieces before it have already been
/// written: an output file should be written atomically by the caller (as
/// `txf` does, which then leaves it untouched).
///
/// ```
/// use textforge::api::{TextForgeBuilderMethods, processor::TextForgeProcessor};
/// use textforge::cli::{ReadMode, process_stream};
///
/// let mut processor = TextForgeProcessor::new();
/// let id = processor.create_pipeline().add_to_beginning("> ")?.build()?;
/// let mut output = Vec::new();
/// process_stream(&mut processor, &id, "a\r\nb".as_bytes(), ReadMode::Line, false, None, "the text", &mut output, None)?;
/// assert_eq!(output, b"> a\r\n> b");
/// # Ok::<(), textforge::errors::TextForgeError>(())
/// ```
#[allow(clippy::too_many_arguments)]
pub fn process_stream(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: impl Read,
    mode: ReadMode,
    chomp: bool,
    input_file: Option<&Path>,
    name: &str,
    output: &mut dyn Write,
    debug: Option<&mut (dyn Write + '_)>,
) -> Result<(), TextForgeError> {
    let Some(path) = input_file else {
        return stream_pieces(
            processor, identifier, input, mode, chomp, name, output, debug,
        );
    };
    // The static context with the input file is built once for all the runs.
    let previous = processor.statics_for_input(identifier, path);
    let result = stream_pieces(
        processor, identifier, input, mode, chomp, name, output, debug,
    );
    if let Some(previous) = previous {
        processor.restore_statics(identifier, previous);
    }
    result
}

#[allow(clippy::too_many_arguments)]
fn stream_pieces(
    processor: &mut TextForgeProcessor,
    identifier: &str,
    input: impl Read,
    mode: ReadMode,
    chomp: bool,
    name: &str,
    output: &mut dyn Write,
    mut debug: Option<&mut (dyn Write + '_)>,
) -> Result<(), TextForgeError> {
    let (piece_name, hold) = match mode {
        ReadMode::Chunk(0) => {
            return Err(TextForgeError::new(
                TextForgeErrorCode::ZeroDivisionError(
                    "the chunk size must be at least 1 character".into(),
                ),
                Cow::Borrowed("txf"),
                Cow::Borrowed(""),
            ));
        }
        ReadMode::Chunk(_) => ("chunk", chomp),
        ReadMode::Line => ("line", false),
        ReadMode::All => ("text", chomp),
    };
    let write =
        |output: &mut dyn Write, text: &str| output.write_all(text.as_bytes()).map_err(write_error);
    let mut reader = PieceReader::new(input, mode, hold, name.to_owned());
    let mut index = 0;
    let mut ran = false;
    loop {
        let (range, content_end) = match reader.step() {
            Step::Piece(range, content_end) => (range, content_end),
            Step::End => break,
            Step::NeedInput => {
                // Results go out before waiting for more input, so a slow
                // input (`tail -f log | txf -r line …`) sees each result as
                // soon as its line is complete, while a fast one still writes
                // in large blocks.
                output.flush().map_err(write_error)?;
                reader.fill()?;
                continue;
            }
        };
        let (content, line_break) = reader.text[range].split_at(content_end);
        if mode != ReadMode::All {
            announce(debug.as_deref_mut(), piece_name, index)?;
        }
        let processed = run_piece(
            processor,
            identifier,
            Cow::Borrowed(content),
            debug.as_deref_mut(),
        )
        .map_err(|mut error| {
            if mode != ReadMode::All {
                error.instruction =
                    format!("input {piece_name} {} › {}", index + 1, error.instruction).into();
            }
            error
        })?;
        write(output, &processed)?;
        write(output, line_break)?;
        index += 1;
        ran = true;
    }
    // The whole input runs once even when it is empty, as in `process_input`.
    if mode == ReadMode::All && !ran {
        let processed = run_piece(processor, identifier, Cow::Borrowed(""), debug)?;
        write(output, &processed)?;
    }
    write(output, reader.final_break())?;
    output.flush().map_err(write_error)
}

fn write_error(error: std::io::Error) -> TextForgeError {
    TextForgeError::new(
        TextForgeErrorCode::FileWritingError(format!("cannot write the result: {error}").into()),
        Cow::Borrowed("txf"),
        Cow::Borrowed(""),
    )
}

#[cfg(test)]
mod tests;
