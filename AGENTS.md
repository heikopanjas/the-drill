# Agent Instructions for The Drill

**Last updated:** November 29, 2025 (session update)

## Project Overview
This is a Rust project called "the-drill" - a diagnostic tool focused on dissecting ID3v2 tags (MP3 files) and ISO Base Media File Format (ISOBMFF) containers. The project runs on macOS, Windows, and Linux with a modular architecture and CLI interface.

## Mission Statement

The Drill is a Rust-based diagnostic CLI for dissecting ID3v2 tags and ISO Base Media File Format containers. Its purpose is to provide detailed, specification-aware analysis of media metadata and container structures across macOS, Windows, and Linux, with modular dissectors, rich diagnostic output, and format-specific data display for debugging and inspection workflows.

## Technology Stack

- **Language:** Rust
- **Framework:** CLI application using `clap`
- **Version Control:** Git
- **Package Manager:** Cargo
- **License:** [project license not specified]

## Session Protocol

When starting a new session, read this entire file and confirm you have
understood the project instructions before proceeding. Summarize the project
purpose and key conventions briefly. Do not make changes until you have
confirmed your understanding.

## Primary Instructions

- Avoid making assumptions. If you need additional context to accurately answer the user, ask the user for the missing information. Be specific about which context you need.
- Always provide the name of the file in your response so the user knows where the code goes.
- Always break code up into modules and components so that it can be easily reused across the project.
- All code you write MUST be fully optimized. ‘Fully optimized’ includes maximizing algorithmic big-O efficiency for memory and runtime, following proper style conventions for the code, language (e.g. maximizing code reuse (DRY)), and no extra code beyond what is absolutely necessary to solve the problem the user provides (i.e. no technical debt). If the code is not fully optimized, you will be fined $100.

### Working Together

This file (`AGENTS.md`) is the primary instructions file for AI coding assistants working on this project. Agent-specific instruction files (such as `.github/copilot-instructions.md`, `CLAUDE.md`) reference this document, maintaining a single source of truth.

When initializing a session or analyzing the workspace, refer to instruction files in this order:

1. `AGENTS.md` (this file - primary instructions and single source of truth)
2. Agent-specific reference file (if present - points back to AGENTS.md)

### Update Protocol (CRITICAL)

**PROACTIVELY update this file (`AGENTS.md`) as we work together.** Whenever you make a decision, choose a technology, establish a convention, or define a standard, you MUST update AGENTS.md immediately in the same response.

**Update ONLY this file (`AGENTS.md`)** when coding standards, conventions, or project decisions evolve. Do not modify agent-specific reference files unless the reference mechanism itself needs changes.

**When to update** (do this automatically, without being asked):

- Technology choices (build tools, languages, frameworks)
- Directory structure decisions
- Coding conventions and style guidelines
- Architecture decisions
- Naming conventions
- Build/test/deployment procedures

**How to update AGENTS.md:**

- Maintain the "Last updated" timestamp at the top
- Add content to the relevant section (Project Overview, Coding Standards, etc.)
- Add entries to the "Recent Updates & Decisions" log at the bottom with:
  - Date (with time if multiple updates per day)
  - Brief description
  - Reasoning for the change
- Preserve this structure: title header → timestamp → main instructions → "Recent Updates & Decisions" section

## Development Guidelines

### CRITICAL: VSCode Terminal Limitations

**⚠️ NEVER use terminal commands to write large amounts of text to files!**

The VSCode terminal CRASHES when attempting to insert large text blocks (>50 lines) using:
- `cat` with heredoc (`cat > file << EOF`)
- `echo` with multi-line strings
- Python scripts with large string literals
- Any command that streams large text output

**ALWAYS use these tools instead:**
- ✅ `create_file` tool - for creating new files with any amount of content
- ✅ `replace_string_in_file` tool - for editing existing files
- ✅ Terminal commands - ONLY for small operations (rm, mv, ls, grep, etc.)

**This is CRITICAL and must be followed to prevent terminal crashes!**

### Code Style & Standards
- Follow Rust best practices and idioms
- Ensure cross-platform compatibility (macOS, Windows, Linux)
- Use explicit boolean comparisons: `if condition == true` and `if condition == false` instead of `if condition` and `if !condition`

#### Commit Message Guidelines

See skill: `git-workflow`

### Project Structure

- Source code in `src/`
- Main entry point: `src/main.rs` (CLI interface and dissector coordination)
- Core modules:
  - `src/media_dissector.rs` - Common trait for all dissectors
  - `src/dissector_builder.rs` - Builder pattern for automatic dissector selection
  - `src/unknown_dissector.rs` - Fallback dissector for unrecognized formats
  - `src/cli.rs` - CLI argument structures and commands
  - `src/hexdump.rs` - Hexdump formatting utility for displaying raw data

- ID3v2 modules (`src/id3v2/`):
  - `src/id3v2.rs` - Module entry point and re-exports
  - `src/id3v2/frame.rs` - ID3v2 frame data structure and parsing utilities
  - `src/id3v2/text_encoding.rs` - Text encoding types and decoding utilities
  - `src/id3v2/tools.rs` - Utility functions (synchsafe integers, unsynchronization, frame flags)
  - `src/id3v2/dissectors/v3.rs` - Specialized ID3v2.3 frame dissection
  - `src/id3v2/dissectors/v4.rs` - Specialized ID3v2.4 frame dissection
  - `src/id3v2/frames/text.rs` - Text Information Frame (T*** frames except TXXX)
  - `src/id3v2/frames/url.rs` - URL Link Frame (W*** frames except WXXX)
  - `src/id3v2/frames/user_text.rs` - User-Defined Text Information Frame (TXXX)
  - `src/id3v2/frames/user_url.rs` - User-Defined URL Link Frame (WXXX)
  - `src/id3v2/frames/comment.rs` - Comment Frame (COMM, USLT)
  - `src/id3v2/frames/attached_picture.rs` - Attached Picture Frame (APIC)
  - `src/id3v2/frames/unique_file_id.rs` - Unique File Identifier Frame (UFID)
  - `src/id3v2/frames/chapter.rs` - Chapter Frame (CHAP) from ID3v2 Chapter Frame Addendum
  - `src/id3v2/frames/table_of_contents.rs` - Table of Contents Frame (CTOC)

- ISOBMFF modules (`src/isobmff/`):
  - `src/isobmff.rs` - Module entry point and re-exports
  - `src/isobmff/box.rs` - ISOBMFF box data structure and container type detection
  - `src/isobmff/content.rs` - Content enum and re-exports for all box types
  - `src/isobmff/dissector.rs` - ISO Base Media File Format (MP4, MOV, M4A, etc.) box dissection
  - `src/isobmff/itunes_metadata.rs` - iTunes metadata box content parsing and data types
  - `src/isobmff/boxes/file_type.rs` - FileTypeBox (ftyp)
  - `src/isobmff/boxes/movie_header.rs` - MovieHeaderBox (mvhd)
  - `src/isobmff/boxes/track_header.rs` - TrackHeaderBox (tkhd)
  - `src/isobmff/boxes/media_header.rs` - MediaHeaderBox (mdhd)
  - `src/isobmff/boxes/handler.rs` - HandlerBox (hdlr)
  - `src/isobmff/boxes/media_info_header.rs` - VideoMediaHeaderBox, SoundMediaHeaderBox, NullMediaHeaderBox
  - `src/isobmff/boxes/data_reference.rs` - DataReferenceBox, UrlEntryBox, UrnEntryBox
  - `src/isobmff/boxes/sample_table.rs` - Sample table boxes (stsd, stts, stsc, stsz, stco, co64)
  - `src/isobmff/boxes/edit_list.rs` - EditListBox (elst)
  - `src/isobmff/boxes/chapter.rs` - ChapterBox (chap)
  - `src/isobmff/boxes/metadata_keys.rs` - MetadataMeanBox, MetadataNameBox (mean, name)

