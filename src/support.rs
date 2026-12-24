//! What the checks share and own no verdict of: Markdown reading, text lines, path arithmetic,
//! git history (read in process with gix) and the cargo subprocess.

pub mod cargo;
pub(crate) mod document;
pub mod git;
pub mod markdown;
pub mod paths;
pub mod process;
pub mod text;
pub(crate) mod write;
