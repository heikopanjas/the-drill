//! Robustness properties: arbitrary and mutated input never panics and always terminates

use std::io::{Cursor, sink};

use proptest::{collection::vec, option, prelude::*};
use the_drill::{DissectOptions, Result, dissect_source};

#[path = "../src/test_fixtures.rs"] mod fixtures;

/// Detects, dissects and renders `bytes` as a complete in-memory file with every output section enabled
fn dissect(bytes: &[u8]) -> Result<()>
{
    dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL)?.render(&DissectOptions::ALL, &mut sink())
}

/// Generates copies of `base` with up to 8 random byte overwrites and an optional truncation
fn mutated(base: Vec<u8>) -> impl Strategy<Value = Vec<u8>>
{
    let len = base.len();
    (vec((0..len, any::<u8>()), 1..8), option::of(0..len)).prop_map(move |(edits, truncation)| {
        let mut bytes = base.clone();
        for (index, value) in edits
        {
            bytes[index] = value;
        }
        if let Some(len) = truncation
        {
            bytes.truncate(len);
        }
        bytes
    })
}

#[test]
fn test_valid_samples_dissect_without_diagnostics()
{
    for sample in [
        fixtures::sample_isobmff_file(),
        fixtures::sample_fragmented_file(),
        fixtures::sample_protected_fragment(10, 0),
        fixtures::sample_item_file(1, 2, 0),
        fixtures::sample_id3_tag(3),
        fixtures::sample_id3_tag(4)
    ]
    {
        let dissection = dissect_source(&mut Cursor::new(sample), &DissectOptions::ALL).unwrap();
        assert!(dissection.report.diagnostics().is_empty(), "{:?}", dissection.report.diagnostics());
        dissection.render(&DissectOptions::ALL, &mut sink()).unwrap();
    }
}

#[test]
fn test_huge_counts_of_empty_records_finish_quickly()
{
    // Track runs without per-sample fields take no bytes per sample, so a 4-byte count may declare billions of samples
    let trun = fixtures::isobmff_box(b"trun", &fixtures::full_box_payload(0, 0, &u32::MAX.to_be_bytes()));
    let bytes = [fixtures::ftyp(), fixtures::isobmff_box(b"moof", &fixtures::isobmff_box(b"traf", &trun))].concat();
    let started = std::time::Instant::now();
    let _ = dissect(&bytes);
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
}

proptest! {
    #[test]
    fn test_arbitrary_bytes_never_panic(bytes in vec(any::<u8>(), 0..1024))
    {
        let _ = dissect(&bytes);
    }

    #[test]
    fn test_arbitrary_boxes_after_ftyp_never_panic(payload in vec(any::<u8>(), 0..1024))
    {
        let _ = dissect(&[fixtures::ftyp(), payload].concat());
    }

    #[test]
    fn test_arbitrary_id3_bodies_never_panic(version in 3u8..=4, flags in any::<u8>(), body in vec(any::<u8>(), 0..1024))
    {
        let _ = dissect(&fixtures::id3_tag(version, flags, &body));
    }

    #[test]
    fn test_mutated_isobmff_never_panics(bytes in mutated(fixtures::sample_isobmff_file()))
    {
        let _ = dissect(&bytes);
    }

    #[test]
    fn test_mutated_fragmented_isobmff_never_panics(bytes in mutated(fixtures::sample_fragmented_file()))
    {
        let _ = dissect(&bytes);
    }

    #[test]
    fn test_mutated_protected_isobmff_never_panics(bytes in mutated(fixtures::sample_protected_fragment(10, 0)))
    {
        let _ = dissect(&bytes);
    }

    #[test]
    fn test_mutated_item_file_never_panics(bytes in mutated(fixtures::sample_item_file(1, 2, 0)))
    {
        let _ = dissect(&bytes);
    }

    #[test]
    fn test_mutated_id3v2_3_never_panics(bytes in mutated(fixtures::sample_id3_tag(3)))
    {
        let _ = dissect(&bytes);
    }

    #[test]
    fn test_mutated_id3v2_4_never_panics(bytes in mutated(fixtures::sample_id3_tag(4)))
    {
        let _ = dissect(&bytes);
    }
}
