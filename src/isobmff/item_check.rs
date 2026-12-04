//! Consistency checks across the item boxes of each `meta` box

use std::collections::HashSet;

use crate::{
    diagnostic::{DiagnosticKind, DissectReport, child_path},
    isobmff::{
        r#box::IsobmffBox,
        content::{IsobmffContent, ItemLocationBox, ItemPropertyAssociationBox, ItemReferenceBox}
    }
};

/// Checks the items of every `meta` box in `boxes` and their descendants
///
/// Item IDs used by `pitm`, `iloc`, `iref` and `ipma` must have an item information entry; property indexes must exist
/// in `ipco`; extents stored in the file or in `idat` must lie inside it. Findings are reported as malformed at the
/// path of the box that refers to the missing item or range.
pub fn check_items(boxes: &[IsobmffBox], file_len: u64, report: &mut DissectReport)
{
    visit(boxes, "", file_len, report);
}

/// Checks every `meta` box among `boxes` and their descendants
fn visit(boxes: &[IsobmffBox], parent_path: &str, file_len: u64, report: &mut DissectReport)
{
    for isobmff_box in boxes
    {
        let path = child_path(parent_path, &isobmff_box.box_type.to_string());
        if isobmff_box.box_type == b"meta"
        {
            Items::of(isobmff_box).check(&path, file_len, report);
        }
        visit(&isobmff_box.children, &path, file_len, report);
    }
}

