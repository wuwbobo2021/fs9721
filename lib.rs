#![no_std]

//! FS9721 UART protocol parser.
//!
//! This crate provides parsing of the 14-byte FS9721 packet (Fortune Semiconductor FS9721_LP3 / FS9721B).
//!
//! The implementation is based on <https://github.com/miek/libsigrok/blob/master/src/dmm/fs9721.c>.

mod parser;
mod types;

pub use parser::Stream;
pub use types::{Flags, Measurement, ParseError, Unit};
