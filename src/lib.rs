// Makes `::clikit::...` paths work inside the crate itself, which the
// `FlagParse` derive macro generates.
extern crate self as clikit;

pub mod flagger;
pub mod macros;

pub use clikit_derive::FlagParse;
pub use flagger::{Arguments, FlagParse, FlaggerError, Flagset};
