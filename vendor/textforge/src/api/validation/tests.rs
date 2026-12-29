use super::*;
use crate::errors::TextForgeErrorCode as Code;

fn check(source: &str) -> ValidationReport {
    validate_text(source, None)
}

/// `(line, severity, error name)` of every diagnostic.
fn summary(report: &ValidationReport) -> Vec<(Option<usize>, Severity, &'static str)> {
    report
        .diagnostics
        .iter()
        .map(|d| (d.line, d.severity, d.error.error_code.name()))
        .collect()
}

#[test]
fn a_correct_pipeline_has_no_diagnostics() {
    let report = check(
        "// comment\n\
         var n = 1;\n\
         val label = 'x';\n\
         ate ' {{label}} [[ n + 1 ]] <<count \"a\">>';\n\
         blk clean assoc tbs;\n\
         cblk clean;\n\
         rmapd m add 'a' 'b';\n\
         rmape m;\n\
         iter 3 times ate '[[__COUNTER__]]';\n\
         mutv n = 2;\n\
         eval 'n * 2' in doubled;\n\
         ate '{{doubled}} {{__LINES__}} {{__PIPELINE_NAME__}}';\n",
    );
    assert!(report.diagnostics.is_empty(), "{:#?}", report.diagnostics);
    assert!(report.is_valid());
    assert_eq!(report.instructions, 11);
}

#[test]
fn every_line_that_does_not_load_is_reported_not_only_the_first() {
    let report = check("tua;\nnope;\ndlc 0 x;\nate 'ok'\ntla;\n");
    assert_eq!(
        summary(&report),
        [
            (
                Some(2),
                Severity::Error,
                Code::TokenNotFound(String::new().into()).name()
            ),
            (Some(3), Severity::Error, "TextParsingError"),
            (Some(4), Severity::Error, "TextParsingError"),
        ]
    );
    // The instructions that load are counted.
    assert_eq!(report.instructions, 2);
    assert!(report.errors().all(|d| !d.error.instruction.is_empty()));
}

#[test]
fn literal_parameters_rejected_when_the_instruction_runs() {
    let report = check("raw '(' 'x';\nklm '[';\nraw 'ok' 'x';\n");
    let lines: Vec<_> = report.errors().map(|d| d.line).collect();
    assert_eq!(lines, [Some(1), Some(2)]);
    // A pattern that depends on a variable is not checked.
    assert!(check("var p = '(';\nraw '{{p}}' 'x';\n").is_valid());
}

#[test]
fn expressions_that_cannot_work() {
    let report =
        check("ate '[[ 1 + ]]';\nate '[[ 1 / 0 ]]';\nate '[[ 2.5 ]]';\nate '[[ 1 + 1 ]]';\n");
    assert_eq!(
        summary(&report),
        [
            (Some(1), Severity::Error, "InvalidExprError"),
            (Some(2), Severity::Error, "InvalidExprError"),
            (Some(3), Severity::Error, "InvalidExprError"),
        ]
    );
    let report = check("eval '1 +' in x;\n");
    assert_eq!(report.errors().count(), 1);
}

#[test]
fn unknown_functions_fail_with_their_line() {
    let report = check("tua;\nate '<<cuont \"a\">>';\n");
    assert_eq!(
        summary(&report),
        [(Some(2), Severity::Error, "FunctionNotFound")]
    );
    assert!(
        report.diagnostics[0]
            .error
            .to_string()
            .contains("did you mean `count`")
    );
}

#[test]
fn variables_never_defined_or_used_too_early_are_errors() {
    let report =
        check("ate '{{missing}}';\nate '[[ late + 1 ]]';\nvar late = 1;\nmutv other = 2;\n");
    assert_eq!(
        summary(&report),
        [
            (Some(1), Severity::Error, "VariableNotFound"),
            (Some(2), Severity::Error, "VariableNotFound"),
            (Some(4), Severity::Error, "VariableNotFound"),
        ]
    );
    // A variable read by a function argument too.
    assert_eq!(check("ate '<<count {{p}}>>';\n").errors().count(), 1);
    // `{{x}}` alone is a variable reference.
    assert_eq!(check("ate {{x}};\n").errors().count(), 1);
}

#[test]
fn reads_inside_blocks_are_not_checked_for_order() {
    // The block runs after `var x`, when `cblk` calls it.
    assert!(
        check("blk b assoc ate '{{x}}';\nvar x = 1;\ncblk b;\n")
            .diagnostics
            .is_empty()
    );
    // A variable never defined is an error even inside a block.
    assert_eq!(
        check("blk b assoc ate '{{x}}';\ncblk b;\n")
            .errors()
            .count(),
        1
    );
}

#[test]
fn counter_only_inside_iter() {
    assert!(check("iter 2 times ate '{{__COUNTER__}}';\n").is_valid());
    let report = check("ate '{{__COUNTER__}}';\n");
    assert_eq!(
        summary(&report),
        [(Some(1), Severity::Error, "VariableNotFound")]
    );
}

#[test]
fn computed_names_make_unknown_names_warnings() {
    let report = check("var p = 'a';\nvar {{p}}_x = 1;\nate '{{a_x}}';\n");
    assert_eq!(
        summary(&report),
        [(Some(3), Severity::Warning, "VariableNotFound")]
    );
}

#[test]
fn blocks_and_maps() {
    let report = check("cblk nope;\nrmape nope;\ncblk later;\nblk later assoc tua;\n");
    assert_eq!(
        summary(&report),
        [
            (Some(1), Severity::Error, "BlockNotFound"),
            (Some(2), Severity::Error, "InvalidParameters"),
            (Some(3), Severity::Error, "BlockNotFound"),
        ]
    );
}

