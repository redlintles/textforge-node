//! The `txfg` game (`game` feature): game files, their validation and rating,
//! the prompt of a round, scores and where games come from. The `txfg` binary
//! (`src/bin/txfg/main.rs`) holds only the command line and the match loop.
//! Support code for that binary; not part of the documented API.
pub mod catalog;
pub mod engine;
pub mod game;
pub mod round;
pub mod score;
pub mod source;
pub mod syntax;
