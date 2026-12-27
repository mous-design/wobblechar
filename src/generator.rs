//! Generate ASCII waveform strings from a stream of [`Item`]s.
//!
//! The [`Generator`] iterator takes an iterator of [`Item`]s and yields one
//! `Vec<char, N>` per timestep, one character per signal line. Index gaps in the
//! input are filled by repeating the last emitted value.
//!
//! # Example
//!
//! ```
//! use wobblechar::{Builder, GeneratorBuilder};
//!
//! fn main() {
//!     let items = Builder::<1>::new_from_string("_|‾|_")
//!         .with_def_bool_mapper()
//!         .build();
//!
//!     let chars: heapless::Vec<char, 5> = GeneratorBuilder::new(items)
//!         .with_def_bool_mapper()
//!         .with_toggle(true)
//!         .build()
//!         .map(|v| v[0])
//!         .collect();
//!     assert_eq!(chars.as_slice(), &['_', '|', '‾', '|', '_']);
//! }
//! ```

// TODO: the round trip preserves values, not always the text: "__‾‾__" becomes
// "__|‾|_", because `Item` doesn't record whether a change was written as a toggle.
// Either record that, or weaken the "produces the original" claim in lib.rs.
// TODO: labels and comments are lost ("CLK: _|‾" becomes "_|‾"), because `Item`
// doesn't carry them. Decide whether the generator should accept labels.
// TODO: describe the generator in README.md and examples/basic.rs.

pub mod mapper;
pub use mapper::GenMapper;

pub mod builder;

use heapless::Vec;
use log::error;
use crate::Item;

/// Iterator that converts a stream of [`Item`]s into per-timestep character vectors.
///
/// Yields `Vec<char, N>` — one character per signal line per timestep.
/// The length of each yielded vec matches the number of signal lines in the input.
///
/// When `use_toggle` is `true`, the toggle character is emitted whenever a
/// value changes and the mapper supports it. When `false`, the explicit value
/// character is always used.
///
/// Index gaps in the input (e.g. after filtering) are filled by repeating the
/// previous value's character.
pub struct Generator<const N: usize, GM: GenMapper, I> {
    /// The input iterator
    inner: I,
    /// Value to char mapper
    mapper: GM,
    /// Setting: do we want a toggle char?
    use_toggle: bool,
    /// Last emitted values, used for toggle detection and gap filling.
    last_values: Option<Vec<GM::Val, N>>,
    /// Index of the last emitted timestep.
    current_index: usize,
    /// An item held while gap-fill steps are being emitted.
    pending: Option<Item<GM::Val, N>>,
    /// Characters to repeat during gap filling.
    fill_chars: Vec<char, N>,
}

/// Error returned by [`Generator::to_waveform_str`].
#[derive(Debug, PartialEq)]
pub enum WaveformStrError {
    /// The generator yielded no items.
    Empty,
    /// A signal line exceeded its allocated buffer slot.
    Overflow,
}

