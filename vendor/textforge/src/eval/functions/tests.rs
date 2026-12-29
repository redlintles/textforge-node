use crate::{
    api::processor::{TextForgeProcessor, TextForgeProcessorMethods},
    errors::{TextForgeError, TextForgeErrorCode},
    text::reader::read_from_text,
};

/// Run a pipeline written as text (one instruction per line) on `input`.
fn run(pipeline: &str, input: &str) -> Result<String, TextForgeError> {
    let tokens = pipeline
        .lines()
        .map(read_from_text)
        .collect::<Result<Vec<_>, _>>()?;
    let mut processor = TextForgeProcessor::new();
    let id = processor.add_transform(tokens);
    processor.process_all(&id, input)
}

fn ok(pipeline: &str, input: &str) -> String {
    run(pipeline, input).unwrap_or_else(|error| panic!("{pipeline}: {error}"))
}

fn err(pipeline: &str, input: &str) -> TextForgeError {
    match run(pipeline, input) {
        Ok(output) => panic!("{pipeline} gave {output:?}"),
        Err(error) => error,
    }
}

/// What the call gives on `input`, appended to an empty text.
fn value(call: &str, input: &str) -> String {
    // `onck 0 0` would change the text; read the value through a variable.
    let pipeline = format!("var v = '{call}';\ndlc 0 999999;\nate {{{{v}}}};");
    if input.is_empty() {
        // `dlc` fails on empty text; the variable alone is enough.
        let pipeline = format!("var v = '{call}';\nate {{{{v}}}};");
        return ok(&pipeline, input);
    }
    ok(&pipeline, input)
}

#[test]
fn extraction_functions_follow_the_section_instructions() {
    let text = "ab🍌é\nline two\r\nthree";
    assert_eq!(value("<<getck 2 3>>", text), "🍌é");
    assert_eq!(value("<<getck 2 999>>", "abcd"), "cd");
    assert_eq!(value("<<getln 0>>", text), "ab🍌é");
    assert_eq!(value("<<getln 1>>", text), "line two");
    assert_eq!(value("<<getln 2>>", text), "three");
    assert_eq!(value("<<getlni 1 2>>", text), "line two\r\nthree");
    assert_eq!(value("<<getlni 1 99>>", text), "line two\r\nthree");
    // The same rules as onck/onln: a missing start is an error.
    assert!(matches!(
        err("var v = '<<getck 9 9>>';", "abc").error_code,
        TextForgeErrorCode::IndexOutOfRange(_)
    ));
    assert!(matches!(
        err("var v = '<<getln 3>>';", text).error_code,
        TextForgeErrorCode::IndexOutOfRange(_)
    ));
    assert!(
        err("var v = '<<getck 3 1>>';", "abcd")
            .to_string()
            .contains("start")
    );
}

