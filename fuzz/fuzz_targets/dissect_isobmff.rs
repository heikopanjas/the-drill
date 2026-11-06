//! Fuzzes ISOBMFF dissection: the input follows a valid `ftyp` box, so detection always selects ISOBMFF

#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use the_drill::{DissectOptions, dissect_source};

#[path = "../../src/test_fixtures.rs"]
mod fixtures;

fuzz_target!(|data: &[u8]| {
    let _ = dissect_source(&mut Cursor::new([fixtures::ftyp(), data.to_vec()].concat()), &DissectOptions::ALL);
});
