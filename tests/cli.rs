//! End-to-end tests of the `dissect` and `completions` commands: standard output, diagnostics on standard error, and exit status

// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::{Command, Stdio}
};

#[path = "../src/test_fixtures.rs"] mod fixtures;

/// Output of one CLI run
struct Run
{
    status: Option<i32>,
    stdout: String,
    stderr: String
}

/// Writes `bytes` to a temporary file named after `name`, runs `drill dissect` on it with `args`, and removes it
fn dissect(name: &str, bytes: &[u8], args: &[&str]) -> Run
{
    let path = std::env::temp_dir().join(format!("the-drill-cli-{}-{}", std::process::id(), name));
    fs::write(&path, bytes).unwrap();
    let run = dissect_path(&path, args);
    fs::remove_file(&path).unwrap();
    run
}

/// Runs `drill dissect` on `path` with `args`
fn dissect_path(path: &PathBuf, args: &[&str]) -> Run
{
    run(Command::new(env!("CARGO_BIN_EXE_drill")).arg("dissect").arg(path).args(args))
}

/// Runs `command` to completion and captures its output
fn run(command: &mut Command) -> Run
{
    let output = command.output().unwrap();
    Run {
        status: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned()
    }
}

/// Builds `ftyp` followed by a `moov` whose `mvhd` cannot be decoded, between two valid siblings
fn malformed_mvhd_file() -> Vec<u8>
{
    let moov = [fixtures::isobmff_box(b"free", &[]), fixtures::isobmff_box(b"mvhd", &[0, 0]), fixtures::isobmff_box(b"skip", &[])].concat();
    [fixtures::ftyp(), fixtures::isobmff_box(b"moov", &moov)].concat()
}

#[test]
fn test_valid_files_exit_zero_without_diagnostics()
{
    for (name, bytes) in [("sample.mp4", fixtures::sample_isobmff_file()), ("v3.mp3", fixtures::sample_id3_tag(3)), ("v4.mp3", fixtures::sample_id3_tag(4))]
    {
        let run = dissect(name, &bytes, &["--all", "--verbose", "--dump"]);
        assert_eq!(run.status, Some(0), "{}: {}", name, run.stderr);
        assert!(run.stderr.is_empty(), "{}: {}", name, run.stderr);
        assert!(run.stdout.contains("Detected format:"));
    }
}

#[test]
fn test_malformed_box_exits_two_and_keeps_siblings()
{
    let run = dissect("mvhd.mp4", &malformed_mvhd_file(), &["--all", "--verbose"]);

    assert_eq!(run.status, Some(2));
    assert!(run.stderr.contains("malformed 'moov/mvhd' at offset 0x00000024"), "{}", run.stderr);
    for box_type in ["'free'", "'mvhd'", "'skip'"]
    {
        assert!(run.stdout.contains(box_type), "{} missing from:\n{}", box_type, run.stdout);
    }
}

#[test]
fn test_header_only_output_still_reports_malformed_boxes()
{
    let run = dissect("mvhd-header.mp4", &malformed_mvhd_file(), &["--header"]);

    assert_eq!(run.status, Some(2));
    assert!(run.stdout.contains("Box Structure") == false);
    assert!(run.stderr.contains("malformed 'moov/mvhd'"));
}

#[test]
fn test_malformed_box_hidden_without_verbose_is_still_reported()
{
    // stts is hidden unless --verbose is given; a truncated one must still be diagnosed
    let stbl = fixtures::isobmff_box(b"stbl", &fixtures::isobmff_box(b"stts", &[0, 0, 0]));
    let run = dissect("stts.mp4", &[fixtures::ftyp(), stbl].concat(), &["--data"]);

    assert_eq!(run.status, Some(2));
    assert!(run.stdout.contains("'stts'") == false);
    assert!(run.stderr.contains("malformed 'stbl/stts'"), "{}", run.stderr);
}

#[test]
fn test_invalid_box_size_reports_and_keeps_earlier_boxes()
{
    // Review probe overflow-size: a largesize of u64::MAX after ftyp
    let bytes = [fixtures::ftyp(), fixtures::raw_box_header(1, b"free", Some(u64::MAX))].concat();
    let run = dissect("overflow.mp4", &bytes, &["--data"]);

    assert_eq!(run.status, Some(2));
    assert!(run.stdout.contains("'ftyp'"));
    assert!(run.stderr.contains("malformed 'free' at offset 0x00000014"), "{}", run.stderr);
}

