//! Writing the output file: atomically for a regular file, directly otherwise.
use std::{borrow::Cow, io::Write, path::Path};

use crate::errors::{TextForgeError, TextForgeErrorCode};

/// Writes the result of `txf --output` to `path`.
///
/// A regular file (or a path that does not exist yet) is replaced atomically,
/// as `wtf` does: the text goes to a temporary file in the same directory that
/// is then renamed over `path`, so a failure leaves the previous file intact
/// and readers never see half a result. Other targets (`/dev/null`, a FIFO, a
/// terminal) are written directly. Missing directories are not created. Up to
/// 0.3.2 the file was truncated first and written in place.
///
/// ```
/// use textforge::cli::write_output;
///
/// let path = std::env::temp_dir().join(format!("output-{}.txt", std::process::id()));
/// write_output(&path, "first")?;
/// write_output(&path, "second")?;
/// assert_eq!(std::fs::read_to_string(&path)?, "second");
/// std::fs::remove_file(&path)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn write_output(path: &Path, text: &str) -> Result<(), TextForgeError> {
    write_output_with(path, |output| {
        output.write_all(text.as_bytes()).map_err(|e| {
            TextForgeError::new(
                TextForgeErrorCode::FileWritingError(
                    format!("cannot write the output file `{}`: {e}", path.display()).into(),
                ),
                Cow::Borrowed("txf"),
                path.display().to_string(),
            )
        })
    })
}

/// [`write_output`] for a result written in parts by `write` (line and chunk
/// modes write each result as its piece runs): the file is replaced only when
/// `write` succeeds, and left as it was when it fails. A device or a pipe given
/// as the output is written as it is. Writes are buffered.
///
/// ```
/// use std::io::Write;
/// use textforge::cli::write_output_with;
/// let path = std::env::temp_dir().join(format!("output-with-{}.txt", std::process::id()));
/// write_output_with(&path, |output| {
///     output.write_all(b"one, ").and_then(|()| output.write_all(b"two")).map_err(|e| {
///         textforge::errors::TextForgeError::new(
///             textforge::errors::TextForgeErrorCode::FileWritingError(e.to_string().into()), "", "")
///     })
/// })?;
/// assert_eq!(std::fs::read_to_string(&path)?, "one, two");
/// std::fs::remove_file(&path)?;
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn write_output_with(
    path: &Path,
    write: impl FnOnce(&mut dyn Write) -> Result<(), TextForgeError>,
) -> Result<(), TextForgeError> {
    match std::fs::metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .open(path)
                .map_err(|e| {
                    TextForgeError::new(
                        TextForgeErrorCode::FileOpeningError(
                            format!("cannot open the output file `{}`: {e}", path.display()).into(),
                        ),
                        Cow::Borrowed("txf"),
                        path.display().to_string(),
                    )
                })?;
            write_buffered(path, &mut file, write)
        }
        _ => crate::api::processor::file_io::write_atomically(path, "txf", |file| {
            write_buffered(path, file, write)
        }),
    }
}

/// Run `write` on `file` through a 64 KiB buffer, then flush it.
fn write_buffered(
    path: &Path,
    file: &mut std::fs::File,
    write: impl FnOnce(&mut dyn Write) -> Result<(), TextForgeError>,
) -> Result<(), TextForgeError> {
    let mut output = std::io::BufWriter::with_capacity(64 * 1024, file);
    write(&mut output)?;
    output.flush().map_err(|e| {
        TextForgeError::new(
            TextForgeErrorCode::FileWritingError(
                format!("cannot write the output file `{}`: {e}", path.display()).into(),
            ),
            Cow::Borrowed("txf"),
            path.display().to_string(),
        )
    })
}
