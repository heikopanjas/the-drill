//! Checks that the command examples in README.md show the output of the current binary
//!
//! An example is a `text` code block after a `<!-- example -->` marker. Its first line is the command, such as
//! `$ the-drill dissect clip.m4a`; the rest is the expected output. `> /dev/null` compares standard error instead of
//! standard output, and `; echo "exit status $?"` appends the exit status. The files the examples name are built here
//! from the shared fixture builders. Run with `README_UPDATE=1` to rewrite the examples from the current output.

// Project style requires explicit boolean comparisons (`== true` / `== false`), which this lint rejects.
#![allow(clippy::bool_comparison)]

use std::{fs, path::Path, process::Command};

#[path = "../src/test_fixtures.rs"] mod fixtures;

use fixtures::{full_box_payload, id3_frame, id3_tag, isobmff_box, tkhd_fields};

/// Marker line that precedes a tested example
const MARKER: &str = "<!-- example -->";

/// Concatenates 32-bit big-endian fields
fn fields(values: &[u32]) -> Vec<u8>
{
    values.iter().flat_map(|value| value.to_be_bytes()).collect()
}

/// Builds a CHAP payload with element ID `id`, start and end times in milliseconds, and embedded frames
fn chapter(id: &str, start: u32, end: u32, sub_frames: &[u8]) -> Vec<u8>
{
    [id.as_bytes(), &[0], &fields(&[start, end, u32::MAX, u32::MAX]), sub_frames].concat()
}

/// Builds `podcast.mp3`: an ID3v2.4 tag with text, comment, picture and two chapters with a table of contents
fn podcast_mp3() -> Vec<u8>
{
    let text = |id: &[u8; 4], value: &str| id3_frame(4, id, &[&[3][..], value.as_bytes()].concat());
    let title = |value: &str| text(b"TIT2", value);
    let picture = [&[0][..], b"image/jpeg\0", &[3], b"Cover\0", &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0]].concat();
    let toc = [&b"toc\0"[..], &[0x03, 2], b"ch1\0ch2\0", &title("Chapters")].concat();
    let body = [
        title("Episode 42: Inside the Drill"),
        text(b"TPE1", "The Drill Podcast"),
        id3_frame(4, b"COMM", &[&[3][..], b"eng", b"\0", b"Show notes at example.com"].concat()),
        id3_frame(4, b"APIC", &picture),
        id3_frame(4, b"CHAP", &chapter("ch1", 0, 930_500, &title("Introduction"))),
        id3_frame(4, b"CHAP", &chapter("ch2", 930_500, 1_800_000, &title("Interview"))),
        id3_frame(4, b"CTOC", &toc),
        vec![0; 32]
    ]
    .concat();
    id3_tag(4, 0, &body)
}

/// Builds `song.mp3`: an ID3v2.3 tag with one ISO-8859-1 title
fn song_mp3() -> Vec<u8>
{
    id3_tag(3, 0, &id3_frame(3, b"TIT2", b"\x00Amazing Song Title"))
}