#[test]
fn test_unsupported_frame_warns_but_exits_zero()
{
    let body = [fixtures::id3_frame(4, b"TYER", b"\x032026"), fixtures::id3_frame(4, b"TIT2", b"\x03title")].concat();
    let run = dissect("tyer.mp3", &fixtures::id3_tag(4, 0, &body), &[]);

    assert_eq!(run.status, Some(0));
    assert!(run.stderr.contains("unsupported 'TYER'"), "{}", run.stderr);
    assert!(run.stdout.contains("title"));
}

#[test]
fn test_undecodable_frame_exits_two()
{
    let body = [fixtures::id3_frame(4, b"TIT2", b"\x09bad"), fixtures::id3_frame(4, b"TALB", b"\x03album")].concat();
    let run = dissect("bad-encoding.mp3", &fixtures::id3_tag(4, 0, &body), &["--data"]);

    assert_eq!(run.status, Some(2));
    assert!(run.stderr.contains("malformed 'TIT2' at offset 0x0000000A"), "{}", run.stderr);
    assert!(run.stdout.contains("album"));
}

#[test]
fn test_data_output_omits_raw_tag_header()
{
    let run = dissect("data.mp3", &fixtures::sample_id3_tag(4), &["--data"]);

    assert_eq!(run.status, Some(0));
    assert!(run.stdout.contains("Raw header bytes") == false);
    assert!(run.stdout.contains("ID3v2.4 Frames:"));
}

#[test]
fn test_truncated_tag_is_malformed_in_every_mode()
{
    let mut bytes = fixtures::id3_tag(4, 0, &fixtures::id3_frame(4, b"TIT2", b"\x03title"));
    bytes.truncate(15);
    for args in [&["--header"][..], &["--data"], &[]]
    {
        let run = dissect("truncated.mp3", &bytes, args);
        assert_eq!(run.status, Some(2), "{:?}", args);
        assert!(run.stderr.contains("malformed 'tag header'"), "{:?}: {}", args, run.stderr);
    }
}

#[test]
fn test_missing_file_exits_one_with_path()
{
    let path = std::env::temp_dir().join(format!("the-drill-cli-{}-missing", std::process::id()));
    let run = dissect_path(&path, &[]);

    assert_eq!(run.status, Some(1));
    assert!(run.stderr.contains(&format!("Failed to open {}", path.display())), "{}", run.stderr);
    assert!(run.stdout.is_empty());
}

#[test]
fn test_ten_byte_tag_and_short_files_are_not_errors()
{
    let run = dissect("tenbytes.mp3", &fixtures::id3_tag(4, 0, &[]), &[]);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert!(run.stdout.contains("Detected format: ID3v2.4"));

    let run = dissect("short.bin", b"short", &[]);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert!(run.stdout.contains("Detected format: Unknown"));
}

#[test]
fn test_mpeg_audio_without_tag_is_reported_as_such()
{
    let run = dissect("frames.mp3", &[0xFF, 0xFB, 0x90, 0x64, 0, 0, 0, 0], &[]);
    assert_eq!(run.status, Some(0));
    assert!(run.stdout.contains("Detected format: MPEG audio"));
    assert!(run.stdout.contains("without an ID3v2 tag"));
}

#[test]
fn test_format_override_replaces_detection()
{
    // Without the override the leading unknown box hides the movie from detection
    let bytes = [fixtures::isobmff_box(b"junk", &[]), fixtures::isobmff_box(b"moov", &[])].concat();
    assert!(dissect("junk.mp4", &bytes, &[]).stdout.contains("Detected format: Unknown"));

    let run = dissect("junk-forced.mp4", &bytes, &["--format", "isobmff", "--data"]);
    assert_eq!(run.status, Some(0), "{}", run.stderr);
    assert!(run.stdout.contains("Detected format: ISOBMFF"));
    assert!(run.stdout.contains("'moov'"));
}

#[test]
fn test_format_override_that_does_not_match_fails()
{
    let run = dissect("forced-id3.mp4", &fixtures::sample_isobmff_file(), &["--format", "id3v2.4"]);
    assert_eq!(run.status, Some(1));
    assert!(run.stderr.contains("does not start with an ID3v2 tag"), "{}", run.stderr);
}

