mod process_input_by_chunks_tests {
    use crate::{
        api::{TextForgeBuilderMethods, processor::TextForgeProcessor},
        cli::process_input_by_chunks,
        errors::TextForgeError,
    };

    #[test]
    fn it_works_correctly() -> Result<(), TextForgeError> {
        let mut processor = TextForgeProcessor::new();

        let id = processor
            .create_pipeline()
            .add_to_beginning("b")?
            .add_to_end("l")?
            .build()?;

        let input = "coxinha";
        let expected_output = "bcolbxilbnhlbal".to_string();
        let result = process_input_by_chunks(&mut processor, &id, input, 2, true)?;

        assert_eq!(result, expected_output, "It works correctly");
        Ok(())
    }
}

mod chunks_tests {
    use crate::cli::{ReadMode, stream::pieces};

    fn chunks(text: &str, size: usize) -> impl Iterator<Item = &str> {
        pieces(text, ReadMode::Chunk(size)).map(|(content, _)| content)
    }

    #[test]
    fn chunks_count_characters_and_keep_every_byte() {
        let cut = |text, size| chunks(text, size).collect::<Vec<_>>();
        assert_eq!(cut("abcdefg", 3), ["abc", "def", "g"]);
        assert_eq!(cut("abc", 3), ["abc"]);
        assert_eq!(cut("abc", 10), ["abc"]);
        assert_eq!(cut("é😀ab", 1), ["é", "😀", "a", "b"]);
        assert_eq!(cut("e\u{301}x", 1), ["e", "\u{301}", "x"]);
        // A CRLF stays whole (before: "ab\r" and "\ncd").
        assert_eq!(cut("ab\r\ncd", 3), ["ab\r\n", "cd"]);
        assert_eq!(cut("\r\n\r\n", 1), ["\r\n", "\r\n"]);
        assert_eq!(cut("a\rb", 2), ["a\r", "b"]);
        assert!(cut("", 4).is_empty());
        // One pass: a long text with small chunks is cut in linear time.
        let long = "ab".repeat(200_000);
        assert_eq!(chunks(&long, 1).count(), 400_000);
    }
}

mod process_input_line_by_line_tests {
    use crate::{
        api::{TextForgeBuilderMethods, processor::TextForgeProcessor},
        cli::process_input_line_by_line,
        errors::TextForgeError,
    };

    #[test]
    fn it_works_correctly() -> Result<(), TextForgeError> {
        let mut processor = TextForgeProcessor::new();

        let id = processor
            .create_pipeline()
            .add_to_beginning("b")?
            .add_to_end("l")?
            .build()?;

        let input = "coxinha\nlaranja";
        let expected_output = "bcoxinhal\nblaranjal".to_string();
        let result = process_input_line_by_line(&mut processor, &id, input, true)?;

        assert_eq!(result, expected_output, "It works correctly");
        Ok(())
    }
}

mod regression_tests {
    use crate::{
        api::{TextForgeBuilderMethods, processor::TextForgeProcessor},
        cli::{process_input_line_by_line, process_input_single_chunk},
        errors::TextForgeError,
    };

    /// Before 0.3.2 an empty input skipped the pipeline.
    #[test]
    fn an_empty_input_still_runs_the_pipeline() -> Result<(), TextForgeError> {
        let mut processor = TextForgeProcessor::new();
        let id = processor.create_pipeline().add_to_beginning("X")?.build()?;
        assert_eq!(
            process_input_single_chunk(&mut processor, &id, "", false)?,
            "X"
        );
        assert_eq!(
            process_input_line_by_line(&mut processor, &id, "", false)?,
            ""
        );
        Ok(())
    }

    /// Before 0.3.2 line mode turned `\r\n` into `\n` and dropped the last
    /// line break; CR and the Unicode terminators did not end a line.
    #[test]
    fn line_mode_keeps_every_line_break() -> Result<(), TextForgeError> {
        let mut processor = TextForgeProcessor::new();
        let id = processor.create_pipeline().add_to_beginning("X")?.build()?;
        for (input, expected) in [
            ("a\r\nb\r\n", "Xa\r\nXb\r\n"),
            ("a\nb", "Xa\nXb"),
            ("a\n\nb\n", "Xa\nX\nXb\n"),
            ("a\r\nb\n", "Xa\r\nXb\n"),
            ("a\rb\rc", "Xa\rXb\rXc"),
            ("a\u{2028}b\u{85}c\u{c}", "Xa\u{2028}Xb\u{85}Xc\u{c}"),
            ("a\r\r\nb", "Xa\rX\r\nXb"),
        ] {
            assert_eq!(
                process_input_line_by_line(&mut processor, &id, input, false)?,
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn line_mode_errors_name_the_input_line() -> Result<(), TextForgeError> {
        let mut processor = TextForgeProcessor::new();
        let id = processor.create_pipeline().delete_single(2)?.build()?;
        let error =
            process_input_line_by_line(&mut processor, &id, "abc\nab\n", false).unwrap_err();
        assert!(
            error.instruction.starts_with("input line 2 › "),
            "{error:?}"
        );
        Ok(())
    }
}

mod process_input_single_chunk_tests {
    use crate::{
        api::{TextForgeBuilderMethods, processor::TextForgeProcessor},
        cli::process_input_single_chunk,
        errors::TextForgeError,
    };

    #[test]
    fn it_works_correctly() -> Result<(), TextForgeError> {
        let mut processor = TextForgeProcessor::new();

        let id = processor
            .create_pipeline()
            .add_to_beginning("b")?
            .add_to_end("l")?
            .build()?;

        let input = "coxinha";
        let expected_output = "bcoxinhal".to_string();
        let result = process_input_single_chunk(&mut processor, &id, input, true)?;

        assert_eq!(result, expected_output, "It works correctly");
        Ok(())
    }
}
