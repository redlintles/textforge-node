//! Helpers of the `txf` program: reading modes, runs with an input file and a
//! debug destination, and profile resolution (`.txfrc`, flags). Only with the
//! `cli` feature.

mod output;
mod pipeline;
mod process;
mod profile;
mod stream;
mod watch;

pub use output::{write_output, write_output_with};
pub use pipeline::{PipelineFormat, detect_pipeline_format, load_pipeline};
pub use process::{
    ReadMode, process_input, process_input_by_chunks, process_input_line_by_line,
    process_input_single_chunk, split_final_newline,
};
pub use profile::{ProfileOptions, ProfileSource, ResolvedProfile, resolve_profile};
pub use stream::process_stream;
pub use watch::{process_with_watchers, watch_metrics};