impl<const N: usize, GM: GenMapper, I> Generator<N, GM, I>
where
    I: Iterator<Item = Item<GM::Val, N>>,
{
    /// Creates a new `Generator`.
    ///
    /// - `inner`: source of [`Item`]s (e.g. a [`Parser`](crate::Parser))
    /// - `mapper`: maps values to characters
    /// - `use_toggle`: if `true`, emits the toggle character on changes where possible
    pub fn new(inner: I, mapper: GM, use_toggle: bool) -> Self {
        Self {
            inner,
            mapper,
            use_toggle,
            last_values: None,
            current_index: 0,
            pending: None,
            fill_chars: Vec::new(),
        }
    }

    /// Map values to chars without toggle.
    fn map_to_chars(&self, values: &Vec<GM::Val, N>) -> Option<Vec<char, N>> {
        values.iter().try_fold(Vec::new(), |mut chars, &v| {
            let _ = chars.push(self.mapper.to_char(v)?);
            Some(chars)
        })
    }

    /// Map values to chars, emitting the toggle char where possible.
    /// Caller must ensure `last_values` is `Some`.
    fn compute_chars(&self, values: &Vec<GM::Val, N>) -> Option<Vec<char, N>> {
        let lv = self.last_values.as_ref().unwrap();
        values.iter().enumerate().try_fold(Vec::new(), |mut chars, (i, &v)| {
            let c = self.mapper.toggle_char()
                .filter(|_| self.mapper.can_toggle(lv[i], v))
                .or_else(|| self.mapper.to_char(v))?;
            let _ = chars.push(c);
            Some(chars)
        })
    }

    /// Collects all items into a multi-line waveform string, without `std`.
    ///
    /// Writes into the provided `heapless::String`. Signal lines are joined
    /// with `\n`. No trailing newline. Returns `Err(`[`WaveformStrError::Overflow`]`)`
    /// if a signal line exceeds its slot, or `Err(`[`WaveformStrError::Empty`]`)`
    /// if the generator yields no items.
    ///
    /// `CAP` is in **bytes**, not characters. Size it as at least
    /// `N * longest_line_bytes + (N - 1)`, where `longest_line_bytes` is the
    /// UTF-8 byte length of the longest signal line (up to 3 bytes per char
    /// for non-ASCII symbols such as `‾`).
    ///
    /// # Example
    ///
    /// ```
    /// use wobblechar::{Builder, GeneratorBuilder};
    ///
    /// let items = Builder::<1>::new_from_string("_|‾|_")
    ///     .with_def_bool_mapper()
    ///     .build();
    /// let mut s: heapless::String<8> = heapless::String::new();
    /// GeneratorBuilder::new(items)
    ///     .with_def_bool_mapper()
    ///     .with_toggle(true)
    ///     .build()
    ///     .to_waveform_str(&mut s)
    ///     .unwrap();
    /// assert_eq!(s.as_str(), "_|‾|_");
    /// ```
    pub fn to_waveform_str<const CAP: usize>(self, out: &mut heapless::String<CAP>) -> Result<(), WaveformStrError> {
        let mut slot = 0usize;
        let mut lens = [0usize; N];
        let mut n_slots = 0usize;

        // SAFETY: we pre-fill the buffer with zeros so all CAP positions are
        // accessible by index. Slot-writes use char::encode_utf8 output (valid UTF-8)
        // or b'\n'. After in-place compaction, set_len(wp) is sound: wp <= CAP
        // (enforced by the slot formula) and [0..wp] is valid UTF-8.
        let vec = unsafe { out.as_mut_vec() };
        vec.clear();
        // infallible: exactly CAP pushes
        for _ in 0..CAP {
            let _ = vec.push(0u8);
        } 

        for chars in self {
            if n_slots == 0 {
                n_slots = chars.len();
                if n_slots == 0 {
                    vec.clear();
                    return Err(WaveformStrError::Empty);
                }
                // Reserve one byte per '\n' separator; split the rest evenly across n_slots.
                // Guarantees: n_slots * slot + (n_slots - 1) <= CAP.
                slot = (CAP + 1).saturating_sub(n_slots) / n_slots;
            }
            for (i, ch) in chars.iter().enumerate() {
                let mut tmp = [0u8; 4];
                let enc = ch.encode_utf8(&mut tmp);
                if lens[i] + enc.len() > slot {
                    vec.clear();
                    return Err(WaveformStrError::Overflow);
                }
                let offset = i * slot + lens[i];
                vec[offset..offset + enc.len()].copy_from_slice(enc.as_bytes());
                lens[i] += enc.len();
            }
        }

        if n_slots == 0 {
            vec.clear();
            return Err(WaveformStrError::Empty);
        }

        // Compact: slot 0 is already at position 0; move slots 1..n_slots leftward.
        let mut wp = lens[0];
        for i in 1..n_slots {
            vec[wp] = b'\n';
            wp += 1;
            let src = i * slot;
            vec.copy_within(src..src + lens[i], wp);
            wp += lens[i];
        }

        vec.truncate(wp);
        Ok(())
    }
}