/// Decoded item boxes of one `meta` box
#[derive(Default)]
struct Items<'a>
{
    primary:        Option<(&'a IsobmffBox, u32)>,
    /// The `iinf` box and the IDs of its item information entries, in order
    info:           Option<&'a IsobmffBox>,
    entries:        Vec<u32>,
    location:       Option<(&'a IsobmffBox, &'a ItemLocationBox)>,
    references:     Option<(&'a IsobmffBox, &'a ItemReferenceBox)>,
    associations:   Option<(&'a IsobmffBox, &'a ItemPropertyAssociationBox)>,
    property_count: Option<usize>,
    item_data_len:  Option<u64>
}

impl<'a> Items<'a>
{
    /// Collects the decoded item boxes among the children of `meta`
    fn of(meta: &'a IsobmffBox) -> Self
    {
        let mut items = Items::default();
        for child in &meta.children
        {
            match (&child.content, child.box_type.as_bytes())
            {
                | (Some(IsobmffContent::PrimaryItem(pitm)), _) => items.primary = Some((child, pitm.item_id)),
                | (Some(IsobmffContent::ItemInfo(_)), _) =>
                {
                    items.info = Some(child);
                    items.entries = child
                        .children
                        .iter()
                        .filter_map(|entry| match &entry.content
                        {
                            | Some(IsobmffContent::ItemInfoEntry(infe)) => Some(infe.item_id),
                            | _ => None
                        })
                        .collect();
                }
                | (Some(IsobmffContent::ItemLocation(iloc)), _) => items.location = Some((child, iloc)),
                | (Some(IsobmffContent::ItemReference(iref)), _) => items.references = Some((child, iref)),
                | (_, b"iprp") =>
                {
                    items.property_count = child.children.iter().find(|container| container.box_type == b"ipco").map(|ipco| ipco.children.len());
                    items.associations = child.children.iter().find_map(|association| match &association.content
                    {
                        | Some(IsobmffContent::ItemPropertyAssociation(ipma)) => Some((association, ipma)),
                        | _ => None
                    });
                }
                | (_, b"idat") => items.item_data_len = Some(child.data_size()),
                | _ =>
                {}
            }
        }
        items
    }

    /// Reports every inconsistency between the item boxes of the `meta` box at `path`
    fn check(&self, path: &str, file_len: u64, report: &mut DissectReport)
    {
        // Without decoded item information there is nothing to check item IDs against
        let Some(info) = self.info
        else
        {
            return;
        };
        let known: HashSet<u32> = self.entries.iter().copied().collect();
        let mut malformed = |relative: &str, offset: u64, message: String| report.push(DiagnosticKind::Malformed, &child_path(path, relative), offset, message);

        if let Some(duplicate) = self.entries.iter().enumerate().find(|(index, id)| self.entries[..*index].contains(id)).map(|(_, id)| *id)
        {
            malformed("iinf", info.offset, format!("item ID {} has more than one item information entry", duplicate));
        }
        if let Some((pitm, id)) = self.primary &&
            known.contains(&id) == false
        {
            malformed("pitm", pitm.offset, format!("primary item {} has no item information entry", id));
        }

        if let Some((iloc_box, iloc)) = self.location
        {
            if let Some(item) = iloc.items.iter().find(|item| known.contains(&item.item_id) == false)
            {
                malformed("iloc", iloc_box.offset, format!("iloc locates item {}, which has no item information entry", item.item_id));
            }
            // Extents with data reference index 0 are in this file; length 0 extends to the end of the source
            let beyond = iloc.items.iter().filter(|item| item.data_reference_index == 0).find_map(|item| {
                let (limit, source) = match item.construction_method
                {
                    | 0 => (file_len, "file"),
                    | 1 => (self.item_data_len.unwrap_or(0), "idat"),
                    | _ => return None
                };
                let end = item.extents.iter().map(|extent| item.base_offset.saturating_add(extent.offset).saturating_add(extent.length)).find(|&end| end > limit)?;
                Some(format!("an extent of item {} ends at {}, beyond the {} bytes of the {}", item.item_id, end, limit, source))
            });
            if let Some(message) = beyond
            {
                malformed("iloc", iloc_box.offset, message);
            }
        }

        if let Some((iref_box, iref)) = self.references &&
            let Some(reference) = iref
                .references
                .iter()
                .find(|reference| std::iter::once(&reference.from_item_id).chain(&reference.to_item_ids).any(|id| known.contains(id) == false))
        {
            let message = format!("'{}' reference of item {} names an item without an item information entry", reference.reference_type, reference.from_item_id);
            malformed("iref", iref_box.offset, message);
        }

        if let Some((ipma_box, ipma)) = self.associations
        {
            let property_count = self.property_count.unwrap_or(0);
            if let Some(entry) = ipma.entries.iter().find(|entry| known.contains(&entry.item_id) == false)
            {
                malformed("iprp/ipma", ipma_box.offset, format!("ipma assigns properties to item {}, which has no item information entry", entry.item_id));
            }
            if let Some((entry, association)) = ipma
                .entries
                .iter()
                .flat_map(|entry| entry.associations.iter().map(move |association| (entry, association)))
                .find(|(_, association)| usize::from(association.index) > property_count)
            {
                malformed(
                    "iprp/ipma",
                    ipma_box.offset,
                    format!("ipma assigns property {} to item {}, but ipco holds {} properties", association.index, entry.item_id, property_count)
                );
            }
        }
    }
}

#[cfg(test)]
#[coverage(off)]
mod tests
{
    use std::io::Cursor;

    use crate::{
        cli::DissectOptions,
        dissect::dissect_source,
        test_fixtures::{ftyp, full_box_payload, isobmff_box, sample_item_file}
    };

    /// Dissects `bytes` and returns the diagnostic messages
    fn messages(bytes: Vec<u8>) -> Vec<String>
    {
        let dissection = dissect_source(&mut Cursor::new(bytes), &DissectOptions::ALL).unwrap();
        dissection.report.diagnostics().iter().map(|d| format!("{}: {}", d.path, d.message)).collect()
    }

    #[test]
    fn test_consistent_items_have_no_findings()
    {
        assert!(messages(sample_item_file(1, 2, 0)).is_empty(), "{:?}", messages(sample_item_file(1, 2, 0)));
    }

    #[test]
    fn test_unknown_items_and_properties_are_reported()
    {
        assert_eq!(messages(sample_item_file(9, 2, 0)), ["meta/pitm: primary item 9 has no item information entry"]);
        assert_eq!(messages(sample_item_file(1, 3, 0)), ["meta/iprp/ipma: ipma assigns property 3 to item 1, but ipco holds 2 properties"]);
    }