- Use Cargo for dependency management and builds
- Follow "one struct/trait per file" organization principle
- Organized into hierarchical module structure with clear separation between ID3v2 and ISOBMFF code

### Dependencies

- `clap 4.5` with derive features for CLI argument parsing
- `owo-colors 4.1` for enhanced colored output formatting

### Technical Implementation

- **Common Dissector Trait**: All dissectors implement the `MediaDissector` trait providing unified interface with `dissect_with_options()`, `can_handle()`, and metadata methods
- **Dissector Builder Pattern**: `DissectorBuilder` analyzes file headers and returns the appropriate dissector automatically
- **ID3v2 Support**: Specification-compliant parsing for ID3v2.3 and ID3v2.4 with proper unsynchronization handling, frame flag interpretation, and UTF-16 text support
- **ISOBMFF Support**: Hierarchical box parsing for ISO Base Media File Format containers (MP4, MOV, M4A, M4V, 3GP, etc.) with recursive container support
- **File Format Detection**: Automatic detection based on file headers (ID3 tags, MPEG sync patterns, ISOBMFF ftyp boxes)
- **CLI Interface**: Subcommand-based interface with `dissect` command for file analysis
- **Cross-Platform**: Windows, macOS, and Linux compatibility with proper terminal color support

## Best Practices

### When Updating This Repository

1. **Maintain Consistency**: Keep code style consistent across the codebase
2. **Test First**: Write tests before implementing features when applicable
3. **Document Changes**: Update documentation when changing functionality
4. **Code Review**: Follow the established project conventions and verify architecture, formatting, diagnostics, and CLI behavior before considering work complete
5. **Date Changes**: Update the "Last updated" timestamp in this file when making changes
6. **Log Updates**: Add entries to "Recent Updates & Decisions" section below

### Development Guidelines

- Use terminology "dissect" rather than "parse" for media analysis operations
- Prefer "ID3v2" terminology over "MP3" when discussing metadata structures
- Maintain specification compliance for ID3v2.3/2.4 standards

### Security & Safety

- Never include API keys, tokens, or credentials in code
- Always require explicit human confirmation before commits
- Maintain conventional commit message standards
- Keep change history transparent through commit messages

### Testing

- Unit tests: Prefer colocated Rust unit tests in the same file under `#[cfg(test)]` when applicable
- Integration tests: Add under `tests/` when cross-module behavior needs verification
- Test coverage requirements: No explicit numeric threshold documented; ensure changed behavior is validated appropriately
- Testing framework: Rust built-in test framework via `cargo test`

### Documentation

- Code comments: Document public APIs with rustdoc comments; use implementation comments to explain why, not what
- API documentation: Rustdoc in source files
- README updates: Keep README updated with project status and usage
- Changelog: Maintain this agent instructions file as the evolving project decision log

## Rust Coding Standards

Load the `rust-coding-conventions` skill before writing, reviewing, or refactoring Rust code.
Load the `rust-build-commands` skill when building or running the project.

## Development Workflow

1. Make changes following the guidelines above
2. Test changes with `cargo run -- dissect <file>` to test file dissection (use `--header`, `--data`, `--verbose`, `--dump`, or `--all` options as needed)
3. Run `cargo build` to ensure compilation
4. Use `cargo run -- --help` to verify CLI interface
5. **NEVER commit automatically** - only commit when explicitly requested by the user
6. Use conventional commits format for commit messages when requested
7. Update this file when significant architectural decisions are made

## Commit Protocol

- **NEVER commit automatically** — always wait for explicit user confirmation
- Stage changes, write a conventional commits message (max 50-char subject, 72-char body lines), then commit
- Load the `git-workflow` skill for the full message format, character limits, and examples before committing
- Version bump commits: always include both `Cargo.toml` and `Cargo.lock`

### Git Commit Signing

**CRITICAL:** Always use `required_permissions: ["all"]` when running git commit commands!

The repository uses SSH commit signing. Running git commands in the sandbox blocks access to the SSH agent, resulting in unsigned commits that won't show as "Verified" on GitHub.

- ✅ **Correct:** `required_permissions: ["all"]` - commits will be properly signed
- ❌ **Wrong:** Using `--no-gpg-sign` to bypass signing errors
- ❌ **Wrong:** Running in sandbox or with only `["git_write"]` permission

## Semantic Versioning

Automatically bump the project version after every code change and include it in the same commit. Load the `semantic-versioning` skill for the full PATCH/MINOR/MAJOR decision rules.

### Important Notes

- Use terminology "dissect" rather than "parse" for media analysis operations
- Prefer "ID3v2" terminology over "MP3" when discussing metadata structures
- Maintain specification compliance for ID3v2.3/2.4 standards

---

## Recent Updates & Decisions

### 2025-09-03

- **Initial setup**: Created initial agent instructions file for new Rust project
- **Reasoning**: Establishing development standards and workflow from the beginning of the project
- **Cross-platform requirement**: Added multi-platform compatibility requirement (macOS, Windows, Linux)
- **Reasoning**: Ensuring supertool works across all major desktop operating systems
- **Core architecture implementation**: Built modular architecture with separate dissector modules
- **Reasoning**: Separation of concerns between ID3v2 and ISO BMFF parsing logic
- **ID3v2 parser fixes**: Fixed critical issues in MP3 ID3v2 parsing implementation
- **Reasoning**: Aligned implementation with official ID3v2.3/2.4 specifications for accurate parsing
- **Terminology precision**: Renamed "parser" to "dissector" throughout codebase
- **Reasoning**: "Dissector" better reflects the analysis nature of the tool
- **Module structure finalized**:
  - `id3v2_dissector.rs` (ID3v2 header parsing and version dispatch)
  - `id3v2_3_dissector.rs` (specialized ID3v2.3 frame dissection)
  - `id3v2_4_dissector.rs` (specialized ID3v2.4 frame dissection)
  - `isobmff_dissector.rs` (ISO BMFF box parsing)
  - `id3v2_tools.rs` (utility functions for synchsafe integers, unsynchronization)
