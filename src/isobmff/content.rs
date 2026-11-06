use std::fmt;

// Re-export box types from individual modules
pub use crate::isobmff::boxes::{
    chapter::ChapterBox,
    chunk_offset::ChunkOffsetBox,
    data_reference::{DataReferenceBox, UrlEntryBox, UrnEntryBox},
    edit_list::EditListBox,
    file_type::FileTypeBox,
    handler::HandlerBox,
    item_protection::ItemProtectionBox,
    keys::{KeysBox, MetadataItemKey},
    media_header::MediaHeaderBox,
    media_info_header::{NullMediaHeaderBox, SoundMediaHeaderBox, VideoMediaHeaderBox},
    meta::MetaBox,
    metadata_keys::{MetadataMeanBox, MetadataNameBox},
    movie_header::MovieHeaderBox,
    sample_description::SampleDescriptionBox,
    sample_size::SampleSizeBox,
    sample_to_chunk::SampleToChunkBox,
    sync_sample::SyncSampleBox,
    time_to_sample::{CompositionOffsetBox, TimeToSampleBox},
    track_header::TrackHeaderBox
};
pub use crate::isobmff::itunes_metadata::ItunesValue;

/// Parsed ISOBMFF box content for various box types
#[derive(Debug, Clone)]
pub enum IsobmffContent
{
    FileType(FileTypeBox),
    MovieHeader(MovieHeaderBox),
    TrackHeader(TrackHeaderBox),
    MediaHeader(MediaHeaderBox),
    Handler(HandlerBox),
    VideoMediaHeader(VideoMediaHeaderBox),
    SoundMediaHeader(SoundMediaHeaderBox),
    NullMediaHeader(NullMediaHeaderBox),
    DataReference(DataReferenceBox),
    ItemProtection(ItemProtectionBox),
    Meta(MetaBox),
    Keys(KeysBox),
    MetadataItemKey(MetadataItemKey),
    ItunesValue(ItunesValue),
    SampleDescription(SampleDescriptionBox),
    TimeToSample(TimeToSampleBox),
    CompositionOffset(CompositionOffsetBox),
    SampleToChunk(SampleToChunkBox),
    SampleSize(SampleSizeBox),
    ChunkOffset(ChunkOffsetBox),
    SyncSample(SyncSampleBox),
    EditList(EditListBox),
    UrlEntry(UrlEntryBox),
    UrnEntry(UrnEntryBox),
    Chapter(ChapterBox),
    MetadataMean(MetadataMeanBox),
    MetadataName(MetadataNameBox)
}

impl fmt::Display for IsobmffContent
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result
    {
        match self
        {
            | IsobmffContent::FileType(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::MovieHeader(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::TrackHeader(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::MediaHeader(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::Handler(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::VideoMediaHeader(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::SoundMediaHeader(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::NullMediaHeader(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::DataReference(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::ItemProtection(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::Meta(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::Keys(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::MetadataItemKey(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::ItunesValue(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::SampleDescription(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::TimeToSample(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::CompositionOffset(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::SampleToChunk(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::SampleSize(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::ChunkOffset(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::SyncSample(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::EditList(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::UrlEntry(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::UrnEntry(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::Chapter(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::MetadataMean(box_data) => write!(f, "{}", box_data),
            | IsobmffContent::MetadataName(box_data) => write!(f, "{}", box_data)
        }
    }
}