#[test]
fn test_colors_follow_the_color_option()
{
    let bytes = fixtures::sample_isobmff_file();
    let piped = dissect("color-auto.mp4", &bytes, &[]);
    assert!(piped.stdout.contains('\u{1b}') == false, "piped output must not contain escape sequences");

    let always = dissect("color-always.mp4", &bytes, &["--color", "always"]);
    assert!(always.stdout.contains("\u{1b}["));

    let never = dissect("color-never.mp4", &malformed_mvhd_file(), &["--color", "never"]);
    assert!(never.stdout.contains('\u{1b}') == false && never.stderr.contains('\u{1b}') == false);
    assert!(never.stderr.contains("✗ malformed"));

    // Malformed structures are marked red and other findings yellow; a fatal error is marked red
    let unsupported_meta = fixtures::isobmff_box(b"meta", &fixtures::full_box_payload(1, 0, &[]));
    let diagnostics = dissect("color-diagnostics.mp4", &[malformed_mvhd_file(), unsupported_meta].concat(), &["--color", "always"]);
    assert!(diagnostics.stderr.contains("\u{1b}[31m✗\u{1b}[39m malformed"), "{}", diagnostics.stderr);
    assert!(diagnostics.stderr.contains("\u{1b}[33m!\u{1b}[39m unsupported"), "{}", diagnostics.stderr);
    let missing = dissect_path(&std::env::temp_dir().join("the-drill-cli-missing.mp4"), &["--color", "always"]);
    assert_eq!(missing.status, Some(1));
    assert!(missing.stderr.starts_with("\u{1b}[31m✗\u{1b}[39m Error: Failed to open"), "{}", missing.stderr);
}

#[test]
fn test_control_characters_in_metadata_are_escaped()
{
    let tag = fixtures::id3_tag(4, 0, &fixtures::id3_frame(4, b"TIT2", b"\x03\x1b[31mred\x07"));
    let run = dissect("control.mp3", &tag, &["--data", "--color", "never"]);

    assert!(run.stdout.contains("\\u{1b}[31mred\\u{7}"), "{}", run.stdout);
    assert!(run.stdout.contains('\u{1b}') == false && run.stdout.contains('\u{7}') == false);
}

#[test]
fn test_closed_output_pipe_ends_quietly()
{
    // Thousands of frames produce far more output than a pipe buffer holds
    let frames: Vec<u8> = (0..20_000).flat_map(|_| fixtures::id3_frame(4, b"TIT2", b"\x03title")).collect();
    let path = std::env::temp_dir().join(format!("the-drill-cli-{}-pipe.mp3", std::process::id()));
    fs::write(&path, fixtures::id3_tag(4, 0, &frames)).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_drill")).arg("dissect").arg(&path).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut first_bytes = [0u8; 64];
    child.stdout.as_mut().unwrap().read_exact(&mut first_bytes).unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    fs::remove_file(&path).unwrap();

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
}

#[test]
fn test_every_output_flag_combination_succeeds()
{
    let samples = [("combo.mp4", fixtures::sample_isobmff_file()), ("combo.mp3", fixtures::sample_id3_tag(4))];
    let sections: [&[&str]; 5] = [&[], &["--header"], &["--data"], &["--all"], &["--header", "--data"]];
    let extras: [&[&str]; 4] = [&[], &["--verbose"], &["--dump"], &["--verbose", "--dump"]];

    for (name, bytes) in &samples
    {
        for section in sections
        {
            for extra in extras
            {
                let args: Vec<&str> = section.iter().chain(extra.iter()).copied().collect();
                let run = dissect(name, bytes, &args);
                assert_eq!(run.status, Some(0), "{} {:?}: {}", name, args, run.stderr);
                assert!(run.stderr.is_empty(), "{} {:?}: {}", name, args, run.stderr);
                // Dumps belong to the data section, which is shown unless only --header is selected
                let shows_data = section.is_empty() == true || section.contains(&"--data") == true || section.contains(&"--all") == true;
                assert_eq!(run.stdout.contains("Raw data"), shows_data == true && extra.contains(&"--dump") == true, "{} {:?}", name, args);
            }
        }
    }
}

#[test]
fn test_completions_print_a_script_for_every_shell()
{
    for shell in ["bash", "elvish", "fish", "powershell", "zsh"]
    {
        let run = run(Command::new(env!("CARGO_BIN_EXE_drill")).args(["completions", shell]));
        assert_eq!(run.status, Some(0), "{}: {}", shell, run.stderr);
        assert!(run.stderr.is_empty(), "{}: {}", shell, run.stderr);
        assert!(run.stdout.contains("dissect") == true && run.stdout.contains("completions") == true, "{}: {}", shell, run.stdout);
    }
}

#[test]
fn test_completions_reject_an_unknown_shell()
{
    let run = run(Command::new(env!("CARGO_BIN_EXE_drill")).args(["completions", "tcsh"]));
    assert_eq!(run.status, Some(2));
    assert!(run.stdout.is_empty() == true);
    assert!(run.stderr.contains("[possible values: bash, elvish, fish, powershell, zsh]") == true, "{}", run.stderr);
}