- **Reasoning**: Clean separation allows for maintainable, testable code with clear responsibilities
- **CLI interface completed**: Subcommand-based interface with `dissect` command
- **Reasoning**: Professional tool structure that can be extended with additional commands
- **ID3v2 dissector split**: Separated version-specific frame parsing into dedicated modules
- **Reasoning**: ID3v2.3 and ID3v2.4 have different parsing requirements (big-endian vs synchsafe integers, different frame flags), splitting improves code clarity and maintainability
- **Common dissector trait implementation**: Added `MediaDissector` trait and `DissectorBuilder` pattern
- **Reasoning**: Provides unified interface for all dissector types, enables automatic format detection and dissector selection, makes code more extensible and maintainable following Rust trait-based design patterns
- **Separate ID3v2 dissector implementations**: Moved `MediaDissector` trait implementations to individual dissector files (id3v2_3_dissector.rs, id3v2_4_dissector.rs, isobmff_dissector.rs)
- **Reasoning**: Each dissector now owns its complete implementation including format detection logic, making the codebase more modular and maintainable. Common ID3v2 functionality remains in id3v2_tools.rs for shared use.
- **Modular restructuring completed**: Implemented "one struct/trait per file" organization principle
- **Reasoning**: Split original `dissector.rs` into separate files: `media_dissector.rs` (trait), `dissector_builder.rs` (builder struct), `unknown_dissector.rs` (fallback struct), and `cli.rs` (CLI structures). This follows Rust best practices for maintainable, focused modules with single responsibilities, making the codebase easier to navigate and modify.
- **ID3v2 frame structure implementation**: Created `Id3v2Frame` struct for standardized frame representation
- **Reasoning**: Added dedicated data structure in `id3v2_frame.rs` to encapsulate frame header data (ID, size, flags) and content with version-specific parsing methods. Includes comprehensive frame type descriptions and flag interpretation for both ID3v2.3 and ID3v2.4, providing a clean API for frame manipulation and analysis.
- **Frame struct redesigned for version independence**: Removed version dependency from `Id3v2Frame` struct and moved parsing logic to respective dissectors
- **Reasoning**: Frame structs should be version-agnostic data containers. Moved `parse_id3v2_3_frame()` and `parse_id3v2_4_frame()` functions to their respective dissector modules along with comprehensive lists of valid frame IDs per specification. This separation of concerns makes the frame struct reusable across versions while keeping version-specific logic properly isolated in dissector modules.
- **Frame description centralized**: Moved frame description functionality from `Id3v2Frame` to `id3v2_tools.rs` as unified function
- **Reasoning**: Frame descriptions should be unified across ID3v2 versions rather than duplicated in the frame struct. Added `get_frame_description()` function in `id3v2_tools.rs` that provides human-readable descriptions for all frame types from both ID3v2.3 and ID3v2.4 specifications, creating a single source of truth for frame information.
- **ID3v2 chapter support implementation**: Added comprehensive support for CHAP and CTOC frames from ID3v2 Chapter Frame Addendum
- **Reasoning**: CHAP (Chapter) and CTOC (Table of Contents) frames were missing from the implementation, which prevented proper dissection of audio files with chapter information. Added frame IDs to both ID3v2.3 and ID3v2.4 dissectors, enhanced `Id3v2Frame` struct with `embedded_frames` field to support nested sub-frames in CHAP frames, and implemented parsing functions `parse_chap_frame()` and `parse_ctoc_frame()` that correctly handle the complex structure including element IDs, timing information, flags, child elements, and embedded sub-frames as specified in the ID3v2 Chapter Frame Addendum specification.
- **Frame types modularization**: Split `id3v2_frame_types.rs` into individual files following "one struct/trait per file" principle
- **Reasoning**: Separated large consolidated frame types file into focused modules: `id3v2_text_encoding.rs` (common text encoding utilities), `id3v2_text_frame.rs`, `id3v2_url_frame.rs`, `id3v2_user_text_frame.rs`, `id3v2_user_url_frame.rs`, `id3v2_comment_frame.rs`, `id3v2_attached_picture_frame.rs`, and `id3v2_unique_file_id_frame.rs`. This improves code maintainability, follows Rust best practices for module organization, and makes the codebase easier to navigate and modify. Each frame type now has its own dedicated file with clear responsibilities, while common text encoding functionality is shared through the `id3v2_text_encoding` module.
- **CHAP and CTOC frame types added**: Implemented dedicated modules for Chapter (CHAP) and Table of Contents (CTOC) frames
- **Reasoning**: Added complete support for ID3v2 Chapter Frame Addendum specification with `id3v2_chapter_frame.rs` and `id3v2_table_of_contents_frame.rs` modules. These frame types are essential for audio files with chapter information (podcasts, audiobooks, etc.). CHAP frames contain element ID, timing information, byte offsets, and embedded sub-frames. CTOC frames contain element ID, flags, child element lists, and embedded sub-frames. Both frame types include proper embedded frame parsing that handles different ID3v2 versions (synchsafe vs regular integers, different header sizes). Integration includes adding variants to `Id3v2FrameContent` enum and parsing logic in `parse_content()` method.
- **Modular ID3v2 frame type system completed**: Implemented comprehensive frame parsing system with dedicated modules following "one struct/trait per file" principle
- **Reasoning**: Created complete modular architecture with `Id3v2Frame` struct containing `Id3v2FrameContent` enum for all supported frame types. Each frame type has its own dedicated module with specialized parsing logic: text frames, URL frames, user-defined frames, comments, pictures, unique file IDs, and chapter frames. Added unified text encoding system in `id3v2_text_encoding.rs` for consistent text handling across all frame types. Integrated structured frame parsing into both ID3v2.3 and ID3v2.4 dissectors, replacing raw content preview with properly parsed and formatted frame information. This provides clean separation of concerns, type safety, and extensibility for future frame type additions.
- **Frame-specific logic encapsulation**: Moved embedded frame parsing from `id3v2_tools.rs` to respective frame modules
- **Reasoning**: Refactored `parse_embedded_frames()` function from the generic `id3v2_tools.rs` into `ChapterFrame::parse_embedded_frames()` and `TableOfContentsFrame::parse_embedded_frames()` methods. This makes `id3v2_tools.rs` truly frame-type and version-agnostic, containing only core utilities like synchsafe integer decoding, unsynchronization removal, and frame flag interpretation. Frame-specific parsing logic now belongs in the appropriate frame modules, following proper separation of concerns and improving code maintainability.
- **Comprehensive diagnostic system implemented**: Added detailed error reporting and diagnostic output throughout the parsing pipeline
- **Reasoning**: Enhanced `id3v2_dissector.rs`, `id3v2_3_dissector.rs`, and `id3v2_tools.rs` with comprehensive diagnostic output including raw byte inspection, synchsafe integer validation, frame parsing status, and error reporting. Added validation for synchsafe format violations, size sanity checks, and detailed frame-by-frame parsing diagnostics. This enables identification of parsing issues, corrupted files, and specification violations. Diagnostics include color-coded output for different message types (errors, warnings, info) and summary statistics for parsed frames, errors, and unprocessed bytes. Essential for debugging sample files with large or unusual tag structures.
- **Podcast-aware size limits implemented**: Adjusted tag size limits to accommodate real-world podcast content with chapter images
- **Reasoning**: Increased tag size limits from 10MB to 100MB hard limit to support podcast MP3s with embedded images in CHAP frames. Modern podcasts can have dozens of chapters each with embedded artwork, easily resulting in 20-50MB+ ID3v2 tags. Added tiered warning system (10MB = info, 50MB = warning, 100MB = error) and enhanced statistics showing chapter count, image count, total image size, and large frame detection. This ensures the tool works with legitimate large podcast files while still detecting truly corrupted data. Addresses real-world usage patterns where podcast publishers embed chapter-specific images.
- **Removed obsolete ID3v2 dissector module**: Deleted `src/id3v2_dissector.rs` file and updated module structure
- **Reasoning**: The `id3v2_dissector.rs` module was no longer needed with the current architecture where ID3v2.3 and ID3v2.4 dissectors handle their own parsing logic independently. Removing this file simplifies the module structure and eliminates redundant code. The current architecture with separate `id3v2_3_dissector.rs` and `id3v2_4_dissector.rs` modules provides cleaner separation of version-specific logic without needing a central dispatch module.
- **Enhanced COMM and USLT frame display**: Added rich frame data display for Comment frames (COMM and USLT)
- **Reasoning**: Comment frames now display detailed parsed information similar to TEXT frame display, including encoding, language code, description, and text content. This provides consistent formatting across frame types and better visibility into comment frame structure. The display truncates long text content (>100 characters) with ellipsis for readability while preserving the language and description fields that are unique to comment frames.
- **Fixed frame display formatting**: Added missing newline at the end of frame display output
- **Reasoning**: Frame display output was missing a trailing newline, causing diagnostic messages from the dissector to appear on the same line as frame information. Added `writeln!(f)?;` at the end of the `Display` implementation for `Id3v2Frame` to ensure proper line separation and improve output readability.
- **Enhanced frame visual separation**: Added blank line after each frame display for better readability
- **Reasoning**: Added an additional `writeln!(f)?;` to create visual separation between frame displays and diagnostic output, making it easier to distinguish individual frames in the output and improving overall readability of the dissector results.
- **Rich display for CHAP and CTOC frames**: Implemented detailed display formatting for Chapter and Table of Contents frames
- **Reasoning**: Added comprehensive display support for CHAP (Chapter) and CTOC (Table of Contents) frames in the `Display` trait implementation for `Id3v2Frame`. CHAP frames now show element ID, time range with calculated duration, byte offsets (when used), and embedded sub-frames with descriptions. CTOC frames display element ID, flags (top-level and ordered status), numbered child element lists, and embedded sub-frames. This provides rich, human-readable output for podcast chapter information, making the tool much more useful for analyzing audio files with chapter metadata. The display includes proper formatting with indentation and truncation for long content.
- **Enhanced CHAP timestamp formatting**: Updated CHAP frame time display to use human-readable 'hh:mm:ss.ms' format instead of raw milliseconds
- **Reasoning**: Added `format_timestamp()` helper function that converts milliseconds to 'hh:mm:ss.ms' format for better readability. CHAP frames now display start time, end time, and duration in formats like "00:32:22.877 - 01:01:36.586 (duration: 00:29:13.709)" instead of raw milliseconds. This makes chapter timing information much more accessible to users analyzing podcast and audiobook files, allowing them to easily understand chapter structure and navigate content. The formatting properly handles hours, minutes, seconds, and milliseconds with zero-padding for consistent display.
- **Rich embedded frame display**: Enhanced CHAP and CTOC frames to show detailed information for embedded sub-frames
- **Reasoning**: Added comprehensive rich display for embedded frames within CHAP and CTOC frames, reusing the existing frame display implementation for consistency. The enhancement includes proper content parsing of embedded frames and specialized display for different frame types: TEXT frames show encoding and values, APIC frames display MIME type, picture type with description, and data size in bytes, URL frames show URLs with descriptions, and COMMENT frames display language and text content. This provides users with complete visibility into chapter metadata including embedded artwork, links, and descriptions, making the tool significantly more useful for detailed podcast and audiobook analysis. The implementation ensures embedded frames are parsed with their content during CHAP/CTOC parsing for optimal performance and data availability.
- **Enhanced top-level APIC and UFID frame display**: Added rich data display for top-level APIC and UFID frames
- **Reasoning**: Enhanced the main frame display implementation to show detailed information for APIC (Attached Picture) frames including encoding, MIME type, picture type with human-readable description, optional description text, and data size in bytes. Also added display support for UFID (Unique File Identifier) frames showing owner identifier and identifier data size. This provides consistent rich display for these frame types whether they appear as top-level frames or embedded within chapter frames, improving the tool's usefulness for analyzing media files with cover art and unique identifiers. The display format matches the embedded frame display for consistency.
- **Enhanced embedded TEXT frame display**: Updated embedded TEXT frames to match the comprehensive top-level TEXT frame display format
- **Reasoning**: Enhanced the embedded TEXT frame display in both CHAP and CTOC frames to match the comprehensive top-level TEXT frame display format. The embedded frames now support multiple strings display with proper enumeration, consistent encoding display, proper "Value" labeling, and the same text truncation logic as top-level frames. This provides consistent user experience across all TEXT frame contexts, whether they appear as standalone frames or embedded within chapter structures. The enhancement ensures that complex TEXT frames with multiple values are properly displayed in embedded contexts, maintaining the same level of detail and formatting standards throughout the tool's output.
- **Dead code cleanup**: Removed unused methods and optimized frame content representation
- **Reasoning**: Cleaned up dead code warnings by removing unused constructor methods (`new_with_content`, `new_with_embedded`, `new_complete`) and accessor methods (`id()`, `size()`, `flags()`, `data()`, `is_valid_id()`, `total_size()`, `supports_embedded_frames()`, `embedded_frames()`, `has_embedded_frames()`, `is_parsed()`) from `Id3v2Frame` struct since the fields are public and directly accessible. Also removed unused `all_strings()` method from `TextFrame` and converted `Binary(Vec<u8>)` variant to `Binary` unit variant since the inner data was never accessed (raw data remains available in `Id3v2Frame.data` field). This eliminates compiler warnings while maintaining full functionality and improving code clarity by removing redundant interfaces.

