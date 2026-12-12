//! Meeting logic of klythi, ported from the macOS app: the library of
//! kept transcriptions (same JSON files as the Mac, both ways), the merge of
//! the tracks of a recording, the report and its prompts, exports, notes
//! and the note that lets an interrupted meeting be picked up again.
//!
//! Pure Rust, no dependency on Tauri or on a platform. JSON keys and the
//! prompts sent to the model stay in French, exactly as the Mac app writes
//! them.

pub mod actions;
pub mod detection;
pub mod editing;
pub mod export;
pub mod library;
pub mod modes;
pub mod notes;
pub mod questions;
pub mod recovery;
pub mod replacements;
pub mod summary;
mod text;
pub mod text_models;
pub mod tracks;
pub mod voiceprints;
pub mod voices;

pub use library::{
    Action, DetailedSegment, Library, LibraryError, MeetingInfo, Project, SavedTranslation,
    Segment, Word,
};
pub use text::fold;
