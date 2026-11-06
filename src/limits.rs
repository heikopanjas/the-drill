//! Resource limits for dissecting untrusted input

use anyhow::anyhow;
use owo_colors::OwoColorize;

use crate::Result;

/// Resource limits applied while dissecting one file
///
/// Malformed or hostile input can declare deep nesting, many small structures or large payloads. These limits keep
/// the work and memory of one dissection bounded regardless of what the file claims.
#[derive(Debug, Clone, Copy)]
pub struct DissectLimits
{
    /// Maximum nesting depth of ISOBMFF container boxes
    pub max_box_depth:            usize,
    /// Maximum nesting depth of ID3v2 frames embedded in CHAP/CTOC frames
    pub max_embedded_frame_depth: usize,
    /// Maximum number of retained boxes or embedded frames
    pub max_nodes:                usize,
    /// Maximum number of retained payload bytes
    pub max_retained_bytes:       u64
}

impl Default for DissectLimits
{
    fn default() -> Self
    {
        // Real files nest ISOBMFF boxes fewer than 15 levels deep and embed ID3v2 frames one level deep; the node and
        // byte limits leave ample room for large files while bounding hostile ones.
        Self {
            max_box_depth:            32,
            max_embedded_frame_depth: 4,
            max_nodes:                1_000_000,
            max_retained_bytes:       256 * 1024 * 1024
        }
    }
}

/// Running resource usage of one dissection, checked against its limits
///
/// Every limit that is hit is recorded once as a notice, so callers can degrade gracefully and still report what
/// was left out.
#[derive(Debug)]
pub struct Budget
{
    limits:         DissectLimits,
    nodes:          usize,
    retained_bytes: u64,
    notices:        Vec<String>
}

impl Budget
{
    /// Creates an unused budget with the given limits
    pub fn new(limits: DissectLimits) -> Self
    {
        Self { limits, nodes: 0, retained_bytes: 0, notices: Vec::new() }
    }

    /// Returns the limits this budget enforces
    pub fn limits(&self) -> &DissectLimits
    {
        &self.limits
    }

    /// Returns the recorded limit notices in the order they first occurred
    pub fn notices(&self) -> &[String]
    {
        &self.notices
    }

    /// Records a notice about omitted content, ignoring exact repeats
    pub fn notice(&mut self, message: String)
    {
        if self.notices.contains(&message) == false
        {
            self.notices.push(message);
        }
    }

    /// Charges one retained node
    ///
    /// # Errors
    ///
    /// Returns an error, and records a notice, if the node limit is already reached
    pub fn charge_node(&mut self) -> Result<()>
    {
        if self.nodes >= self.limits.max_nodes
        {
            return Err(self.exhausted(format!("Node limit of {} reached; further structures are not dissected", self.limits.max_nodes)));
        }
        self.nodes += 1;
        Ok(())
    }

    /// Charges `count` retained payload bytes
    ///
    /// # Errors
    ///
    /// Returns an error, and records a notice, if retaining `count` more bytes would exceed the byte limit
    pub fn charge_bytes(&mut self, count: u64) -> Result<()>
    {
        if count > self.limits.max_retained_bytes - self.retained_bytes
        {
            return Err(self.exhausted(format!("Retained payload limit of {} bytes reached; further payloads are not read", self.limits.max_retained_bytes)));
        }
        self.retained_bytes += count;
        Ok(())
    }

    /// Prints the recorded notices as warnings
    ///
    /// Temporary output path until dissection reports typed diagnostics.
    pub fn print_notices(&self)
    {
        for notice in self.notices()
        {
            println!("{}", format!("WARNING: {}", notice).yellow());
        }
    }

    /// Records a limit notice and returns it as an error
    fn exhausted(&mut self, message: String) -> anyhow::Error
    {
        self.notice(message.clone());
        anyhow!(message)
    }
}

impl Default for Budget
{
    fn default() -> Self
    {
        Self::new(DissectLimits::default())
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn test_charge_node_stops_at_limit_and_notices_once()
    {
        let mut budget = Budget::new(DissectLimits { max_nodes: 2, ..DissectLimits::default() });

        assert!(budget.charge_node().is_ok());
        assert!(budget.charge_node().is_ok());
        assert!(budget.charge_node().is_err());
        assert!(budget.charge_node().is_err());
        assert_eq!(budget.notices().len(), 1);
    }

    #[test]
    fn test_charge_bytes_allows_exact_limit()
    {
        let mut budget = Budget::new(DissectLimits { max_retained_bytes: 10, ..DissectLimits::default() });

        assert!(budget.charge_bytes(4).is_ok());
        assert!(budget.charge_bytes(7).is_err());
        assert!(budget.charge_bytes(6).is_ok());
        assert!(budget.charge_bytes(1).is_err());
        assert!(budget.charge_bytes(u64::MAX).is_err());
        assert_eq!(budget.notices().len(), 1);
    }

    #[test]
    fn test_notice_ignores_repeats()
    {
        let mut budget = Budget::default();
        budget.notice("a".to_string());
        budget.notice("b".to_string());
        budget.notice("a".to_string());
        assert_eq!(budget.notices(), ["a", "b"]);
    }
}
