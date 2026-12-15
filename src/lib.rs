//! Rust rewrite of arthoolbox-c, exposing the same C ABI (`include/atb/*.h`).
//!
//! Layout:
//! - [`ratio`], [`string`], [`span`], [`time`]: safe Rust, each module is
//!   `#![forbid(unsafe_code)]`. This is the part meant to be verified with
//!   Anneal.
//! - `ffi`: the only module allowed to use `unsafe` (`unsafe_code` is denied
//!   crate-wide in `Cargo.toml`). It checks the C preconditions, turns raw
//!   pointers into slices and calls the safe core.

pub mod ratio;
pub mod span;
pub mod string;
pub mod time;

#[expect(unsafe_code, reason = "the C ABI layer is the only unsafe module")]
mod ffi;
