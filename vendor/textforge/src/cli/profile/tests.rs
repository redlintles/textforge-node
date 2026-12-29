use super::*;
use crate::api::ExecutionProfile;
use std::path::PathBuf;

struct Directory(PathBuf);
impl Directory {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("txf-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Directory(path)
    }
    fn rc(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn without_files_or_flags_the_profile_is_balanced() {
    let directory = Directory::new("none");
    let resolved = resolve_profile(&ProfileOptions::default(), &directory.0).unwrap();
    assert_eq!(resolved.profile, ExecutionProfile::balanced());
    assert_eq!(resolved.preset_source, ProfileSource::Default);
    assert!(
        resolved
            .describe()
            .starts_with("profile: balanced (default)\n")
    );
}

#[test]
fn flags_beat_the_config_file_which_beats_the_local_rc() {
    let directory = Directory::new("precedence");
    let local = directory.rc(
        ".txfrc",
        r#"{"version": 1, "profile": "low-memory", "overrides": {"spool_threshold": "8KiB"}}"#,
    );
    let explicit = directory.rc("other.json", r#"{"version": 1, "profile": "fast"}"#);

    let resolved = resolve_profile(&ProfileOptions::default(), &directory.0).unwrap();
    assert_eq!(resolved.preset, "low-memory");
    assert_eq!(resolved.profile.spool_threshold, 8192);
    assert_eq!(
        resolved.spool_threshold_source,
        ProfileSource::File(local.clone())
    );

    // --config replaces the local file entirely (no merging).
    let options = ProfileOptions {
        config: Some(explicit.clone()),
        ..Default::default()
    };
    let resolved = resolve_profile(&options, &directory.0).unwrap();
    assert_eq!(resolved.profile, ExecutionProfile::fast());
    assert_eq!(resolved.preset_source, ProfileSource::File(explicit));

    // Flags win, value by value.
    let options = ProfileOptions {
        profile: Some("fast".into()),
        ..Default::default()
    };
    let resolved = resolve_profile(&options, &directory.0).unwrap();
    assert_eq!(resolved.preset_source, ProfileSource::Flag);
    assert_eq!(resolved.profile.spool_threshold, 8192, "file override kept");
    let options = ProfileOptions {
        spool_threshold: Some("2MiB".into()),
        no_rc: true,
        ..Default::default()
    };
    let resolved = resolve_profile(&options, &directory.0).unwrap();
    assert_eq!(resolved.preset, "balanced");
    assert_eq!(resolved.profile.spool_threshold, 2 * 1024 * 1024);
    assert_eq!(resolved.spool_threshold_source, ProfileSource::Flag);
    assert!(resolved.describe().contains("(command-line flag)"));
}

#[test]
fn limits_come_from_flags_then_the_file_then_the_defaults() {
    let directory = Directory::new("limits");
    let local = directory.rc(
        ".txfrc",
        r#"{"version": 1, "overrides": {"max_generated_bytes": "unlimited", "max_iterations": 7}}"#,
    );
    let resolved = resolve_profile(&ProfileOptions::default(), &directory.0).unwrap();
    assert_eq!(resolved.profile.limits.max_generated_bytes, None);
    assert_eq!(resolved.profile.limits.max_iterations, Some(7));
    assert_eq!(resolved.max_iterations_source, ProfileSource::File(local));
    assert!(
        resolved
            .describe()
            .contains("max_generated_bytes: unlimited")
    );

    let options = ProfileOptions {
        max_generated_bytes: Some("16GiB".into()),
        max_iterations: Some("unlimited".into()),
        ..Default::default()
    };
    let resolved = resolve_profile(&options, &directory.0).unwrap();
    assert_eq!(resolved.profile.limits.max_generated_bytes, Some(16 << 30));
    assert_eq!(resolved.profile.limits.max_iterations, None);
    assert_eq!(resolved.max_generated_bytes_source, ProfileSource::Flag);

    let options = ProfileOptions {
        no_rc: true,
        ..Default::default()
    };
    let resolved = resolve_profile(&options, &directory.0).unwrap();
    assert_eq!(resolved.profile.limits, crate::api::Limits::default());
    assert_eq!(resolved.max_iterations_source, ProfileSource::Default);
    let options = ProfileOptions {
        max_iterations: Some("many".into()),
        no_rc: true,
        ..Default::default()
    };
    assert!(resolve_profile(&options, &directory.0).is_err());
}

/// Before: an invalid flag value was reported as `in: txfrc`.
#[test]
fn flag_errors_name_the_flag() {
    let directory = Directory::new("flag-errors");
    for (options, flag) in [
        (
            ProfileOptions {
                spool_threshold: Some("1".into()),
                no_rc: true,
                ..Default::default()
            },
            "--spool-threshold",
        ),
        (
            ProfileOptions {
                max_iterations: Some("many".into()),
                no_rc: true,
                ..Default::default()
            },
            "--max-iterations",
        ),
        (
            ProfileOptions {
                max_generated_bytes: Some("2 parsecs".into()),
                no_rc: true,
                ..Default::default()
            },
            "--max-generated-bytes",
        ),
    ] {
        let error = resolve_profile(&options, &directory.0).unwrap_err();
        assert_eq!(error.instruction, flag);
    }
    // A bad value in the file still names the file.
    directory.rc(
        ".txfrc",
        r#"{"version": 1, "overrides": {"max_iterations": "x"}}"#,
    );
    let error = resolve_profile(&ProfileOptions::default(), &directory.0).unwrap_err();
    assert_eq!(error.instruction, "txfrc");
}

#[test]
fn invalid_files_and_flags_are_errors() {
    let directory = Directory::new("invalid");
    directory.rc(".txfrc", r#"{"version": 1, "mystery": true}"#);
    assert!(resolve_profile(&ProfileOptions::default(), &directory.0).is_err());
    // --no-rc ignores it.
    let options = ProfileOptions {
        no_rc: true,
        ..Default::default()
    };
    assert!(resolve_profile(&options, &directory.0).is_ok());
    for options in [
        ProfileOptions {
            profile: Some("turbo".into()),
            no_rc: true,
            ..Default::default()
        },
        ProfileOptions {
            spool_threshold: Some("1".into()),
            no_rc: true,
            ..Default::default()
        },
        ProfileOptions {
            config: Some(directory.0.join("missing.json")),
            ..Default::default()
        },
    ] {
        assert!(resolve_profile(&options, &directory.0).is_err());
    }
}
