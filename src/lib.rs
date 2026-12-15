//! Rust rewrite of arthoolbox-c, exposing the same C ABI (`include/atb/*.h`).
//!
//! Layout:
//! - `ratio`, `string`, `span`, `time`: safe Rust, `#![forbid(unsafe_code)]`.
//!   This is the part meant to be verified with Anneal.
//! - `ffi`: the only module with `unsafe`. It checks the C preconditions,
//!   turns raw pointers into slices and calls the safe core.

pub mod ratio;
pub mod span;
pub mod string;
pub mod time;

mod ffi;