/// Builds the `moov` of `clip.m4a`: one AAC track of three 1024-sample frames and iTunes metadata
fn clip_moov(chunk_offset: u32) -> Vec<u8>
{
    // 2026-11-06 in seconds since 1904
    let created = 3_845_318_400;
    let mut mvhd = [fields(&[created, created, 1000, 70, 0x0001_0000]), vec![0x01, 0, 0, 0], vec![0; 8]].concat();
    mvhd.extend(fields(&[0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000]));
    mvhd.extend([0; 24]);
    mvhd.extend(fields(&[2]));

    let mut tkhd = tkhd_fields(1);
    tkhd[0..8].copy_from_slice(&fields(&[created, created]));
    tkhd[16..20].copy_from_slice(&70u32.to_be_bytes());
    tkhd[32..34].copy_from_slice(&[0x01, 0]);

    let mdhd = [fields(&[created, created, 44100, 3072]), vec![0x15, 0xC7, 0, 0]].concat();
    let hdlr = |handler: &[u8; 4], name: &[u8]| isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], handler, &[0; 12], name].concat()));

    // AAC LC, 44.1 kHz stereo: ES_Descriptor with decoder configuration, AudioSpecificConfig and SL configuration
    let esds = isobmff_box(b"esds", &full_box_payload(0, 0, &[3, 25, 0, 1, 0, 4, 17, 0x40, 0x15, 0, 0, 0, 0, 1, 0xF4, 0, 0, 1, 0xF4, 0, 5, 2, 0x12, 0x10, 6, 1, 2]));
    let mp4a = isobmff_box(b"mp4a", &[&[0, 0, 0, 0, 0, 0, 0, 1][..], &[0; 8], &[0, 2, 0, 16, 0, 0, 0, 0], &(44100u32 << 16).to_be_bytes(), &esds].concat());
    let stbl = [
        isobmff_box(b"stsd", &full_box_payload(0, 0, &[&fields(&[1])[..], &mp4a].concat())),
        isobmff_box(b"stts", &full_box_payload(0, 0, &fields(&[1, 3, 1024]))),
        isobmff_box(b"stsc", &full_box_payload(0, 0, &fields(&[1, 1, 3, 1]))),
        isobmff_box(b"stsz", &full_box_payload(0, 0, &fields(&[0, 3, 6, 6, 6]))),
        isobmff_box(b"stco", &full_box_payload(0, 0, &fields(&[1, chunk_offset])))
    ]
    .concat();
    let dref = isobmff_box(b"dref", &[full_box_payload(0, 0, &fields(&[1])), isobmff_box(b"url ", &full_box_payload(0, 1, &[]))].concat());
    let minf = [isobmff_box(b"smhd", &full_box_payload(0, 0, &[0; 4])), isobmff_box(b"dinf", &dref), isobmff_box(b"stbl", &stbl)].concat();
    let mdia = [isobmff_box(b"mdhd", &full_box_payload(0, 0, &mdhd)), hdlr(b"soun", b"SoundHandler\0"), isobmff_box(b"minf", &minf)].concat();
    let trak = [isobmff_box(b"tkhd", &full_box_payload(0, 3, &tkhd)), isobmff_box(b"mdia", &mdia)].concat();

    let item = |code: &[u8; 4], type_code: u8, value: &[u8]| isobmff_box(code, &isobmff_box(b"data", &[&[0, 0, 0, type_code, 0, 0, 0, 0][..], value].concat()));
    let ilst = [item(b"\xA9nam", 1, b"Inside the Drill"), item(b"\xA9ART", 1, b"The Drill Podcast"), item(b"trkn", 0, &[0, 0, 0, 42, 0, 0, 0, 0])].concat();
    let meta = isobmff_box(b"meta", &[full_box_payload(0, 0, &[]), hdlr(b"mdir", b"\0"), isobmff_box(b"ilst", &ilst)].concat());

    isobmff_box(b"moov", &[isobmff_box(b"mvhd", &full_box_payload(0, 0, &mvhd)), isobmff_box(b"trak", &trak), isobmff_box(b"udta", &meta)].concat())
}

/// Builds `clip.m4a`: an M4A file whose chunk offset points at its `mdat` payload
fn clip_m4a() -> Vec<u8>
{
    let ftyp = isobmff_box(b"ftyp", b"M4A \0\0\0\0M4A mp42isom");
    let chunk_offset = (ftyp.len() + clip_moov(0).len() + 8) as u32;
    [ftyp, clip_moov(chunk_offset), isobmff_box(b"mdat", &[0x21; 18])].concat()
}

