//! Fuzzes format detection and dissection of arbitrary input

#![no_main]

use std::io::{Cursor, sink};

use libfuzzer_sys::fuzz_target;
use the_drill::{DissectOptions, Result, dissect_source};

/// Dissects and renders `bytes` with every output section enabled, discarding the output
fn dissect(bytes: Vec<u8>) -> Result<()>
{
    dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL)?.render(&DissectOptions::ALL, &mut sink())
}

fuzz_target!(|data: &[u8]| {
    let _ = dissect(data.to_vec());
});
