//! The coverage transform kernel of `oxc_coverage_instrument`, compiled with
//! the kernel dependency set only.
//!
//! The sources are in `crates/oxc_coverage_instrument/src/kernel/`. That crate
//! compiles the same directory as its private `kernel` module. A kernel file
//! that uses a parser, a printer, a source-map library, a serialization
//! library, or the Istanbul data model does not compile here.
//!
//! `README.md` gives the steps of a host.

#[path = "../../oxc_coverage_instrument/src/kernel/mod.rs"]
mod kernel;

pub use kernel::*;
