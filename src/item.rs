use heapless::Vec;

/// A single timestep produced by the [`Parser`](crate::Parser) iterator.
///
/// Each `Item` corresponds to one character position across all `N` lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<T, const N: usize> {
    /// The decoded value for each line at this timestep.
    pub values: Vec<T, N>,
    /// Zero-based index of this timestep (needed in case you filter out items).
    pub index: usize,
    /// `true` if any value changed compared to the previous timestep.
    /// Always `true` if any line contains a toggle character at this position,
    ///   even if the resulting value is the same as before.
    /// Always `false` for the very first timestep (no previous to compare against).
    ///   Except when first char is a toggle, then it is `true` because the toggle forces a change.
    pub changed: bool,
}

impl<T, const N: usize> Item<T, N> {
    pub(crate) fn new() -> Self {
        let values: Vec<T, N> = Vec::new();
        Self {
            values,
            index: 0,
            changed: false,
        }
    }
}