impl<const N: usize, GM: GenMapper, I> Iterator for Generator<N, GM, I>
where
    I: Iterator<Item = Item<GM::Val, N>>,
{
    type Item = Vec<char, N>;

    fn next(&mut self) -> Option<Vec<char, N>> {
        // Resolve the item to emit, handling gap-fill as early returns.
        let item = if let Some(ref p) = self.pending {
            if self.current_index < p.index {
                self.current_index += 1;
                return Some(self.fill_chars.clone());
            }
            self.pending.take().unwrap()
        } else {
            let item = self.inner.next()?;
            if self.current_index > 0 && item.index < self.current_index {
                error!("Decreasing index {} after {}. This is not supported, stop generating", item.index, self.current_index);
                return None;
            }
            if item.index > self.current_index {
                if let Some(lv) = &self.last_values {
                    self.fill_chars = self.map_to_chars(lv)
                        .or_else(|| { error!("No character mapping for fill value at index {}, stop generating", item.index); None })?;
                    self.pending = Some(item);
                    self.current_index += 1;
                    return Some(self.fill_chars.clone());
                } else {
                    self.current_index = item.index;
                }
            }
            item
        };
        let chars = if self.use_toggle && self.last_values.is_some() {
            self.compute_chars(&item.values)
        } else {
            self.map_to_chars(&item.values)
        }.or_else(|| { error!("No character mapping for value at index {}, stop generating", item.index); None })?;
        self.last_values = Some(item.values.clone());
        self.current_index += 1;
        Some(chars)
    }
}