#[test]
fn val_rules() {
    let report = check("val a = 1;\nval a = 2;\nvar a = 3;\nmutv a = 4;\n");
    assert_eq!(
        summary(&report),
        [
            (Some(2), Severity::Error, "NonMutableVariableError"),
            (Some(3), Severity::Error, "NonMutableVariableError"),
            (Some(4), Severity::Error, "NonMutableVariableError"),
        ]
    );
    // `val` in a loop that repeats fails on the second turn.
    assert_eq!(
        summary(&check("iter 3 times val v = 1;\n")),
        [(Some(1), Severity::Error, "NonMutableVariableError")]
    );
    assert!(check("iter 1 times val v = 1;\n").is_valid());
    assert!(check("iter 2 times var v = 1;\n").is_valid());
    // With a computed number of turns it may repeat: a warning.
    assert_eq!(
        summary(&check("var n = 2;\niter '[[n]]' times val v = 1;\n")),
        [(Some(2), Severity::Warning, "NonMutableVariableError")]
    );
}

#[test]
fn instructions_after_end_never_run() {
    let report = check("tua;\nend;\ntla;\ntbs;\n");
    assert_eq!(
        summary(&report),
        [(Some(3), Severity::Warning, "ValidationError")]
    );
    assert!(report.is_valid());
    // `end` inside a block or a loop stops only that.
    assert!(
        check("blk b assoc end;\ncblk b;\ntua;\n")
            .diagnostics
            .is_empty()
    );
}

#[test]
fn an_empty_pipeline_is_a_warning() {
    let report = check("// nothing\n\n");
    assert_eq!(
        summary(&report),
        [(None, Severity::Warning, "ValidationError")]
    );
    assert_eq!(report.instructions, 0);
}

#[test]
fn diagnostics_display_their_place() {
    let report = check("tua;\nate '{{x}}';\n");
    let text = report.diagnostics[0].to_string();
    assert!(text.starts_with("line 2: error["), "{text}");
    assert!(text.contains("] VariableNotFound:"), "{text}");
    assert!(text.contains("(in: ate '{{x}}';)"), "{text}");
}

#[cfg(feature = "test_access")]
#[test]
fn nothing_runs_while_validating() {
    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join("written.txt");
    let report = validate_text(&format!("wtf '{}';\n", target.display()), None);
    assert!(report.is_valid());
    assert!(!target.exists(), "validation wrote the file");
}

#[cfg(feature = "test_access")]
#[test]
fn files_text_and_joined_pipelines() {
    let directory = tempfile::tempdir().unwrap();
    let lib = directory.path().join("lib.textforge");
    std::fs::write(&lib, "tua;\n").unwrap();
    let main = directory.path().join("main.textforge");
    std::fs::write(&main, "ppjn 'lib.textforge';\nppjn 'missing.textforge';\n").unwrap();
    let report = validate_file(&main).unwrap();
    assert_eq!(summary(&report).len(), 1, "{:#?}", report.diagnostics);
    assert_eq!(report.diagnostics[0].line, Some(2));
    // A cycle.
    std::fs::write(&lib, "ppjn 'main.textforge';\n").unwrap();
    let report = validate_file(&main).unwrap();
    assert!(!report.is_valid());
    // A file that cannot be read is an error of the call, not of the pipeline.
    assert!(validate_file(&directory.path().join("nope.textforge")).is_err());
}

#[test]
fn registered_pipelines() {
    use crate::api::TextForgeBuilderMethods;
    use crate::api::processor::TextForgeProcessor;
    let mut processor = TextForgeProcessor::new();
    let id = processor
        .create_pipeline()
        .add_to_end("[[ 1 + ]]")
        .unwrap()
        .build()
        .unwrap();
    let report = processor.validate_pipeline(&id).unwrap();
    assert_eq!(report.errors().count(), 1);
    assert_eq!(report.diagnostics[0].instruction, Some(0));
    assert!(processor.validate_pipeline("nope").is_err());
}

#[cfg(feature = "test_access")]
#[test]
fn bytecode_pipelines() {
    use crate::api::processor::{TextForgeProcessor, TextForgeProcessorMethods};
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("p.textforgebc");
    let mut processor = TextForgeProcessor::new();
    let tokens = ["tua;", "raw '(' 'x';", "ate '{{x}}';", "var x = 1;"]
        .iter()
        .map(|line| crate::text::reader::read_from_text(line).unwrap())
        .collect();
    let id = processor.add_transform(tokens);
    processor.write_to_bytecode_file(&id, &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();

    let report = validate_bytecode(&bytes);
    let found: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| (d.instruction, d.severity, d.line))
        .collect();
    assert_eq!(
        found,
        [
            (Some(1), Severity::Error, None),
            (Some(2), Severity::Error, None),
        ]
    );
    assert_eq!(report.instructions, 4);
    // The same through validate_file, which recognizes the format.
    assert_eq!(validate_file(&path).unwrap().diagnostics.len(), 2);

    // A damaged instruction does not hide the next ones: corrupt the opcode of
    // the first instruction (bytes 20..28 are its size, 28..32 its opcode).
    let mut damaged = bytes.clone();
    damaged[28..32].copy_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    let report = validate_bytecode(&damaged);
    let instructions: Vec<_> = report.errors().map(|d| d.instruction).collect();
    assert_eq!(instructions, [Some(0), Some(1), Some(2)]);

    // Not bytecode at all, or cut short.
    assert!(!validate_bytecode(b"not bytecode").is_valid());
    assert!(!validate_bytecode(&bytes[..bytes.len() - 3]).is_valid());
}