#[test]
fn pattern_functions() {
    let text = "id=7 id=42\nERROR one\nok\nERROR two";
    assert_eq!(value(r#"<<count "ERROR">>"#, text), "2");
    assert_eq!(value(r#"<<count "\d+">>"#, text), "2");
    assert_eq!(value(r#"<<getpt "\d+">>"#, text), "7");
    assert_eq!(value(r#"<<getpt "\d+" 1>>"#, text), "42");
    assert_eq!(value(r#"<<getgp "id=(\d+)" 1 1>>"#, text), "42");
    assert_eq!(value(r#"<<getgp "id=(?P<n>\d+)" n>>"#, text), "7");
    assert_eq!(value(r#"<<findpt "ERROR">>"#, text), "11");
    assert_eq!(value(r#"<<rfindpt "ERROR">>"#, text), "24");
    assert_eq!(value(r#"<<findln "^ok$">>"#, text), "2");
    assert_eq!(value(r#"<<countln "ERROR">>"#, text), "2");
    assert_eq!(value(r#"<<count "x">>"#, ""), "0");
    // Character indices, not bytes.
    assert_eq!(value(r#"<<findpt "x">>"#, "é🍌x"), "2");
}

#[test]
fn searches_without_a_match_give_false() {
    assert_eq!(value(r#"<<findpt "z">>"#, "abc"), "false");
    assert_eq!(value(r#"<<rfindpt "z">>"#, "abc"), "false");
    assert_eq!(value(r#"<<findln "z">>"#, "a\nb"), "false");
    assert_eq!(value(r#"<<getpt "z">>"#, "abc"), "false");
    assert_eq!(value(r#"<<getpt "a" 5>>"#, "aa"), "false");
    assert_eq!(value(r#"<<findpt "c">>"#, "abc"), "2");
    // `false` is a boolean: it can be tested in an expression.
    assert_eq!(value(r#"[[ <<findpt "z">> == false ]]"#, "abc"), "true");
    // Where an integer is needed, `false` is a type error that says why.
    let error = err(r#"onln <<findln "z">> apply tua;"#, "a\nb");
    assert!(
        matches!(
            error.error_code,
            TextForgeErrorCode::IncompatibleTypeError(_)
        ),
        "{error:?}"
    );
    assert!(error.to_string().contains("nothing matches"), "{error}");
    assert!(matches!(
        err(r#"ate '[[ <<findpt "z">> + 1 ]]';"#, "abc").error_code,
        TextForgeErrorCode::IncompatibleTypeError(_)
    ));
    assert_eq!(ok(r#"tryi dlc <<findpt "z">> 0;"#, "ab"), "ab");
}

#[test]
fn group_errors() {
    let error = err(r#"var v = '<<getgp "(a)" 2>>';"#, "a");
    assert!(error.to_string().contains("no group `2`"), "{error}");
    // A group that took no part in the match found nothing: false.
    assert_eq!(value(r#"<<getgp "(a)|(b)" 2>>"#, "a"), "false");
    assert_eq!(value(r#"<<getgp "(a)" 1 3>>"#, "a"), "false");
}

#[test]
fn measures_follow_the_rules_of_lines_and_words() {
    let text = "a b\r\nccc\rb  b\n";
    assert_eq!(value("<<words>>", text), "5");
    assert_eq!(value("<<lines>>", text), "3");
    assert_eq!(value("<<chars>>", "é🍌"), "2");
    assert_eq!(value("<<bytes>>", "é🍌"), "6");
    assert_eq!(value("<<maxlnlen>>", text), "4");
    assert_eq!(value("<<uniqln>>", "a\nb\na"), "2");
    assert_eq!(value("<<lines>>", ""), "0");
    assert_eq!(value("<<maxlnlen>>", ""), "0");
    // The same values as the built-in variables.
    assert_eq!(
        ok(
            "ate ' <<lines>> {{__LINES__}} <<chars>> {{__LEN_CHARS__}}';",
            "a\u{2028}b"
        ),
        "a\u{2028}b 2 2 3 3"
    );
}

#[test]
fn predicates_give_booleans() {
    assert_eq!(value(r#"<<has "an">>"#, "banana"), "true");
    assert_eq!(value(r#"<<has "x">>"#, "banana"), "false");
    assert_eq!(value(r#"<<startswith "ba">>"#, "banana"), "true");
    assert_eq!(value(r#"<<startswith "na">>"#, "banana"), "false");
    assert_eq!(value(r#"<<endswith "na">>"#, "banana"), "true");
    assert_eq!(value(r#"<<endswith "a|x">>"#, "banana"), "true");
    assert_eq!(value("<<isempty>>", ""), "true");
    // Booleans in expressions.
    assert_eq!(
        value(r#"[[ <<has "a">> && <<count "a">> > 2 ]]"#, "banana"),
        "true"
    );
    assert_eq!(
        value(r#"[[ if(<<has "z">>, "yes", "no") ]]"#, "banana"),
        "no"
    );
}

#[test]
fn boolean_variables_are_booleans_in_expressions() {
    assert_eq!(
        ok(
            "var ok = '[[ 1 < 2 ]]';\nate ' {{ok}} [[ !ok ]] [[ ok && true ]]';",
            "x"
        ),
        "x true false true"
    );
    // A boolean where a number is needed is an error, not 1 or 0.
    let error = err("var b = '[[ 1 < 2 ]]';\ndlc 0 '{{b}}';", "abc");
    assert!(matches!(
        error.error_code,
        TextForgeErrorCode::IncompatibleTypeError(_)
    ));
}

#[test]
fn calls_in_expressions_and_numeric_parameters() {
    assert_eq!(
        ok(r#"ate ' [[ <<count "a">> * 10 ]]';"#, "banana"),
        "banana 30"
    );
    assert_eq!(
        ok(r#"onln <<findln "b">> apply tbs;"#, "a\n  b  \nc"),
        "a\nb\nc"
    );
    assert_eq!(ok(r#"dlc 0 '<<findpt ",">>';"#, "ab,cd"), "cd");
    // Text where a number is needed.
    let error = err(r#"dlc 0 '<<getck 0 0>>';"#, "abc");
    assert!(matches!(
        error.error_code,
        TextForgeErrorCode::IncompatibleTypeError(_)
    ));
    // A call inside a quoted text of an expression is text.
    assert_eq!(ok(r#"ate '[[ "<<words>>" ]]';"#, "a b"), "a b<<words>>");
}

#[test]
fn unquoted_calls_in_a_pipeline_line() {
    // Spaces and quotes inside << >> stay in one word, as in [[ ]].
    assert_eq!(ok(r#"ate <<count "a b">>;"#, "a b a b"), "a b a b2");
    assert_eq!(
        ok(
            r#"var n = <<count "a">>;
ate {{n}};"#,
            "aa"
        ),
        "aa2"
    );
}

#[test]
fn nested_calls_and_variables_in_arguments() {
    assert_eq!(
        ok(r#"ate ' <<getck 0 <<findpt ",">>>>';"#, "ab,cd"),
        "ab,cd ab,"
    );
    assert_eq!(
        ok("var p = 'na';\nate ' <<count {{p}}>>';", "banana"),
        "banana 2"
    );
    // A variable's value is one argument, even with spaces in it.
    assert_eq!(
        ok("var p = 'a b';\nate ' <<count {{p}}>>';", "a b a b"),
        "a b a b 2"
    );
    assert_eq!(ok("ate ' <<getln [[ 0 + 1 ]]>>';", "a\nb"), "a\nb b");
}

#[test]
fn inside_sections_functions_see_the_section() {
    assert_eq!(
        ok("onln 1 apply ate ' <<chars>>';", "abc\nde\nf"),
        "abc\nde 2\nf"
    );
    assert_eq!(ok("onck 0 1 apply ate '<<getck 1 1>>';", "abcd"), "abbcd");
}

#[test]
fn quoting_rules_of_arguments() {
    assert_eq!(ok(r#"ate ' <<count "\t">>';"#, "a\tb\t"), "a\tb\t 2");
    // Single quotes keep `\t` for the regex, which reads it as a tab.
    assert_eq!(ok(r#"ate " <<count 'a\\tb'>>";"#, "a\tb"), "a\tb 1");
    // A control escape outside quotes is an error, as in a pipeline line.
    let error = err(r"ate ' <<count \t>>';", "x");
    assert!(matches!(
        error.error_code,
        TextForgeErrorCode::TextParsingError(_)
    ));
    // A line break inside quotes is fine; outside them it is an error.
    assert_eq!(ok("ate \" <<count \\\"\\n\\\">>\";", "a\nb\n"), "a\nb\n 2");
    let error = err("ate \" <<count \\n>>\";", "x");
    assert!(matches!(
        error.error_code,
        TextForgeErrorCode::TextParsingError(_)
    ));
}

#[test]
fn text_that_only_looks_like_a_call_is_kept() {
    for written in [
        ">>", "<<", "<<<", "<< x >>", "a << b", "<<1>>", "<<a-b>>", "x>>y", "<<open",
    ] {
        assert_eq!(ok(&format!("ate '{written}';"), ""), written, "{written}");
    }
    assert_eq!(ok(r"ate '\<<words>>';", "a"), "a<<words>>");
    assert_eq!(ok("ate '<<<words>>';", "a b"), "a b<2");
}

#[test]
fn unknown_functions_and_wrong_arity_fail_when_loading() {
    let error = read_from_text(r#"ate '<<cuont "a">>';"#)
        .map(|_| ())
        .unwrap_err();
    assert!(matches!(
        error.error_code,
        TextForgeErrorCode::FunctionNotFound(_)
    ));
    assert!(
        error.to_string().contains("did you mean `count`"),
        "{error}"
    );
    assert!(
        error.instruction.contains("ate"),
        "the line is named: {error:?}"
    );

    let error = read_from_text("ate '<<getck 1>>';")
        .map(|_| ())
        .unwrap_err();
    assert!(matches!(
        error.error_code,
        TextForgeErrorCode::FunctionArityError(_)
    ));
    assert!(error.to_string().contains("getck <start> <end>"), "{error}");

    // Inside an expression and nested calls too.
    assert!(read_from_text("ate '[[ <<nope>> + 1 ]]';").is_err());
    assert!(read_from_text("ate '<<getck 0 <<nope>>>>';").is_err());
    // Invalid literal arguments.
    assert!(read_from_text(r#"ate '<<count "(">>';"#).is_err());
    assert!(read_from_text("ate '<<getln x>>';").is_err());
    // A call inside a nested instruction.
    assert!(read_from_text("iter 2 ate '<<nope>>';").is_err());
}

#[test]
fn builder_pipelines_are_checked_on_build() {
    use crate::api::TextForgeBuilderMethods;
    let mut processor = TextForgeProcessor::new();
    let built = processor
        .create_pipeline()
        .add_to_end("<<nope>>")
        .and_then(|builder| builder.build());
    assert!(built.is_err());
}

#[test]
fn repeated_calls_are_computed_once_per_parameter() {
    // The same call twice in one parameter; different calls are kept apart.
    assert_eq!(
        ok(
            r#"ate ' <<count "a">> <<count "a">> <<count "b">>';"#,
            "aab"
        ),
        "aab 2 2 1"
    );
    assert_eq!(
        ok(
            "var x = 0;\nate ' <<getck {{x}} 0>> <<getck {{x}} 1>>';",
            "ab"
        ),
        "ab a ab"
    );
}

#[cfg(feature = "test_access")]
#[test]
fn calls_survive_bytecode_as_written() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("calls.textforgebc");
    let mut processor = TextForgeProcessor::new();
    let tokens = vec![read_from_text(r#"ate ' <<count "a">> [[ <<words>> + 1 ]]';"#).unwrap()];
    let id = processor.add_transform(tokens);
    processor.write_to_bytecode_file(&id, &path).unwrap();
    let reread = processor.read_from_bytecode_file(&path).unwrap();
    assert_eq!(processor.process_all(&reread, "a a").unwrap(), "a a 2 3");
    assert_eq!(
        processor.get_text_transform_vec(&reread).unwrap(),
        vec![r#"ate ' <<count "a">> [[ <<words>> + 1 ]]';"#.to_owned() + "\n"]
    );
}

#[test]
fn every_function_is_documented() {
    let guide = include_str!("../../../docs/functions.md");
    for function in super::FUNCTIONS {
        assert!(
            guide.contains(&format!("`{}`", function.signature())),
            "docs/functions.md does not list `{}`",
            function.signature()
        );
    }
}

#[test]
fn edit_distance() {
    assert_eq!(super::edit_distance("cuont", "count"), 2);
    assert_eq!(super::edit_distance("", "abc"), 3);
    assert_eq!(super::edit_distance("getln", "getln"), 0);
}

#[test]
fn booleans_are_a_type_of_their_own() {
    // A boolean stored from an expression, a predicate or `eval`.
    assert_eq!(
        ok(
            "var b = '[[ 1 < 2 ]]';\nvar h = '<<has \"z\">>';\neval '1 == 1' in e;\nate ' [[ b && !h && e ]]';",
            "x"
        ),
        "x true"
    );
    // Read as text, a boolean is `true` or `false`.
    assert_eq!(
        ok("var b = '[[ 1 > 2 ]]';\nate ' {{b}}!';", "x"),
        "x false!"
    );
    // A variable read alone keeps the boolean, also nested and through `{{ }}`.
    assert_eq!(
        ok(
            "var b = '[[ 1 < 2 ]]';\nvar c = {{b}};\ntryi var d = '{{c}}';\nate ' [[ !d ]]';",
            "x"
        ),
        "x false"
    );
    // The text `true` stays text: it is not a boolean in an expression.
    assert_eq!(
        ok("var t = 'true';\nate ' [[ t == \"true\" ]]';", "x"),
        "x true"
    );
    assert!(matches!(
        err("var t = 'true';\nate '[[ t && true ]]';", "x").error_code,
        TextForgeErrorCode::IncompatibleTypeError(_)
    ));
    // A boolean is never a number.
    assert!(matches!(
        err("var b = '[[ 1 < 2 ]]';\ndlc {{b}} 0;", "abc").error_code,
        TextForgeErrorCode::IncompatibleTypeError(_)
    ));
    assert!(matches!(
        err("var b = '[[ 1 < 2 ]]';\ndlc '[[ b ]]' 0;", "abc").error_code,
        TextForgeErrorCode::IncompatibleTypeError(_)
    ));
    // Text around it makes the parameter text.
    assert_eq!(
        ok(
            "var s = 'is [[ 1 < 2 ]]';\nate ' [[ s == \"is true\" ]]';",
            "x"
        ),
        "x true"
    );
}

#[cfg(all(feature = "bytecode", feature = "test_access"))]
#[test]
fn booleans_survive_bytecode() {
    let tokens = "var b = '[[ 1 < 2 ]]';\nate ' [[ !b ]]';"
        .lines()
        .map(read_from_text)
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let mut processor = TextForgeProcessor::new();
    let id = processor.add_transform(tokens);
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("b.textforgebc");
    processor.write_to_bytecode_file(&id, &path).unwrap();
    let mut again = TextForgeProcessor::new();
    let loaded = again.read_from_bytecode_file(&path).unwrap();
    assert_eq!(again.process_all(&loaded, "x").unwrap(), "x false");
}