/// Builds `broken.mp4`: a truncated movie header and a sample table whose durations cover one sample too many
fn broken_mp4() -> Vec<u8>
{
    let stbl = [isobmff_box(b"stts", &full_box_payload(0, 0, &fields(&[1, 4, 1024]))), isobmff_box(b"stsz", &full_box_payload(0, 0, &fields(&[6, 3])))].concat();
    let trak = isobmff_box(b"trak", &isobmff_box(b"mdia", &isobmff_box(b"minf", &isobmff_box(b"stbl", &stbl))));
    let moov = isobmff_box(b"moov", &[isobmff_box(b"mvhd", &full_box_payload(0, 0, &[0; 16])), trak].concat());
    [isobmff_box(b"ftyp", b"isom\0\0\0\0isomiso2"), moov].concat()
}

/// Returns the content of the example file `name`
fn example_file(name: &str) -> Option<Vec<u8>>
{
    match name
    {
        | "podcast.mp3" => Some(podcast_mp3()),
        | "song.mp3" => Some(song_mp3()),
        | "clip.m4a" => Some(clip_m4a()),
        | "broken.mp4" => Some(broken_mp4()),
        | _ => None
    }
}

/// Runs the example command `command` in `directory` and returns what the example shows
fn run_example(command: &str, directory: &Path) -> String
{
    let invocation = command.strip_prefix("$ the-drill ").unwrap_or_else(|| panic!("example command must start with '$ the-drill ': {}", command));
    let show_stderr = invocation.contains("> /dev/null");
    let show_status = invocation.contains("echo \"exit status $?\"");
    let args: Vec<&str> = invocation.split([';', '>']).next().unwrap_or_default().split_whitespace().collect();

    for name in &args
    {
        if let Some(bytes) = example_file(name)
        {
            fs::write(directory.join(name), bytes).unwrap();
        }
    }
    let output = Command::new(env!("CARGO_BIN_EXE_the-drill")).args(&args).current_dir(directory).output().unwrap();
    let mut shown = String::from_utf8_lossy(
        if show_stderr == true
        {
            &output.stderr
        }
        else
        {
            &output.stdout
        }
    )
    .into_owned();
    if show_status == true
    {
        shown.push_str(&format!("exit status {}\n", output.status.code().unwrap_or(-1)));
    }
    shown
}

/// Removes trailing whitespace from every line, which Markdown editors do not preserve
fn normalize(text: &str) -> String
{
    text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim_end().to_string()
}

#[test]
fn test_readme_examples_match_the_binary()
{
    let readme_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("README.md");
    let readme = fs::read_to_string(&readme_path).unwrap();
    let directory = std::env::temp_dir().join(format!("the-drill-readme-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();

    let lines: Vec<&str> = readme.lines().collect();
    let mut updated: Vec<String> = Vec::new();
    let mut mismatches = Vec::new();
    let mut examples = 0;
    let mut index = 0;
    while index < lines.len()
    {
        updated.push(lines[index].to_string());
        if lines[index].trim() == MARKER
        {
            assert_eq!(lines.get(index + 1).map(|line| line.trim()), Some("```text"), "an example marker must precede a text block (line {})", index + 1);
            let command = lines[index + 2];
            let end = (index + 3..lines.len()).find(|&line| lines[line].trim() == "```").expect("unterminated example block");
            let expected = lines[index + 3..end].join("\n");
            let actual = run_example(command, &directory);
            if normalize(&expected) != normalize(&actual)
            {
                mismatches.push(format!("{}\n--- README\n{}\n--- binary\n{}", command, normalize(&expected), normalize(&actual)));
            }
            updated.extend(["```text".to_string(), command.to_string()]);
            updated.extend(normalize(&actual).lines().map(str::to_string));
            updated.push("```".to_string());
            examples += 1;
            index = end + 1;
        }
        else
        {
            index += 1;
        }
    }
    fs::remove_dir_all(&directory).unwrap();

    if std::env::var("README_UPDATE").is_ok_and(|value| value == "1") == true
    {
        fs::write(&readme_path, updated.join("\n") + "\n").unwrap();
        return;
    }
    assert!(examples >= 5, "README has only {} tested examples", examples);
    assert!(mismatches.is_empty(), "README examples differ from the binary (run with README_UPDATE=1 to refresh):\n\n{}", mismatches.join("\n\n"));
}
