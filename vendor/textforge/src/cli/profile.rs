//! The execution profile of a run: `.txfrc`, `--profile` and flags.
use std::borrow::Cow;

use crate::errors::TextForgeError;

/// Where a value of the effective profile came from (`txf config show`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProfileSource {
    /// The `balanced` default.
    Default,
    /// A preset chosen elsewhere (its name).
    Preset(String),
    /// A configuration file.
    File(std::path::PathBuf),
    /// A command-line flag.
    Flag,
}

impl std::fmt::Display for ProfileSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileSource::Default => f.write_str("default"),
            ProfileSource::Preset(name) => write!(f, "preset {name}"),
            ProfileSource::File(path) => write!(f, "file {}", path.display()),
            ProfileSource::Flag => f.write_str("command-line flag"),
        }
    }
}

/// Profile-related `txf` flags.
#[derive(Clone, Debug, Default)]
pub struct ProfileOptions {
    /// `--profile`
    pub profile: Option<String>,
    /// `--spool-threshold`
    pub spool_threshold: Option<String>,
    /// `--max-generated-bytes` (a size or `unlimited`)
    pub max_generated_bytes: Option<String>,
    /// `--max-iterations` (a number or `unlimited`)
    pub max_iterations: Option<String>,
    /// `--config`
    pub config: Option<std::path::PathBuf>,
    /// `--no-rc`
    pub no_rc: bool,
}

/// The effective profile and the origin of each value.
#[derive(Clone, Debug)]
pub struct ResolvedProfile {
    /// The resulting profile.
    pub profile: crate::api::ExecutionProfile,
    /// The preset it starts from.
    pub preset: String,
    /// Where the preset came from.
    pub preset_source: ProfileSource,
    /// Where the spool threshold came from.
    pub spool_threshold_source: ProfileSource,
    /// Where the generated-bytes limit came from.
    pub max_generated_bytes_source: ProfileSource,
    /// Where the iteration limit came from.
    pub max_iterations_source: ProfileSource,
}

/// Resolve the `txf` profile. For each value, the strongest source wins:
/// command-line flags, then the file given with `--config`, then `.txfrc` in
/// `directory` (unless `--no-rc`), then the `balanced` preset. Only one file
/// is read; parent directories are not searched and files are never merged.
pub fn resolve_profile(
    options: &ProfileOptions,
    directory: &std::path::Path,
) -> Result<ResolvedProfile, TextForgeError> {
    use crate::api::{ExecutionProfile, RcFile, profile::parse_size};

    let file = match (&options.config, options.no_rc) {
        (Some(path), _) => Some(path.clone()),
        (None, false) => Some(directory.join(".txfrc")).filter(|path| path.is_file()),
        (None, true) => None,
    };
    let rc = file.as_deref().map(RcFile::from_path).transpose()?;

    let (preset, preset_source) = match (&options.profile, rc.as_ref().and_then(RcFile::preset)) {
        (Some(name), _) => (name.clone(), ProfileSource::Flag),
        (None, Some(name)) => (
            name.to_owned(),
            ProfileSource::File(file.clone().unwrap_or_default()),
        ),
        (None, None) => ("balanced".to_owned(), ProfileSource::Default),
    };
    let mut profile = ExecutionProfile::preset(&preset)?;
    let mut spool_threshold_source = ProfileSource::Preset(preset.clone());
    if let Some(threshold) = rc
        .as_ref()
        .map(RcFile::spool_threshold)
        .transpose()?
        .flatten()
    {
        profile.spool_threshold = threshold;
        spool_threshold_source = ProfileSource::File(file.clone().unwrap_or_default());
    }
    if let Some(text) = &options.spool_threshold {
        profile.spool_threshold = parse_size(text).map_err(from_flag("--spool-threshold"))?;
        spool_threshold_source = ProfileSource::Flag;
    }

    // Limits: flag > file > default (the same in every preset).
    let file_source = || ProfileSource::File(file.clone().unwrap_or_default());
    let from_file = match &rc {
        Some(rc) => rc.limits()?,
        None => Default::default(),
    };
    let limit = |flag: &Option<String>,
                 name: &'static str,
                 parse: fn(&str) -> Result<Option<u64>, TextForgeError>,
                 from_file: Option<Option<u64>>,
                 target: &mut Option<u64>|
     -> Result<ProfileSource, TextForgeError> {
        if let Some(text) = flag {
            *target = parse(text).map_err(from_flag(name))?;
            Ok(ProfileSource::Flag)
        } else if let Some(value) = from_file {
            *target = value;
            Ok(file_source())
        } else {
            Ok(ProfileSource::Default)
        }
    };
    let max_generated_bytes_source = limit(
        &options.max_generated_bytes,
        "--max-generated-bytes",
        crate::api::profile::parse_limit,
        from_file.max_generated_bytes,
        &mut profile.limits.max_generated_bytes,
    )?;
    let max_iterations_source = limit(
        &options.max_iterations,
        "--max-iterations",
        crate::api::profile::parse_count,
        from_file.max_iterations,
        &mut profile.limits.max_iterations,
    )?;
    Ok(ResolvedProfile {
        profile,
        preset,
        preset_source,
        spool_threshold_source,
        max_generated_bytes_source,
        max_iterations_source,
    })
}

/// Errors of a flag name the flag (`in: --spool-threshold`), not the
/// configuration file. Before 0.3.2 they said `in: txfrc`.
fn from_flag(flag: &'static str) -> impl Fn(TextForgeError) -> TextForgeError {
    move |mut error| {
        error.instruction = Cow::Borrowed(flag);
        error
    }
}

impl ResolvedProfile {
    /// The text `txf config show` prints.
    pub fn describe(&self) -> String {
        let show = |limit: Option<u64>, unit: &str| {
            limit.map_or_else(|| "unlimited".to_owned(), |value| format!("{value}{unit}"))
        };
        let mut text = format!(
            "profile: {} ({})\nspool_threshold: {} bytes ({})\nmax_generated_bytes: {} ({})\nmax_iterations: {} ({})\n",
            self.preset,
            self.preset_source,
            self.profile.spool_threshold,
            self.spool_threshold_source,
            show(self.profile.limits.max_generated_bytes, " bytes"),
            self.max_generated_bytes_source,
            show(self.profile.limits.max_iterations, ""),
            self.max_iterations_source
        );
        if !cfg!(feature = "buffered") {
            text.push_str(
                "note: this txf was built without the `buffered` feature; spool_threshold has no effect\n",
            );
        }
        text
    }
}

#[cfg(test)]
mod tests;
