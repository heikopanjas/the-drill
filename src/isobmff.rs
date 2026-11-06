// ISO Base Media File Format (ISOBMFF) dissection
//
// This module provides comprehensive support for ISOBMFF containers including
// MP4, MOV, M4A, M4V, 3GP and other formats based on ISO/IEC 14496-12.
// Supports hierarchical box parsing, iTunes metadata, and standard box types.

// Core types and dissector
pub mod r#box;
pub mod container;
pub mod content;
pub mod dissector;
pub mod fields;
pub mod fourcc;
pub mod fragment_check;
pub mod itunes_metadata;
pub mod table;
pub mod track_check;

// Box type implementations
pub mod boxes
{
    pub mod chapter;
    pub mod chunk_offset;
    pub mod data_reference;
    pub mod edit_list;
    pub mod event_message;
    pub mod file_type;
    pub mod fragment_random_access;
    pub mod handler;
    pub mod item_protection;
    pub mod keys;
    pub mod media_header;
    pub mod media_info_header;
    pub mod meta;
    pub mod metadata_keys;
    pub mod movie_extends;
    pub mod movie_header;
    pub mod producer_reference_time;
    pub mod sample_description;
    pub mod sample_size;
    pub mod sample_to_chunk;
    pub mod segment_index;
    pub mod sync_sample;
    pub mod time_to_sample;
    pub mod track_fragment;
    pub mod track_header;
}

// Re-export commonly used types for convenience
pub use dissector::IsobmffDissector;