    #[test]
    fn test_extent_beyond_file_is_reported()
    {
        let findings = messages(sample_item_file(1, 2, 100));
        assert_eq!(findings.len(), 1);
        assert!(findings[0].starts_with("meta/iloc: an extent of item 1 ends at "), "{:?}", findings);
    }

    /// Builds a file with one image `meta` box holding `children` after its handler
    fn items_file(children: &[Vec<u8>]) -> Vec<u8>
    {
        let hdlr = isobmff_box(b"hdlr", &full_box_payload(0, 0, &[&[0; 4][..], b"pict", &[0; 12], b"\0"].concat()));
        [ftyp(), isobmff_box(b"meta", &[&full_box_payload(0, 0, &[])[..], &hdlr, &children.concat()].concat())].concat()
    }

    /// Builds a version 2 `infe` box for an `hvc1` item
    fn infe(id: u8) -> Vec<u8>
    {
        isobmff_box(b"infe", &full_box_payload(2, 0, &[&[0, id, 0, 0][..], b"hvc1", b"\0"].concat()))
    }

    /// Builds an `iinf` box holding `entries`
    fn iinf(entries: &[Vec<u8>]) -> Vec<u8>
    {
        isobmff_box(b"iinf", &[&full_box_payload(0, 0, &[0, entries.len() as u8])[..], &entries.concat()].concat())
    }

    /// One `iloc` item: ID, construction method and (offset, length) extents
    type LocatedItem<'a> = (u8, u8, &'a [(u32, u32)]);

    /// Builds a version 1 `iloc` box with 4-byte offsets and lengths
    fn iloc(items: &[LocatedItem]) -> Vec<u8>
    {
        let mut payload = vec![0x44, 0x00, 0, items.len() as u8];
        for (id, method, extents) in items
        {
            payload.extend([0, *id, 0, *method, 0, 0, 0, extents.len() as u8]);
            payload.extend(extents.iter().flat_map(|(offset, length)| [offset.to_be_bytes(), length.to_be_bytes()].concat()));
        }
        isobmff_box(b"iloc", &full_box_payload(1, 0, &payload))
    }

    #[test]
    fn test_entries_without_other_item_boxes_have_no_findings()
    {
        assert!(messages(items_file(&[iinf(&[infe(1), infe(2)])])).is_empty());
    }

    #[test]
    fn test_duplicate_entries_are_reported()
    {
        let undecoded = isobmff_box(b"infe", &full_box_payload(2, 0, &[0, 3]));
        assert_eq!(messages(items_file(&[iinf(&[infe(1), infe(1), undecoded])])), [
            "meta/iinf/infe: 6-byte payload: Need 2 bytes at offset 6, only 0 remain", "meta/iinf: item ID 1 has more than one item information entry"
        ]);
    }

    #[test]
    fn test_references_to_unknown_items_are_reported()
    {
        let iref = isobmff_box(b"iref", &[&full_box_payload(0, 0, &[])[..], &isobmff_box(b"cdsc", &[0, 1, 0, 1, 0, 7])].concat());
        let ipma = isobmff_box(b"ipma", &full_box_payload(0, 0, &[0, 0, 0, 1, 0, 6, 1, 0x00]));
        let iprp = isobmff_box(b"iprp", &[isobmff_box(b"ipco", &[]), ipma].concat());
        assert_eq!(messages(items_file(&[iinf(&[infe(1)]), iloc(&[(5, 0, &[])]), iref, iprp])), [
            "meta/iloc: iloc locates item 5, which has no item information entry",
            "meta/iref: 'cdsc' reference of item 1 names an item without an item information entry",
            "meta/iprp/ipma: ipma assigns properties to item 6, which has no item information entry"
        ]);
    }

    #[test]
    fn test_extent_beyond_idat_is_reported()
    {
        // Item 2 is constructed from other items, so only the idat extent of item 1 is checked
        let children = [iinf(&[infe(1), infe(2)]), iloc(&[(2, 2, &[(0, 99)]), (1, 1, &[(0, 8)])]), isobmff_box(b"idat", &[0; 4])];
        assert_eq!(messages(items_file(&children)), ["meta/iloc: an extent of item 1 ends at 8, beyond the 4 bytes of the idat"]);
    }
}
