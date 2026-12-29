//! Independent processor/error oracle. Run scripts/generate-processor-reference.py.
//! Production adapters never enable test-reference or use core internals.
use textforge::api::{
    TextForgeBuilderMethods,
    portable::{self, Argument, BindingError, ErrorStage, InstructionSpec, PipelinePlan},
    processor::{TextForgeProcessor, TextForgeProcessorMethods},
};
use textforge::errors::TextForgeError;

fn hex(text: &str) -> String {
    text.as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
/// Every field the Node.js TextForgeError carries, from a portable or a core error.
struct Fields {
    code: u16,
    stage: ErrorStage,
    message: String,
    instruction: String,
    input: String,
    kind: String,
    cause: Option<String>,
    hint: Option<String>,
    ignorable: bool,
    report: String,
}
impl From<BindingError> for Fields {
    fn from(e: BindingError) -> Self {
        Fields {
            code: e.code,
            stage: e.stage,
            message: e.message,
            instruction: e.instruction,
            input: e.input,
            kind: e.details.kind.clone(),
            cause: e.details.cause.clone(),
            hint: e.details.hint.clone(),
            ignorable: e.details.ignorable,
            report: e.details.report.clone(),
        }
    }
}
fn optional(value: &Option<String>) -> String {
    value.as_deref().map_or_else(|| "-".to_owned(), hex)
}
fn record<E: Into<Fields>>(name: &str, result: Result<String, E>) {
    match result.map_err(Into::into) {
        Ok(text) => println!("REF\t{name}\tok\t{}", hex(&text)),
        Err(e) => println!(
            "REF\t{name}\terror\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            e.code,
            e.stage,
            hex(&e.message),
            hex(&e.instruction),
            hex(&e.input),
            hex(&e.kind),
            optional(&e.cause),
            optional(&e.hint),
            e.ignorable,
            hex(&e.report),
        ),
    }
}
/// The fields `BindingError` takes from a core error (independently of the adapter).
fn core_error(stage: ErrorStage, e: TextForgeError) -> Fields {
    Fields {
        stage,
        code: e.error_code.get_error_code(),
        message: e.error_code.message().to_string(),
        kind: e.error_code.name().to_owned(),
        cause: e.cause().map(str::to_owned),
        hint: e.error_code.hint().map(str::to_owned),
        ignorable: e.is_ignorable(),
        report: e.report().color(false).to_string(),
        instruction: e.instruction.into_owned(),
        input: e.input.into_owned(),
    }
}
/// Validation report as text: a summary line, then one line per diagnostic.
/// `validationText` in ts/tests/parity.test.ts writes the same from JavaScript.
fn validation(report: textforge::api::validation::ValidationReport) -> String {
    let position = |value: Option<usize>| value.map_or_else(|| "-".to_owned(), |v| v.to_string());
    let mut text = format!("{} {}", report.is_valid(), report.instructions);
    for diagnostic in report.diagnostics {
        let error = core_error(ErrorStage::Validation, diagnostic.error);
        text += &format!(
            "\n{}|{}|{}|{}|{}|{}|{}|{}|{}",
            diagnostic.severity,
            position(diagnostic.line),
            position(diagnostic.instruction),
            error.code,
            error.kind,
            error.message,
            error.instruction,
            error.input,
            error.report
        );
    }
    text
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(
        std::env::args()
            .nth(1)
            .ok_or("expected temporary directory")?,
    );
    let mut core = TextForgeProcessor::new();
    let id = core
        .create_pipeline()
        .add_to_beginning("🍌")?
        .add_to_end("é")?
        .build()?;
    for (name, input) in [("unicode", "e\u{301}\0"), ("empty", "")] {
        record(
            name,
            core.process_all(&id, input)
                .map_err(|e| core_error(ErrorStage::Execution, e)),
        );
    }
    record(
        "missing_id",
        core.process_all("missing", "x")
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    record(
        "missing_snapshot",
        core.get_transform_vec("missing")
            .map(|v| v.len().to_string())
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    record(
        "missing_remove",
        core.remove_transform("missing")
            .map(|()| String::new())
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    let missing_var = core
        .create_pipeline()
        .repeat(textforge::api::get_var("missing"))?
        .build()?;
    record(
        "missing_variable",
        core.process_all(&missing_var, "é")
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    let invalid_regex = core.create_pipeline().remove_pattern("[")?.build()?;
    record(
        "invalid_regex",
        core.process_all(&invalid_regex, "é")
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    let mut plan = PipelinePlan::new();
    record(
        "unknown",
        plan.add(InstructionSpec::new("unknown".into(), vec![]))
            .map(|()| String::new()),
    );
    plan.add(InstructionSpec::new("atb".into(), vec![]))?;
    record("arity", plan.compile().map(|_| String::new()));
    let mut typed = PipelinePlan::new();
    typed.add(InstructionSpec::new(
        "atb".into(),
        vec![Argument::Number(1)],
    ))?;
    record("parameter_type", typed.compile().map(|_| String::new()));
    let text_path = dir.join("pipeline.textforge");
    std::fs::write(&text_path, "")?;
    core.write_pipeline_to_file(&id, &text_path)?;
    record(
        "persistence_missing",
        core.write_pipeline_to_file("missing", &text_path)
            .map(|()| String::new())
            .map_err(|e| core_error(ErrorStage::Persistence, e)),
    );
    let restored = core.get_pipeline_from_file(&text_path)?;
    record(
        "text_roundtrip",
        core.process_all(&restored, "x")
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    let byte_path = dir.join("pipeline.textforgebc");
    std::fs::write(&byte_path, "")?;
    core.write_to_bytecode_file(&id, &byte_path)?;
    let restored = core.read_from_bytecode_file(&byte_path)?;
    record(
        "bytecode_roundtrip",
        core.process_all(&restored, "x")
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    let options = textforge::api::TextBufferOptions::new(1, &dir);
    record(
        "buffered",
        core.process_all_buffered(&id, textforge::api::TextBuffer::from_text("x", options)?)
            .and_then(|b| b.into_string())
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    let mut watchers = textforge::watchers::WatcherList::new();
    watchers.set_watcher(
        "size",
        textforge::watchers::default_watchers::current_len_chars,
    );
    watchers.schedule_watcher("size", textforge::watchers::ExecutionWindows::All)?;
    let report = dir.join("report.json");
    record(
        "watched",
        core.process_all_with_watchers(&id, "x", &mut watchers, &report)
            .map_err(|e| core_error(ErrorStage::Execution, e)),
    );
    record::<Fields>("report", Ok(std::fs::read_to_string(report)?));
    let mut observers = portable::Observers::new();
    observers.set(
        "bad".into(),
        Box::new(|_: portable::Observation| Err("Error: boom".into())),
    );
    observers.schedule_all("bad")?;
    let mut processor = portable::PortableProcessor::new();
    let id = processor.add_transform(vec![InstructionSpec::new(
        "atb".into(),
        vec![Argument::Text("🍌".into())],
    )])?;
    record(
        "callback_error",
        processor.process_all_with_watchers(
            &id,
            "x",
            &mut observers,
            &portable::FilePath::from_text(
                dir.join("failed.json")
                    .to_str()
                    .ok_or("temporary path is not Unicode")?
                    .to_owned(),
            ),
        ),
    );
    record(
        "builtin_error",
        observers
            .set_builtin("x".into(), "missing")
            .map(|()| String::new()),
    );
    let mut sent = false;
    let options = portable::BufferOptions {
        memory_threshold: 1,
        spill_directory: portable::FilePath::from_text(
            dir.to_str()
                .ok_or("temporary path is not Unicode")?
                .to_owned(),
        ),
    };
    record(
        "invalid_utf8",
        portable::PortableBuffer::from_reader(
            Box::new(move |_| {
                if sent {
                    Ok(vec![])
                } else {
                    sent = true;
                    Ok(vec![0xff])
                }
            }),
            options,
        )
        .map(|_| String::new()),
    );
    // BEGIN GENERATED LINE ERROR ORACLE
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().append_line("x\ny")?.build()?;
        record(
            "line_append_line_multiline",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().prepend_line("x\ny")?.build()?;
        record(
            "line_prepend_line_multiline",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().insert_line(1, "x\ny")?.build()?;
        record(
            "line_insert_line_multiline",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().replace_line(1, "x\ny")?.build()?;
        record(
            "line_replace_line_multiline",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().keep_lines_matching("[")?.build()?;
        record(
            "line_keep_lines_matching_regex",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .delete_lines_matching("[")?
            .build()?;
        record(
            "line_delete_lines_matching_regex",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_line(0)?.build()?;
        record(
            "line_delete_line_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_line(100)?.build()?;
        record(
            "line_delete_line_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_lines_after(0)?.build()?;
        record(
            "line_delete_lines_after_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_lines_after(100)?.build()?;
        record(
            "line_delete_lines_after_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_lines_before(0)?.build()?;
        record(
            "line_delete_lines_before_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_lines_before(100)?.build()?;
        record(
            "line_delete_lines_before_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().insert_line(0, "x")?.build()?;
        record(
            "line_insert_line_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().insert_line(100, "x")?.build()?;
        record(
            "line_insert_line_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().replace_line(0, "x")?.build()?;
        record(
            "line_replace_line_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().replace_line(100, "x")?.build()?;
        record(
            "line_replace_line_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().select_lines(0, 1)?.build()?;
        record(
            "line_select_lines_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().select_lines(1, 100)?.build()?;
        record(
            "line_select_lines_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().select_lines(2, 1)?.build()?;
        record(
            "line_select_lines_inverted",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .delete_lines_interval(0, 1)?
            .build()?;
        record(
            "line_delete_lines_interval_zero",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .delete_lines_interval(1, 100)?
            .build()?;
        record(
            "line_delete_lines_interval_missing",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .delete_lines_interval(2, 1)?
            .build()?;
        record(
            "line_delete_lines_interval_inverted",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_line(2)?.build()?;
        record(
            "line_delete_line_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_lines_after(2)?.build()?;
        record(
            "line_delete_lines_after_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().delete_lines_before(2)?.build()?;
        record(
            "line_delete_lines_before_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().insert_line(2, "x")?.build()?;
        record(
            "line_insert_line_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().replace_line(2, "x")?.build()?;
        record(
            "line_replace_line_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native.create_pipeline().select_lines(2, 3)?.build()?;
        record(
            "line_select_lines_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .delete_lines_interval(2, 3)?
            .build()?;
        record(
            "line_delete_lines_interval_past_end",
            native
                .process_all(&id, "a\nb")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    // END GENERATED LINE ERROR ORACLE
    // TextForge 0.4.0: error details of a running instruction, safety limits, names.
    {
        let mut plan = PipelinePlan::new();
        plan.add(InstructionSpec::new(
            "iter".into(),
            vec![
                Argument::Number(2),
                Argument::Instruction(Box::new(InstructionSpec::new(
                    "dls".into(),
                    vec![Argument::Text("[[__COUNTER__ + 8]]".into())],
                ))),
            ],
        ))?;
        record("execution_details", plan.compile()?.process("abc"));
    }
    {
        let mut profile = textforge::api::ExecutionProfile::balanced();
        profile.limits.max_generated_bytes = Some(8);
        let mut native = TextForgeProcessor::new().with_profile(profile);
        let id = native.create_pipeline().repeat(3)?.build()?;
        record(
            "limit_exceeded",
            native
                .process_all(&id, "abc")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    {
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .add_to_end("@{{__PIPELINE_NAME__}}")?
            .build()?;
        native.set_pipeline_name(&id, "cleanup")?;
        record(
            "pipeline_name",
            native
                .process_all(&id, "run")
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
        record(
            "pipeline_name_missing",
            native
                .pipeline_name("missing")
                .map(str::to_owned)
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
    }
    // TextForge 0.5.0: validation without running, and the function catalog.
    {
        use textforge::api::validation::{validate_bytecode, validate_text};
        let sources = [
            ("valid", "var n = 1;\nate ' [[ n + 1 ]] <<count \"a\">>';\n"),
            ("empty", ""),
            (
                "problems",
                "// é🍌\nunknown;\nraw '(' 'x';\nate '{{missing}}';\nate '[[ 1 / 0 ]]';\n\
                 ate '<<cuont \"a\">>';\nate '<<count>>';\ncblk nope;\nate '{{later}}';\n\
                 var later = 1;\nend;\ntua;\n",
            ),
        ];
        for (name, source) in sources {
            record::<Fields>(
                &format!("validate_text_{name}"),
                Ok(validation(validate_text(source, None))),
            );
        }
        let mut native = TextForgeProcessor::new();
        let id = native
            .create_pipeline()
            .val("n", 1)?
            .val("n", 2)?
            .remove_pattern("[")?
            .add_to_end("{{missing}}")?
            .build()?;
        record::<Fields>(
            "validate_pipeline",
            Ok(validation(native.validate_pipeline(&id)?)),
        );
        let path = dir.join("invalid.textforgebc");
        native.write_to_bytecode_file(&id, &path)?;
        record::<Fields>(
            "validate_bytecode",
            Ok(validation(validate_bytecode(&std::fs::read(&path)?))),
        );
        record::<Fields>(
            "validate_bytecode_invalid",
            Ok(validation(validate_bytecode(b"not bytecode"))),
        );
        record(
            "validate_pipeline_missing",
            native
                .validate_pipeline("missing")
                .map(validation)
                .map_err(|error| core_error(ErrorStage::Execution, error)),
        );
        let catalog: Vec<String> = portable::PortableProcessor::function_names()
            .iter()
            .filter_map(|name| portable::PortableProcessor::function_signature(name))
            .collect();
        record::<Fields>("function_signatures", Ok(catalog.join("\n")));
    }
    Ok(())
}
