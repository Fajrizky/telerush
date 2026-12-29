#![deny(unsafe_code)]
// `probe.rs` keeps `#[path = "library_path.rs"]` so standalone prototypes
// (`prototypes/iced`, `prototypes/slint`) can still include it directly.
#![allow(clippy::duplicate_mod)]

pub mod library_path;
pub mod probe;