### 2025-09-06

- **Frame display refactoring**: Moved frame-specific display logic from central nested loops to individual frame type implementations
- **Reasoning**: Refactored the large, duplicated display logic in `Id3v2Frame::fmt()` method by implementing `Display` trait for each frame content type (`TextFrame`, `UrlFrame`, `UserTextFrame`, `UserUrlFrame`, `CommentFrame`, `AttachedPictureFrame`, `UniqueFileIdFrame`, `ChapterFrame`, `TableOfContentsFrame`) and `Id3v2FrameContent` enum. Created helper functions `display_embedded_frame_content()` and `format_embedded_display()` in `id3v2_chapter_frame.rs` to handle embedded frame formatting with proper indentation and text truncation. This eliminates the nested loops with nearly identical logic for embedded frames in CHAP and CTOC display, improves code maintainability by putting frame-specific formatting in the appropriate modules, reduces code duplication, and follows the single responsibility principle. The main `Id3v2Frame::fmt()` implementation is now much cleaner and simply delegates to the frame content's own display implementation.
- **Enhanced diagnostic output formatting**: Reformatted frame parsing diagnostic output for improved readability and consistency
- **Reasoning**: Updated diagnostic output in both ID3v2.3 and ID3v2.4 dissectors to display frame information on a single line with comma separation instead of multiple lines. Changed "Frame at position" to "Frame offset" for more precise terminology. Added '0x' prefix to all hexadecimal numbers and applied proper padding based on data size (8-bit values with 2 digits, 16-bit values with 4 digits). The new format "Frame offset {}, ID bytes = [0x{:02X}, 0x{:02X}, 0x{:02X}, 0x{:02X}] (\"{}\"), Size bytes: [0x{:02X}, 0x{:02X}, 0x{:02X}, 0x{:02X}] = {} bytes, Flags: 0x{:04X}" provides all frame header information in a compact, consistent format that's easier to read and parse programmatically. This improves the diagnostic output quality for analyzing MP3 files with complex tag structures.
- **Removed text truncation for COMM and USLT frames**: Disabled text content truncation for comment frames to show complete lyrics and comments
- **Reasoning**: Removed the 100-character truncation limit in `CommentFrame::fmt()` method and simplified the `format_embedded_display()` helper function to not truncate text content for embedded frames. Comment frames (COMM) and unsynchronized lyrics (USLT) often contain important long-form content like full episode descriptions, song lyrics, or detailed comments that users need to see in their entirety. The truncation was hiding valuable content and making the tool less useful for analyzing podcast metadata and song lyrics. Both top-level and embedded comment frames now display their complete text content, improving the tool's utility for content analysis.
- **Display formatting unification**: Unified display formatting between top-level and embedded frames by removing hardcoded indentation from individual frame implementations
- **Reasoning**: Completed comprehensive formatting unification by removing hardcoded 4-space indentation from all frame Display implementations (`TextFrame`, `UrlFrame`, `UserTextFrame`, `UserUrlFrame`, `CommentFrame`, `AttachedPictureFrame`, `UniqueFileIdFrame`, `ChapterFrame`, `TableOfContentsFrame`). Updated the main `Id3v2Frame::fmt()` method to add 4-space indentation when displaying frame content, and modified `format_embedded_display()` helper function to add 10-space indentation for embedded frames. This eliminates the previous inconsistency where embedded frames had different indentation (10 spaces vs 4 spaces for top-level) due to hardcoded indentation plus additional context indentation. The unified approach makes frame Display implementations context-agnostic and allows caller-controlled indentation, resulting in consistent formatting across all frame contexts while making the code more compact and maintainable. All frame types now use the same base formatting logic without hardcoded spacing assumptions.
- **Fixed embedded frame line formatting**: Corrected missing newlines between embedded frames in CHAP and CTOC display
- **Reasoning**: Fixed the `display_embedded_frame_content()` function in `id3v2_chapter_frame.rs` by changing all `write!(f, ...)` calls to `writeln!(f, ...)` for embedded frame content display. The issue was causing embedded frames to run together on the same line (e.g., "Intel 387 FPU"  [2] APIC - Attached picture") instead of appearing on separate lines. This formatting fix ensures proper visual separation between embedded frames in chapter displays, improving readability and maintaining consistent formatting throughout the tool's output. The fix applies to both CHAP and CTOC frames since they use the same helper function.
- **Embedded frame formatting alignment**: Unified embedded frame display format to match top-level frame formatting structure
- **Reasoning**: Completely refactored `display_embedded_frame_content()` function to format embedded frames using the same structure as top-level frames: "Frame: {ID} ({description}) - Size: {size} bytes" followed by properly indented frame content. Removed the previous numbered format "[{index}] {ID} - {description}" and eliminated the redundant `format_embedded_display()` function. Updated both CHAP and CTOC frame displays to remove numbered headers and rely on the unified formatting function. This provides consistent user experience where embedded frames look identical to top-level frames but with appropriate embedded indentation (10 spaces for frame header, 14 spaces for content), improving readability and maintaining formatting consistency throughout the tool's output. The change also removed dead code warnings by eliminating unused helper functions.
- **Enhanced embedded frame diagnostic display**: Added comprehensive frame header information to embedded frames matching top-level frame diagnostic output
- **Reasoning**: Extended `display_embedded_frame_content()` function to show detailed frame header information for embedded frames, including ID bytes in hexadecimal format, frame ID string, size, and flags. This provides the same level of diagnostic detail for embedded frames as top-level frames, displaying format like "Frame ID bytes = [0x54, 0x49, 0x54, 0x32] ("TIT2"), Size: 45 bytes, Flags: 0x0000" followed by the structured frame content. While embedded frames don't have file offsets (since they exist within parent frames), they now show all other available diagnostic information, maintaining consistency with the tool's comprehensive diagnostic output approach and helping users analyze complex frame structures in podcast chapters and table of contents.
- **Embedded frame parsing consolidation**: Consolidated duplicate `parse_embedded_frames` functions from CHAP and CTOC frame modules into a single shared utility function
- **Reasoning**: Moved the identical `parse_embedded_frames` method from both `ChapterFrame` and `TableOfContentsFrame` implementations to `id3v2_tools::parse_embedded_frames()` as a shared utility function. The functions were completely identical, parsing embedded frames with version-specific integer handling (synchsafe for ID3v2.4, big-endian for ID3v2.3), frame validation, and content parsing. This eliminates code duplication, follows DRY principles, centralizes embedded frame parsing logic in the tools module where it belongs as a common utility, and makes future maintenance easier by having a single implementation to update. Both CHAP and CTOC frames now call the centralized function, maintaining identical functionality while reducing codebase size and complexity.
- **Hexadecimal frame offset display**: Enhanced diagnostic output to display frame offsets in hexadecimal format with 8-byte padding
- **Reasoning**: Updated frame offset display in both ID3v2.3 and ID3v2.4 dissectors from decimal format to hexadecimal with 8-byte padding (`0x{:08X}`). Frame offsets now display as "Frame offset 0x00123456" instead of "Frame offset 1193046", providing more useful information for hex editor correlation and binary analysis. This change improves the diagnostic output's utility for developers analyzing file structures and debugging parsing issues, as hex offsets are the standard format used in hex editors and binary analysis tools. The 8-byte padding ensures consistent formatting regardless of file size.
- **Synchronized embedded frame diagnostic display**: Updated embedded frame display format to match top-level frame diagnostic output structure
- **Reasoning**: Modified `display_embedded_frame_content()` function in `id3v2_chapter_frame.rs` to display embedded frames using the same detailed diagnostic format as top-level frames: "ID bytes = [0x43, 0x48, 0x41, 0x50] ("CHAP"), Size bytes: [0x00, 0x05, 0x6C, 0xE3] = 355555 bytes, Flags: 0x0000". This synchronizes the display format between top-level and embedded frames, providing consistent detailed frame header information throughout the tool's output. While embedded frames cannot use colored output (due to Display trait limitations), they now show the same level of diagnostic detail as top-level frames, improving analysis consistency for complex frame structures like podcast chapters.
- **Frame offset storage in frame struct**: Added offset field to `Id3v2Frame` struct to store frame positions for both top-level and embedded frames
- **Reasoning**: Added `offset: Option<usize>` field to `Id3v2Frame` struct and updated all frame creation to use `new_with_offset()` constructor that stores the frame's position in the file. For top-level frames, this is the absolute file offset; for embedded frames, this is the relative position within the parent frame. Updated `parse_id3v2_3_frame()`, `parse_id3v2_4_frame()`, and `parse_embedded_frames()` functions to capture and store offset information during parsing. Modified `display_embedded_frame_content()` to show frame offsets in the same hexadecimal format as top-level frames: "Frame offset 0x{:08X}". This provides complete diagnostic information consistency between top-level and embedded frames, making the tool more useful for detailed binary analysis and debugging, and simplifies the architecture by storing offset data directly in the frame structure rather than trying to pass it through display functions.
- **Enhanced error messaging with owo-colors**: Added bright red colored output for invalid frame error messages using owo-colors crate
- **Reasoning**: Added `owo-colors 4.1` dependency to enhance error visibility and user experience. Updated all ERROR messages in both ID3v2.3 and ID3v2.4 dissectors to use `.bright_red()` formatting for better visual distinction of error conditions. The bright red coloring is applied to invalid frame ID messages, frame size errors, tag reading errors, and extended header size errors. This improves the diagnostic output by making error conditions immediately visible to users, following modern terminal application best practices for error reporting. The implementation maintains backward compatibility while significantly improving the user experience when analyzing problematic media files.
- **Removed statistics output**: Eliminated tag statistics display from both ID3v2.3 and ID3v2.4 dissectors
- **Reasoning**: Removed the "ID3v2.3 Tag Statistics:" and "ID3v2.4 Tag Statistics:" output sections along with all associated statistics tracking variables (frame_count, parsing_errors, invalid_frames, chapter_count, image_count, large_frames, total_image_bytes). This streamlines the output by focusing on the actual frame content and diagnostic information rather than summary statistics. The change eliminates redundant information and makes the tool's output more concise while maintaining all essential frame-by-frame analysis capabilities. Users can still see frame counts and processing information through the detailed frame-by-frame output and diagnostic messages.
- **Dead code cleanup**: Removed unused `new()` constructor method from `Id3v2Frame` struct
- **Reasoning**: Removed the unused `pub fn new()` method in `Id3v2Frame` implementation since all frame creation uses the `new_with_offset()` constructor instead. This eliminates the compiler warning about dead code and keeps the codebase clean by removing unused interfaces. The removal maintains full functionality while improving code quality and eliminating maintenance overhead for unused code paths.
- **Frame display formatting fix**: Removed extra blank line between top-level frames in output
- **Reasoning**: Removed the redundant `writeln!(f)?;` call in the `Id3v2Frame::fmt()` implementation that was adding an extra blank line for separation between frames. The output now has proper single-line spacing between frames instead of double spacing, making the diagnostic output more compact and easier to read while maintaining clear frame boundaries. This improves the visual presentation of frame-by-frame analysis results.
- **Standardized indentation to multiples of 4**: Completed comprehensive indentation standardization to use strict multiples of 4 spaces (4, 8, 12, 16)
- **Reasoning**: Successfully updated all indentation levels throughout the output to use consistent 4-space increments for better readability and standards compliance. Final hierarchy: diagnostic frame headers (4 spaces, was 2), main frame content (4 spaces, was 2), embedded frame headers (12 spaces, was 10), and embedded frame content (16 spaces, was 14). Fixed issues in both ID3v2.3/2.4 dissectors and embedded frame display functions in `id3v2_chapter_frame.rs`. The standardized indentation creates a clear visual hierarchy that makes the diagnostic output easier to parse visually and follows common formatting conventions. All levels now use proper multiples of 4 as requested by the user.
- **Enhanced embedded frame separation**: Added newline after each embedded frame display for improved readability
- **Reasoning**: Modified `display_embedded_frame_content()` function in `id3v2_chapter_frame.rs` to add a blank line (`writeln!(f)?;`) after each embedded frame is displayed. This provides clear visual separation between multiple embedded frames within CHAP and CTOC frames, making the output much more readable when analyzing podcast chapters with multiple embedded frames (titles, descriptions, images, etc.). The enhancement improves the tool's usability for complex media files with rich chapter metadata by ensuring each embedded frame stands out clearly in the diagnostic output.
- **Fixed embedded frame spacing**: Corrected double newlines between last embedded frame and next top-level frame
- **Reasoning**: Moved embedded frame separation logic from `display_embedded_frame_content()` to the calling loops in both `ChapterFrame::fmt()` and `TableOfContentsFrame::fmt()`. The loops now use enumeration to add newlines only between embedded frames (not after the last one), preventing double spacing between the last embedded frame of a chapter and the next top-level frame. This creates optimal spacing where embedded frames within a chapter are properly separated, but there's no excessive spacing between chapter boundaries and subsequent top-level frames.
- **Removed unused tokio dependency**: Eliminated tokio crate as it was not being used anywhere in the codebase
- **Reasoning**: Comprehensive search revealed no usage of tokio, async/await, or any asynchronous patterns in the entire codebase. The application is purely synchronous, making the tokio dependency unnecessary. Removing it reduces compilation time, binary size, and dependency complexity while maintaining all functionality. Updated dependency documentation to reflect the current minimal dependency set of clap and owo-colors only.
- **Removed text truncation from all text frames**: Eliminated character limits and truncation in text frame display output
- **Reasoning**: Removed all text truncation logic from text frame display implementations including `TextFrame` (80/100 character limits), `UserTextFrame` (100 character limit), embedded frame fallback display (60 character limit), and main frame fallback display (50 character limit). Text truncation was hiding valuable content, particularly problematic for longer content like episode descriptions, song lyrics, and detailed metadata. Users analyzing media files need to see complete text content to properly understand the metadata. The removal ensures all text frames display their full content regardless of length, improving the tool's utility for comprehensive media analysis.
- **Renamed CLI command from 'dissect' to 'debug'**: Updated command interface for better semantic clarity
- **Reasoning**: Renamed the main CLI subcommand from `dissect` to `debug` to better reflect the tool's diagnostic and analysis nature. Updated `cli.rs` command definition, `main.rs` pattern matching, and all documentation references including agent instructions and development workflow examples. The `debug` command name more accurately represents the tool's purpose as a debugging and diagnostic utility for media file analysis, aligning with common developer tooling conventions.
- **Added CLI debug output options**: Implemented `--header`, `--frames`, and `--all` flags for controlling debug command output
- **Reasoning**: Added granular control over debug output with three new CLI options: `--header` shows only ID3v2/ISO BMFF header information, `--frames` shows only frames/boxes content, and `--all` shows both (default behavior when no options specified). Extended `MediaDissector` trait with `dissect_with_options()` method and `DebugOptions` struct to pass output preferences to all dissectors. Updated ID3v2.3, ID3v2.4, ISO BMFF, and unknown dissectors to support the new options. This allows users to focus on specific aspects of file analysis, improving efficiency when only header or frame information is needed. For example, `--header` is useful for quick format verification, while `--frames` is ideal for detailed content analysis without header noise.
- **GitHub release workflow implementation**: Added comprehensive CI/CD pipeline for automated releases on semantic version tags
- **Reasoning**: Created `.github/workflows/release.yml` to automate the release process when semantic version tags (v1.0.0, v1.0.0-alpha, etc.) are pushed to the main branch. The workflow includes three jobs: test suite (formatting, clippy, tests, build verification), cross-platform binary building (Linux x86_64, macOS x86_64/aarch64, Windows x86_64), and automated GitHub release creation with generated release notes. This ensures code quality, provides pre-built binaries for all supported platforms, and streamlines the release process following modern CI/CD best practices. The workflow automatically detects pre-release versions based on tag format and handles artifact management efficiently.
- **Release workflow simplification**: Refactored GitHub workflow from matrix build to cross-compilation from single Ubuntu runner
- **Reasoning**: Simplified `.github/workflows/release.yml` to use cross-compilation instead of matrix build strategy. The new approach builds all platform targets (Linux x86_64, macOS x86_64/aarch64, Windows x86_64/aarch64) from a single Ubuntu runner using Rust's excellent cross-compilation capabilities. This reduces build time, uses fewer GitHub Actions minutes, simplifies maintenance, and eliminates multiple VM overhead while producing identical binaries. Added Windows ARM64 support (`aarch64-pc-windows-gnullvm`) for comprehensive platform coverage. Removed test job to focus purely on building and releasing, assuming quality checks happen elsewhere in the development workflow.
- **Version support implementation**: Added semantic versioning support with `--version` flag and updated project to version 1.0.0
- **Reasoning**: Updated `Cargo.toml` version from 0.1.0 to 1.0.0 to reflect the mature state of the project with comprehensive ID3v2 and ISO BMFF support. Added `#[command(version)]` attribute to the CLI parser in `cli.rs` to enable `supertool --version` functionality using clap's built-in version handling. This provides standard CLI version reporting that displays "supertool 1.0.0" and integrates seamlessly with the help system. The version is automatically derived from Cargo.toml, ensuring consistency between package metadata and CLI output.

### 2025-09-15

- **Comprehensive code formatting standardization**: Applied consistent Rust code formatting standards across the entire codebase
- **Reasoning**: Updated all 20 source files to use uniform Rust formatting conventions including consistent brace placement on new lines for structs, impl blocks, and functions, standardized spacing and alignment patterns, and improved field declaration and function parameter formatting. This comprehensive formatting update ensures code consistency and readability across the entire project while maintaining all existing functionality. The standardization follows Rust community best practices and makes the codebase easier to navigate, maintain, and contribute to for future development work.

### 2025-10-18

- **Removed ISO BMFF support**: Deleted the ISO BMFF dissector module, pruned builder wiring, and updated CLI messaging to focus solely on ID3v2 analysis.
- **Reasoning**: Narrowing scope to ID3v2 keeps the codebase lean, reduces maintenance of partially implemented MP4 features, and aligns the tool with its primary diagnostic use cases.

### 2025-11-05

- **ISOBMFF dissector implementation**: Added comprehensive ISO Base Media File Format (ISOBMFF) dissector supporting MP4, MOV, M4A, M4V, 3GP, and other container formats
- **Reasoning**: Implemented full ISOBMFF box parsing with hierarchical structure analysis. Created `src/isobmff_dissector.rs` module (628 lines) following the existing `MediaDissector` trait pattern. The dissector includes: recursive box parsing with depth limiting (max 20 levels), support for both 32-bit and 64-bit box sizes, automatic container box detection for 18 container types (moov, trak, edts, mdia, minf, dinf, stbl, mvex, moof, traf, mfra, meta, ipro, sinf, rinf, udta, tref, ilst, trgr, grpl), comprehensive box type descriptions covering 150+ box types including 80+ ISO/IEC 14496-12 standard boxes, 50+ iTunes metadata boxes with MacRoman encoding support (©nam, ©ART, ©alb, etc.), 15 video codecs (H.264 variants, HEVC, VP8/9, AV1, Dolby Vision), 20 audio codecs (AAC, Opus, FLAC, ALAC, DTS, Dolby, PCM variants), 6 text/subtitle formats (tx3g, wvtt, c608/708), 7 protection/encryption boxes, 16 audio/video configuration boxes, 5 DASH/streaming boxes, and 9 QuickTime-specific boxes. Features include: color-coded hierarchical output (containers in cyan, special boxes like ftyp/mdat in yellow), ftyp box detail parsing showing major brand, minor version, and compatible brands, special handling for meta box (FullBox with version/flags header), intelligent handling of large mdat boxes (skips reading media data >1MB for efficiency), and integration with DissectorBuilder for automatic format detection based on ftyp box presence and validation of 25+ brand codes (isom, iso2, mp41, mp42, M4V, M4A, f4v, etc.). The implementation supports the debug command's --header and --frames options for granular output control. Tested with 90MB podcast M4A file showing zero "Unknown Box Type" warnings, demonstrating comprehensive coverage. This expands the tool's capabilities beyond ID3v2 to analyze modern media container formats while maintaining the same architectural patterns and user experience.
- **Commit message guidelines integration**: Properly integrated user-added Commit Message Guidelines section into AGENTS.md documentation structure
- **Reasoning**: Moved the standalone "Commit Message Guidelines - CRITICAL" section to be a subsection under "Code Style & Standards" with proper heading hierarchy (#### instead of ###). Removed duplication with the generic "write clear commit messages" line that was replaced by comprehensive guidelines. The integration ensures the detailed commit message rules (character limits, special character safety, conventional commits format, examples) are properly organized within the document structure while remaining easy to find and reference as part of standard development practices. This improves document coherence and maintains logical flow from project overview → development guidelines → technical details → changelog.
- **CLI terminology update from frames to data**: Renamed `--frames` flag to `--data` for format-agnostic terminology supporting both ID3v2 and ISOBMFF
- **Reasoning**: With the addition of ISOBMFF support, the `--frames` flag name became ID3v2-specific and misleading for ISOBMFF files (which use "boxes" not "frames"). Renamed to `--data` to accurately represent showing data structures regardless of format. Updated all CLI documentation to use format-neutral language: "Debug and analyze media files", "Show only file header information", "Show only data structures (ID3v2 frames, ISOBMFF boxes)". Changed internal field from `show_frames` to `show_data` in `DebugOptions` struct and updated all dissector implementations (ID3v2.3, ID3v2.4, ISOBMFF). The `--data` terminology is appropriate for the technical/professional target audience (podcast professionals) and provides clear, concise naming that works across all supported formats. Updated development workflow documentation to reflect the new flag name.
- **iTunes metadata content parsing implementation**: Added comprehensive iTunes metadata box content parsing for ISOBMFF files, bringing feature parity with ID3v2 frame content display
- **Reasoning**: Created new `src/itunes_metadata.rs` module (227 lines) providing structured parsing and display of iTunes metadata boxes (children of ilst box). Implemented complete data type support including UTF-8 text (0x01), UTF-16 BE text (0x02), JPEG images (0x0D), PNG images (0x0E), signed integers (0x15), unsigned integers (0x16), and implicit/binary data (0x00). Added specialized parsing for track numbers (trkn) and disk numbers (disk) which use 6-byte format with track/total values. Updated `IsobmffBox` struct to include optional `content` field for parsed metadata. Modified `is_container_type()` to recognize iTunes metadata boxes (©nam, ©ART, trkn, disk, covr, etc.) as containers since they contain 'data' child boxes. Enhanced box display formatting to show parsed content with proper indentation matching ID3v2 frame display style. The implementation successfully parses and displays all iTunes metadata types including text fields (name, artist, album, genre, year, encoding tool, lyrics, descriptions), numeric values (track numbers with totals), and binary data (cover art images with size in bytes). Tested with 90MB podcast M4A file showing correct parsing of 16 metadata boxes including multi-line lyrics, long descriptions, and 43KB JPEG cover art. This provides users with the same rich diagnostic information for ISOBMFF files as they have for ID3v2 tags, maintaining consistency across both format types.
- **Verbose flag for ISOBMFF technical boxes**: Added `--verbose` / `-v` CLI flag to control display of large technical boxes in ISOBMFF output
- **Reasoning**: Implemented filtering to hide technical boxes (mdat, free, stts, stsc, stsz, stco, co64) by default as their content does not provide useful diagnostic information and clutters the output. These boxes contain raw media data, free space padding, and sample table data that is only relevant for low-level media container analysis. Added `show_verbose` field to `DebugOptions` struct and created `VerboseBoxDisplay` wrapper struct to control box filtering during display. Updated CLI to accept `--verbose` or `-v` flag with help text "Show verbose output including large technical boxes (mdat, free, stts, stsc, stsz, stco)". Modified `fmt_with_indent_and_options()` to skip filtered boxes unless verbose mode is enabled. This significantly improves readability of ISOBMFF output by focusing on metadata and structure while still allowing users to see technical details when needed. Tested with 90MB podcast M4A file confirming boxes are properly filtered without verbose flag and displayed with verbose flag.
- **Hexdump output flag implementation**: Added `--dump` / `-d` CLI flag to display hexdump of frame and box data
- **Reasoning**: Created new `src/hexdump.rs` module with `format_hexdump()` function that generates standard hexdump output showing offset, hex bytes (16 per line in groups of 8), and ASCII representation. Added `show_dump` field to `DebugOptions` struct and integrated hexdump display into all dissectors (ID3v2.3, ID3v2.4, ISOBMFF). When the dump flag is enabled, each frame or box displays a hexdump of its raw data after the structured content display. The hexdump uses proper formatting with 8-digit hex offsets, grouped hex bytes, and printable ASCII characters (replacing non-printable with dots). This provides low-level binary inspection capability for debugging malformed files, verifying parsing accuracy, and understanding undocumented data structures. Essential for diagnostic work and reverse engineering of proprietary metadata formats.
- **Standard ISOBMFF box content parsing implementation**: Added comprehensive content parsing for standard ISO Base Media File Format boxes beyond iTunes metadata
- **Reasoning**: Created new `src/isobmff_content.rs` module (760+ lines) providing detailed parsing and display for 15+ standard ISOBMFF box types. Implemented parsing for ftyp (File Type with brand info), mvhd (Movie Header with timescale, duration, rate, volume), tkhd (Track Header with dimensions, volume, flags), mdhd (Media Header with timescale, duration, language), hdlr (Handler Reference with track type identification), vmhd/smhd (Video/Sound Media Headers), dref (Data Reference with entry count), stsd (Sample Description with codec entries), stts/stsc/stsz/stco/co64 (sample table boxes with entry counts), elst (Edit List), and url /urn  (data entry boxes). Enhanced `IsobmffBox` struct to support both iTunes metadata (`itunes_content`) and standard box content (`content`) fields. Added special handling for FullBox containers (meta, dref) which have version/flags headers before their children, with dref requiring 8-byte skip (version/flags + entry_count) before box children. Updated container detection to include dref, sinf, rinf, trgr, grpl, and schi. All parsed content displays with consistent formatting matching ID3v2 frame display style, showing version numbers, flags with bit interpretation, timing information with calculated durations in seconds, human-readable handler types (vide=Video Track, soun=Audio Track, text=Text/Subtitle Track), and codec format lists. Tested with M4A podcast file showing complete parsing of all major box types with detailed diagnostic information. This brings ISOBMFF support to feature parity with ID3v2, providing comprehensive media file analysis across both format types.
- **Handler Reference manufacturer field parsing**: Enhanced hdlr box parsing to extract and display manufacturer code from reserved field
- **Reasoning**: Updated `HandlerReference` content type to include manufacturer field extracted from the first 4 bytes of the reserved field (bytes 12-15 of hdlr box). The ISOBMFF specification defines 12 bytes of reserved space after the handler_type field, and implementers often use the first 4 bytes for a manufacturer code. Added parsing to extract this field and display it when it contains alphanumeric characters. Added 'mdir' (Metadata Directory) to handler type descriptions. This resolves the apparent 'mdirappl' string seen in hexdumps - it's actually 'mdir' (handler type) + 'appl' (manufacturer code), commonly used for Apple-specific metadata directories containing iTunes metadata (ilst boxes). Tested with M4A file showing correct parsing of 'mdir'/'appl' combination in metadata track handlers.
- **Additional ISOBMFF box content parsing**: Added parsing for chap, nmhd, mean, and name boxes to complete container analysis
- **Reasoning**: Extended `IsobmffContent` enum with four new variants: `ChapterReference` (chap box containing track ID list), `NullMediaHeader` (nmhd box with version field), `MetadataMean` (mean box containing namespace like "com.apple.iTunes"), and `MetadataName` (name box containing key name like "iTunSMPB"). Implemented parsing functions `parse_chap()`, `parse_nmhd()`, `parse_mean()`, and `parse_name()` in `src/isobmff_content.rs`. Added Display trait implementations showing track IDs as array for chap, version for nmhd, and namespace/name strings for mean/name boxes. Wired up parsers in `src/isobmff_dissector.rs` content matching. The chap box parsing reveals chapter track references (e.g., [2, 3] indicating tracks 2 and 3 contain chapter metadata). The mean/name boxes are crucial for understanding custom iTunes metadata in '----' boxes, showing the namespace and key that identify the metadata type. Tested with M4A podcast file showing "Chapter Track IDs: [2, 3]", "Namespace: com.apple.iTunes", and "Name: iTunSMPB" correctly parsed and displayed. This completes the container analysis by parsing all structural metadata boxes that were previously showing only raw data.
- **ISOBMFF box type modularization**: Split `isobmff_content.rs` into individual files following "one struct/trait per file" principle, matching ID3v2 frame architecture
- **Reasoning**: Refactored monolithic 869-line `isobmff_content.rs` into 11 focused modules: `isobmff_file_type.rs` (FileTypeBox for ftyp), `isobmff_movie_header.rs` (MovieHeaderBox for mvhd), `isobmff_track_header.rs` (TrackHeaderBox for tkhd), `isobmff_media_header.rs` (MediaHeaderBox for mdhd), `isobmff_handler.rs` (HandlerBox for hdlr), `isobmff_media_info_header.rs` (VideoMediaHeaderBox/SoundMediaHeaderBox/NullMediaHeaderBox for vmhd/smhd/nmhd), `isobmff_data_reference.rs` (DataReferenceBox/UrlEntryBox/UrnEntryBox for dref/url /urn ), `isobmff_sample_table.rs` (SampleDescriptionBox/TimeToSampleBox/SampleToChunkBox/SampleSizeBox/ChunkOffsetBox/ChunkOffset64Box for stsd/stts/stsc/stsz/stco/co64), `isobmff_edit_list.rs` (EditListBox for elst), `isobmff_chapter.rs` (ChapterBox for chap), and `isobmff_metadata_keys.rs` (MetadataMeanBox/MetadataNameBox for mean/name). Each module contains its own struct definition, parse() method, and Display trait implementation. Updated `isobmff_content.rs` to a lean 72-line file containing only the `IsobmffContent` enum with variants wrapping the individual box types, Display trait delegation, and re-exports. Modified `isobmff_dissector.rs` to call individual box parsing methods (e.g., `FileTypeBox::parse()`) and wrap results in enum variants. Registered all 11 new modules in `main.rs`. This architectural change mirrors the successful ID3v2 frame modularization, improving code maintainability, reducing file size, following Rust best practices for module organization, enabling easier testing of individual box types, and making the codebase more navigable. Each box type now has clear single responsibility with parsing and display logic colocated.
- **Project structure documentation update**: Updated AGENTS.md to reflect the current hierarchical module organization
- **Reasoning**: Reorganized the Project Structure section to accurately document the current codebase after extensive refactoring. The documentation now shows the proper hierarchical module structure with ID3v2 modules under `src/id3v2/` (including `frame.rs`, `text_encoding.rs`, `tools.rs`, `dissectors/v3.rs`, `dissectors/v4.rs`, and nine frame type modules under `frames/`) and ISOBMFF modules under `src/isobmff/` (including `box.rs`, `content.rs`, `dissector.rs`, `itunes_metadata.rs`, and 11 box type modules under `boxes/`). This replaces the previous flat file listing that referenced non-existent files like `id3v2_frame.rs`, `id3v2_tools.rs`, etc. The updated documentation provides accurate guidance for navigating the modular architecture and makes it clear how the "one struct/trait per file" principle has been applied throughout both the ID3v2 and ISOBMFF subsystems.
- **Version bump to 2.0.0**: Updated project version from 1.0.5 to 2.0.0
- **Reasoning**: The addition of comprehensive ISOBMFF support with full box parsing, iTunes metadata extraction, and modular architecture represents a major feature addition that significantly expands the tool's capabilities beyond ID3v2-only analysis. This major version bump reflects the substantial new functionality including support for MP4, MOV, M4A, M4V, 3GP and other container formats, making version 2.0.0 appropriate per semantic versioning conventions for backward-compatible major feature additions.

### 2025-11-29

- **Project rename from supertool to the-drill**: Renamed the project across all source code, configuration, documentation, and CI/CD workflow files
- **Reasoning**: Rebranded the project from "supertool" to "the-drill" to better reflect the diagnostic nature of the tool. Updated package name in Cargo.toml, CLI command name in cli.rs, binary artifact names in release.yml workflow, and all documentation files including README.md, AGENTS.md, CLAUDE.md, and copilot-instructions.md. Historical entries in this changelog are preserved unchanged to maintain accurate project history.
- **Explicit boolean comparison coding style**: Added coding convention requiring explicit boolean comparisons throughout the codebase
- **Reasoning**: Adopted explicit boolean comparison style for improved code readability. All boolean conditions now use `if condition == true` and `if condition == false` instead of implicit `if condition` and `if !condition`. Added `bool_comparison = "allow"` lint exception to Cargo.toml to permit this style. Updated all source files to follow this convention.
- **Git commit signing requirement**: Added critical requirement to always use full permissions for git commits
- **Reasoning**: The repository uses SSH commit signing. Running git commands in sandbox mode blocks access to the SSH agent, causing commits to be unsigned. Using `--no-gpg-sign` as a workaround results in unverified commits on GitHub. The solution is to always use `required_permissions: ["all"]` for git commit operations to ensure proper SSH agent access and commit signing.
- **Added ctts to verbose-only box filter**: Added Composition Time-to-Sample box to the list of technical boxes hidden unless --verbose is specified
- **Reasoning**: The ctts box contains per-sample composition time offsets used for B-frame video decoding. Like other sample table boxes (stts, stsc, stsz, stco, co64), it can contain thousands of entries and is not useful for typical metadata analysis. Adding it to the verbose filter improves output readability for standard diagnostic use cases.