#[cfg(feature = "std")]
impl<const N: usize, GM: GenMapper, I> Generator<N, GM, I>
where
    I: Iterator<Item = Item<GM::Val, N>>,
{
    /// Collects all items into a multi-line waveform string.
    ///
    /// Signal lines are joined with `\n`. No trailing newline.
    /// Requires the `std` feature.
    ///
    /// # Example
    ///
    /// ```
    /// use wobblechar::{Builder, GeneratorBuilder};
    ///
    /// let items = Builder::<2>::new_from_string("_|‾\n‾|_")
    ///     .with_def_bool_mapper()
    ///     .build();
    /// let s = GeneratorBuilder::new(items)
    ///     .with_def_bool_mapper()
    ///     .with_toggle(true)
    ///     .build()
    ///     .to_waveform_string();
    /// assert_eq!(s, "_|‾\n‾|_");
    /// ```
    pub fn to_waveform_string(self) -> String {
        let mut lines: std::vec::Vec<String> = std::vec::Vec::new();
        for chars in self {
            if lines.is_empty() {
                lines = (0..chars.len()).map(|_| String::new()).collect();
            }
            for (i, ch) in chars.iter().enumerate() {
                lines[i].push(*ch);
            }
        }
        lines.join("\n")
    }
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use super::mapper::{default, constant};
    #[cfg(feature = "std")]
    use super::mapper::hash;
    use crate::{Builder, Entry};

    // ── Default bool: char-level ───────────────────────────────────────────────

    // (case, use_toggle, expected chars)
    const GEN_BOOL_CASES: [(&str, bool, &[char]); 2] = [
        ("_|‾|_", false, &['_', '‾', '‾', '_', '_']),
        ("_|‾|_", true,  &['_', '|', '‾', '|', '_']),
    ];

    #[test]
    fn test_gen_bool() {
        for (case, use_toggle, exp) in &GEN_BOOL_CASES {
            let items: Vec<_, 5> = Builder::<1>::new_from_string(case)
                .with_def_bool_mapper().build().collect();
            let result: Vec<Vec<char, 1>, 5> =
                Generator::new(items.into_iter(), default::BoolGenMapper::new(), *use_toggle).collect();
            assert_eq!(result.len(), exp.len(), "length mismatch for '{}' (use_toggle={})", case, use_toggle);
            for (r, &e) in result.iter().zip(exp.iter()) {
                assert_eq!(r.as_slice(), &[e], "char mismatch for '{}' (use_toggle={})", case, use_toggle);
            }
        }
    }

    // ── Default bool: string output (std) ─────────────────────────────────────

    #[cfg(feature = "std")]
    struct GenBoolStrTc {
        toggle: bool,
        case:   &'static str,
        exp:    &'static str,
    }

    #[cfg(feature = "std")]
    const GEN_BOOL_STR_CASES: [GenBoolStrTc; 7] = [
        GenBoolStrTc { 
            toggle: false,
            case: "_|‾|_",
            exp:  "_‾‾__"
        },
        GenBoolStrTc {
            toggle: true,  
            case: "_|‾|_",
            exp:  "_|‾|_"
        },
        GenBoolStrTc {
            toggle: true,
            case: "‾|_|‾",
            exp:  "‾|_|‾"
        },
        GenBoolStrTc {
            toggle: true,
             case: "_",
             exp:  "_"
        },
        GenBoolStrTc {
            toggle: true,
            case: "‾",
            exp:  "‾"
        },
        GenBoolStrTc {
            toggle: true,
            case: "_|‾",
            exp:  "_|‾"
        },
        GenBoolStrTc {
            toggle: true,
            case: "‾|_",
            exp:  "‾|_"
       },
    ];

    #[cfg(feature = "std")]
    #[test]
    fn test_gen_bool_to_string() {
        for tc in &GEN_BOOL_STR_CASES {
            let items: Vec<_, 10> = Builder::<1>::new_from_string(tc.case)
                .with_def_bool_mapper().build().collect();
            let s = Generator::new(items.into_iter(), default::BoolGenMapper::new(), tc.toggle)
                .to_waveform_string();
            assert_eq!(s, tc.exp, "string mismatch for '{}' (toggle={})", tc.case, tc.toggle);
        }
    }

    // ── Default bool: multi-line (std) ────────────────────────────────────────

    #[cfg(feature = "std")]
    #[test]
    fn test_gen_bool_multi_to_string() {
        let waveform = "___‾‾_\n_‾____";
        let items: Vec<_, 6> = Builder::<2>::new_from_string(waveform)
            .with_def_bool_mapper().build().collect();
        let s = Generator::new(items.into_iter(), default::BoolGenMapper::new(), false)
            .to_waveform_string();
        assert_eq!(waveform, s);
    }

    // ── to_waveform_str (no_std) ──────────────────────────────────────────────

    #[test]
    fn test_gen_bool_to_waveform_str() {
        // Single-line round-trip.
        let items: Vec<_, 5> = Builder::<1>::new_from_string("_|‾|_")
            .with_def_bool_mapper().build().collect();
        let mut out: heapless::String<8> = heapless::String::new();
        Generator::new(items.into_iter(), default::BoolGenMapper::new(), true)
            .to_waveform_str(&mut out)
            .unwrap();
        assert_eq!(out.as_str(), "_|‾|_");
    }

    #[test]
    fn test_gen_bool_multi_to_waveform_str() {
        // Multi-line: two signals, checks that lines are joined with '\n'.
        let waveform = "___‾‾_\n_‾____";
        let items: Vec<_, 6> = Builder::<2>::new_from_string(waveform)
            .with_def_bool_mapper().build().collect();
        let mut out: heapless::String<32> = heapless::String::new();
        Generator::new(items.into_iter(), default::BoolGenMapper::new(), false)
            .to_waveform_str(&mut out)
            .unwrap();
        assert_eq!(out.as_str(), waveform);
    }

    #[test]
    fn test_gen_bool_waveform_str_capacity_overflow() {
        // Buffer too small → Overflow.
        let items: Vec<_, 5> = Builder::<1>::new_from_string("_|‾|_")
            .with_def_bool_mapper().build().collect();
        let mut out: heapless::String<4> = heapless::String::new();
        let result = Generator::new(items.into_iter(), default::BoolGenMapper::new(), true)
            .to_waveform_str(&mut out);
        assert_eq!(result, Err(WaveformStrError::Overflow));
    }

    #[test]
    fn test_gen_bool_waveform_str_empty() {
        // Empty iterator → Empty.
        let items: Vec<Item<bool, 1>, 0> = Vec::new();
        let mut out: heapless::String<8> = heapless::String::new();
        let result = Generator::new(items.into_iter(), default::BoolGenMapper::new(), false)
            .to_waveform_str(&mut out);
        assert_eq!(result, Err(WaveformStrError::Empty));
    }

    // ── Index gap filling ─────────────────────────────────────────────────────

    fn bool_item(val: bool, index: usize) -> Item<bool, 1> {
        let mut values: Vec<bool, 1> = Vec::new();
        let _ = values.push(val);
        Item { values, index, changed: false }
    }

    #[test]
    fn test_gen_bool_gap_at_start() {
        // First item at index 2 (no prior values): no fill possible, just skip to index 2.
        // Second item at index 3: contiguous, no fill.
        let items = [bool_item(false, 2), bool_item(true, 3)].into_iter();
        let result: Vec<Vec<char, 1>, 5> =
            Generator::new(items, default::BoolGenMapper::new(), false).collect();
        // Only 2 items should be yielded: '_' and '‾', no spurious fill.
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].as_slice(), &['_']);
        assert_eq!(result[1].as_slice(), &['‾']);
    }

    #[test]
    fn test_gen_bool_decreasing_index_stops() {
        // Items with decreasing index should cause the iterator to stop.
        let items = [bool_item(false, 0), bool_item(true, 1), bool_item(false, 0)].into_iter();
        let result: Vec<Vec<char, 1>, 5> =
            Generator::new(items, default::BoolGenMapper::new(), false).collect();
        // Should stop after the decreasing index, yielding only 2 items.
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_gen_bool_gap_filling() {
        // Items at indices 0 and 3; gap at 1, 2 should be filled with last value ('_').
        let items = [bool_item(false, 0), bool_item(true, 3)].into_iter();
        let result: Vec<Vec<char, 1>, 5> =
            Generator::new(items, default::BoolGenMapper::new(), false).collect();
        // index 0: '_', index 1 (fill): '_', index 2 (fill): '_', index 3: '‾'
        let expected: &[&[char]] = &[&['_'], &['_'], &['_'], &['‾']];
        for (r, e) in result.iter().zip(expected.iter()) {
            assert_eq!(r.as_slice(), *e);
        }
    }

    // ── Const bool mapper ─────────────────────────────────────────────────────

    const BOOL_MAP: [(char, Entry<bool>); 3] = [
        ('H', Entry::Value(true)),
        ('L', Entry::Value(false)),
        ('|', Entry::Toggle),
    ];

    #[cfg(feature = "std")]
    #[test]
    fn test_gen_const_bool_round_trip() {
        // Only cases where every change is a toggle: "LH"/"HL" without | would become "L|"/"H|".
        for case in &["L|H|L", "H|L|H", "L", "H"] {
            let items: Vec<_, 10> = Builder::<1>::new_from_string(case)
                .with_const_bool_map(&BOOL_MAP).build().collect();
            let s = Generator::new(items.into_iter(), constant::BoolGenMapper::new(&BOOL_MAP), true)
                .to_waveform_string();
            assert_eq!(*case, s, "round-trip failed for '{}'", case);
        }
    }

    // ── Const num mapper ──────────────────────────────────────────────────────

    const NUM_MAP: [(char, Entry<i8>); 3] = [
        ('X', Entry::Value(5)),
        ('_', Entry::Value(0)),
        ('|', Entry::Toggle),
    ];

    #[cfg(feature = "std")]
    #[test]
    fn test_gen_const_num_round_trip() {
        for case in &["_|X|_", "X|_|X", "_", "X"] {
            let items: Vec<_, 10> = Builder::<1>::new_from_string(case)
                .with_const_num_mapper::<i8>(&NUM_MAP).build().collect();
            let s = Generator::new(items.into_iter(), constant::NumGenMapper::new(&NUM_MAP), true)
                .to_waveform_string();
            assert_eq!(*case, s, "round-trip failed for '{}'", case);
        }
    }

    // ── Hash mappers ──────────────────────────────────────────────────────────

    #[cfg(feature = "std")]
    #[test]
    fn test_gen_hash_num_round_trip() {
        use std::collections::HashMap;
        let parser_map: HashMap<char, Entry<i8>> = [
            ('X', Entry::Value(5)),
            ('_', Entry::Value(0)),
            ('|', Entry::Toggle),
        ].into();
        let gen_map: HashMap<i8, char> = [(5, 'X'), (0, '_')].into();
        for case in &["_|X|_", "X|_|X"] {
            let items: Vec<_, 10> = Builder::<1>::new_from_string(case)
                .with_hash_num_mapper::<i8>(&parser_map).build().collect();
            let s = Generator::new(
                    items.into_iter(),
                    hash::NumGenMapper::new(&gen_map, Some('|')),
                    true,
                ).to_waveform_string();
            assert_eq!(*case, s, "round-trip failed for '{}'", case);
        }
    }
}
