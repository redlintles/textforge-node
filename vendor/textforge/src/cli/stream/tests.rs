use std::io::Read;

use super::*;
use crate::api::{
    TextForgeBuilderMethods,
    processor::{TextForgeProcessor, TextForgeProcessorMethods},
};

/// A reader that hands out at most `step` bytes per read, to put read
/// boundaries everywhere: inside characters, between `\r` and `\n`.
struct Trickle<'a> {
    bytes: &'a [u8],
    step: usize,
}

impl Read for Trickle<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let count = self.step.min(buffer.len()).min(self.bytes.len());
        buffer[..count].copy_from_slice(&self.bytes[..count]);
        self.bytes = &self.bytes[count..];
        Ok(count)
    }
}

fn read_all(
    text: &str,
    mode: ReadMode,
    hold: bool,
    step: usize,
) -> (Vec<(String, String)>, String) {
    let mut reader = PieceReader::new(
        Trickle {
            bytes: text.as_bytes(),
            step,
        },
        mode,
        hold,
        "the text".to_owned(),
    );
    let mut pieces = Vec::new();
    while let Some((content, line_break)) = reader.next_piece().unwrap() {
        pieces.push((content.to_owned(), line_break.to_owned()));
    }
    (pieces, reader.final_break().to_owned())
}

const TEXTS: [&str; 14] = [
    "",
    "a",
    "\n",
    "\r",
    "\r\n",
    "a\r\nb",
    "a\rb\r",
    "one\ntwo\r\nthree\rfour\u{2028}five\u{85}six\u{b}seven\u{c}",
    "é😀ab\r\ncd\r",
    "\n\n\r\r\n",
    "no break at the end",
    "🇧🇷👩🏽‍💻\r\n🇧🇷",
    "x\r",
    "ab\r\n",
];

#[test]
fn streamed_pieces_are_the_pieces_of_the_whole_text() {
    let modes = [
        ReadMode::Line,
        ReadMode::Chunk(1),
        ReadMode::Chunk(2),
        ReadMode::Chunk(3),
        ReadMode::Chunk(7),
    ];
    for text in TEXTS {
        for mode in modes {
            let expected: Vec<(String, String)> = pieces(text, mode)
                .map(|(c, b)| (c.to_owned(), b.to_owned()))
                .collect();
            for step in [1, 2, 3, 5, 64, 1 << 20] {
                let (got, final_break) = read_all(text, mode, false, step);
                assert_eq!(got, expected, "{text:?} {mode:?} step {step}");
                assert_eq!(final_break, "");
            }
        }
    }
}

#[test]
fn held_final_break_matches_chomp_in_memory() {
    for text in TEXTS {
        for size in [1, 2, 3, 7] {
            let (body, line_break) = split_final_newline(text);
            let expected: Vec<(String, String)> = pieces(body, ReadMode::Chunk(size))
                .map(|(c, b)| (c.to_owned(), b.to_owned()))
                .collect();
            for step in [1, 2, 3, 1 << 20] {
                let (got, final_break) = read_all(text, ReadMode::Chunk(size), true, step);
                assert_eq!(got, expected, "{text:?} size {size} step {step}");
                assert_eq!(final_break, line_break, "{text:?} size {size} step {step}");
            }
        }
    }
}

#[test]
fn pieces_longer_than_a_block() {
    let long = format!("{}\n{}", "é".repeat(200_000), "b".repeat(3));
    let (got, _) = read_all(&long, ReadMode::Line, false, 4096);
    assert_eq!(got.len(), 2);
    assert_eq!(got[0].0.chars().count(), 200_000);
    assert_eq!(got[1].0, "bbb");
    let (got, _) = read_all(&long, ReadMode::Chunk(150_000), false, 4096);
    assert_eq!(
        got.iter()
            .map(|(c, _)| c.chars().count())
            .collect::<Vec<_>>(),
        [150_000, 50_004]
    );
}

