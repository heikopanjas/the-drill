//! Fuzzes format detection and dissection of arbitrary input

#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use the_drill::{DissectOptions, dissect_source};

fuzz_target!(|data: &[u8]| {
    let _ = dissect_source(&mut Cursor::new(data), &DissectOptions::ALL);
});