#[test]
fn invalid_utf8_is_an_error_with_its_position() {
    for step in [1, 3, 1 << 20] {
        let bytes = b"ok\nbad \xff here\n";
        let mut reader = PieceReader::new(
            Trickle { bytes, step },
            ReadMode::Line,
            false,
            "the input file `x`".to_owned(),
        );
        let mut error = None;
        loop {
            match reader.next_piece() {
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        let error = error.expect("invalid UTF-8 must fail");
        assert!(
            error.to_string().contains("invalid UTF-8 at byte 7"),
            "{error}"
        );
        assert!(error.to_string().contains("the input file `x`"), "{error}");
    }
    // A character cut off by the end of the input.
    let mut reader = PieceReader::new(&b"a\xc3"[..], ReadMode::Line, false, "x".to_owned());
    assert!(reader.next_piece().is_err());
}

fn stream_with(
    mode: ReadMode,
    chomp: bool,
    text: &str,
    step: usize,
) -> Result<String, TextForgeError> {
    let mut processor = TextForgeProcessor::new();
    let id = processor
        .create_pipeline()
        .add_to_beginning("<")
        .unwrap()
        .add_to_end(">")
        .unwrap()
        .build()
        .unwrap();
    let mut output = Vec::new();
    process_stream(
        &mut processor,
        &id,
        Trickle {
            bytes: text.as_bytes(),
            step,
        },
        mode,
        chomp,
        None,
        "the text",
        &mut output,
        None,
    )?;
    Ok(String::from_utf8(output).unwrap())
}

#[test]
fn stream_results_equal_the_whole_input_results() {
    for text in TEXTS {
        for mode in [
            ReadMode::Line,
            ReadMode::Chunk(1),
            ReadMode::Chunk(3),
            ReadMode::All,
        ] {
            for chomp in [false, true] {
                let mut processor = TextForgeProcessor::new();
                let id = processor
                    .create_pipeline()
                    .add_to_beginning("<")
                    .unwrap()
                    .add_to_end(">")
                    .unwrap()
                    .build()
                    .unwrap();
                // What txf did with the whole input in memory.
                let chomped = chomp && mode != ReadMode::Line;
                let (body, line_break) = if chomped {
                    split_final_newline(text)
                } else {
                    (text, "")
                };
                let expected = super::super::process_input(
                    &mut processor,
                    &id,
                    body.to_owned(),
                    mode,
                    None,
                    None,
                )
                .unwrap()
                    + line_break;
                for step in [1, 2, 1 << 20] {
                    assert_eq!(
                        stream_with(mode, chomped, text, step).unwrap(),
                        expected,
                        "{text:?} {mode:?} chomp {chomp} step {step}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_failing_piece_names_itself_after_the_earlier_results() {
    let mut processor = TextForgeProcessor::new();
    let id = processor.add_transform(vec![
        crate::text::reader::read_from_text("dlc 1 1;").unwrap(),
    ]);
    let mut output = Vec::new();
    let error = process_stream(
        &mut processor,
        &id,
        "abc\ncde\nf\nghi\n".as_bytes(),
        ReadMode::Line,
        false,
        None,
        "the text",
        &mut output,
        None,
    )
    .unwrap_err();
    assert!(error.instruction.starts_with("input line 3 ›"), "{error:?}");
    assert_eq!(output, b"ac\nce\n");
    let error = process_stream(
        &mut processor,
        &id,
        "a".as_bytes(),
        ReadMode::Chunk(0),
        false,
        None,
        "the text",
        &mut Vec::new(),
        None,
    )
    .unwrap_err();
    assert!(error.to_string().contains("at least 1 character"));
}

/// The output is flushed before each read, so a slow input (one line per
/// read, as a pipe fed by `tail -f`) sees each result as soon as its line is
/// complete.
#[test]
fn results_are_flushed_before_waiting_for_input() {
    use std::{cell::RefCell, rc::Rc};
    struct Slow {
        lines: Vec<&'static [u8]>,
        flushed: Rc<RefCell<Vec<u8>>>,
        seen: Vec<Vec<u8>>,
    }
    impl Read for Slow {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            self.seen.push(self.flushed.borrow().clone());
            if self.lines.is_empty() {
                return Ok(0);
            }
            let line = self.lines.remove(0);
            buffer[..line.len()].copy_from_slice(line);
            Ok(line.len())
        }
    }
    struct Output {
        pending: Vec<u8>,
        flushed: Rc<RefCell<Vec<u8>>>,
    }
    impl Write for Output {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.pending.extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            self.flushed.borrow_mut().append(&mut self.pending);
            Ok(())
        }
    }
    let flushed = Rc::new(RefCell::new(Vec::new()));
    let mut processor = TextForgeProcessor::new();
    let id = processor
        .create_pipeline()
        .to_uppercase_all()
        .unwrap()
        .build()
        .unwrap();
    let mut input = Slow {
        lines: vec![b"a\n", b"b\n"],
        flushed: Rc::clone(&flushed),
        seen: Vec::new(),
    };
    let mut output = Output {
        pending: Vec::new(),
        flushed: Rc::clone(&flushed),
    };
    process_stream(
        &mut processor,
        &id,
        &mut input,
        ReadMode::Line,
        false,
        None,
        "the text",
        &mut output,
        None,
    )
    .unwrap();
    // Read 1 gives "a\n", read 2 is asked after "A\n" went out, read 3 after "B\n".
    assert_eq!(
        input.seen,
        [b"".to_vec(), b"A\n".to_vec(), b"A\nB\n".to_vec()]
    );
    assert_eq!(*flushed.borrow(), b"A\nB\n");
}
