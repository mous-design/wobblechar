//! Builder for [`Generator`].

use super::{Generator, GenMapper};
use super::mapper::{default,constant};
#[cfg(feature = "std")]
use super::mapper::hash;
use crate::{Item, Entry};
use num_traits::{Num, WrappingAdd};

/// Marker type used before a mapper has been selected.
pub struct NoGenMapper;

/// Builder for constructing a [`Generator`].
///
/// Start with [`new`](GeneratorBuilder::new), chain one mapper-selection
/// method, optionally call [`with_toggle`](GeneratorBuilder::with_toggle),
/// then call [`build`](GeneratorBuilder::build) to obtain a [`Generator`]
/// iterator.
///
/// # Example
///
/// ```
/// use wobblechar::{Builder, GeneratorBuilder};
///
/// const START_WAVE: &str = "_|‾|_";
/// let items = Builder::<1>::new_from_string(START_WAVE)
///     .with_def_bool_mapper()
///     .build();
///
/// // N is inferred from `items`; no turbofish needed.
/// let mut waveform: heapless::String<16> = heapless::String::new();
/// GeneratorBuilder::new(items)
///     .with_def_bool_mapper()
///     .with_toggle(true)
///     .build()
///     .to_waveform_str(&mut waveform)
///     .unwrap();
///
/// assert_eq!(waveform.as_str(), START_WAVE);
/// ```
pub struct GeneratorBuilder<const N: usize, I, GM = NoGenMapper> {
    inner: I,
    mapper: GM,
    use_toggle: bool,
}

// ── Constructor and mapper-selection methods ──────────────────────────────────

impl<const N: usize, I> GeneratorBuilder<N, I> {
    /// Creates a new `GeneratorBuilder` from an iterator of [`Item`]s.
    ///
    /// Toggle is disabled by default; call
    /// [`with_toggle(true)`](GeneratorBuilder::with_toggle) to enable it.
    pub fn new(inner: I) -> Self {
        Self { inner, mapper: NoGenMapper, use_toggle: false }
    }

    /// Uses the default boolean mapper.
    ///
    /// Character mapping: `'_'` → `false`, `'‾'` → `true`, toggle character `'|'`.
    pub fn with_def_bool_mapper(self) -> GeneratorBuilder<N, I, default::BoolGenMapper> {
        GeneratorBuilder {
            inner: self.inner,
            mapper: default::BoolGenMapper::new(),
            use_toggle: self.use_toggle,
        }
    }

    /// Uses the default numeric mapper with output type `T`.
    ///
    /// Character mapping: `'_'` → `T::zero()`, `'‾'` → `T::one()`, toggle character `'|'`.
    pub fn with_def_num_mapper<T>(self) -> GeneratorBuilder<N, I, default::NumGenMapper<T>>
    where T: Num + Copy + PartialEq,
    {
        GeneratorBuilder {
            inner: self.inner,
            mapper: default::NumGenMapper::new(),
            use_toggle: self.use_toggle,
        }
    }

    /// Uses a boolean mapper backed by a compile-time slice of
    /// `(char, Entry<bool>)` pairs.
    ///
    /// Suitable for `no_std` environments.
    pub fn with_const_bool_map<'b>(self, map: &'b [(char, Entry<bool>)])
        -> GeneratorBuilder<N, I, constant::BoolGenMapper<'b>>
    {
        GeneratorBuilder {
            inner: self.inner,
            mapper: constant::BoolGenMapper::new(map),
            use_toggle: self.use_toggle,
        }
    }

    /// Uses a numeric mapper backed by a compile-time slice of
    /// `(char, Entry<T>)` pairs.
    ///
    /// `min` and `max` are derived from the values in `map` to determine
    /// toggle eligibility. Suitable for `no_std` environments.
    pub fn with_const_num_mapper<'b, T>(self, map: &'b [(char, Entry<T>)])
        -> GeneratorBuilder<N, I, constant::NumGenMapper<'b, T>>
    where T: Num + Copy + Ord + WrappingAdd,
    {
        GeneratorBuilder {
            inner: self.inner,
            mapper: constant::NumGenMapper::new(map),
            use_toggle: self.use_toggle,
        }
    }

    /// Uses a numeric mapper with output type `T` backed by a `HashMap<T, char>`.
    ///
    /// - `val_to_char`: maps each numeric value to its character
    /// - `toggle`: the toggle character, if any
    ///
    /// `min` and `max` for toggle detection are derived from the keys of `val_to_char`.
    /// Requires the `std` feature.
    #[cfg(feature = "std")]
    pub fn with_hash_num_mapper<'b, T>(
        self,
        val_to_char: &'b std::collections::HashMap<T, char>,
        toggle: Option<char>,
    ) -> GeneratorBuilder<N, I, hash::NumGenMapper<'b, T>>
    where T: Num + Copy + Ord + Eq + std::hash::Hash + WrappingAdd,
    {
        GeneratorBuilder {
            inner: self.inner,
            mapper: hash::NumGenMapper::new(val_to_char, toggle),
            use_toggle: self.use_toggle,
        }
    }
}

// ── Toggle option (available at any stage) ────────────────────────────────────

impl<const N: usize, I, GM> GeneratorBuilder<N, I, GM> {
    /// Sets whether the toggle character should be emitted on value changes.
    ///
    /// When `true`, the toggle character (e.g. `'|'`) is emitted instead of
    /// the explicit value character whenever the mapper supports it.
    /// Defaults to `false`.
    ///
    /// Can be called before or after the mapper-selection method.
    pub fn with_toggle(mut self, use_toggle: bool) -> Self {
        self.use_toggle = use_toggle;
        self
    }
}

// ── Build ─────────────────────────────────────────────────────────────────────

impl<const N: usize, I, GM> GeneratorBuilder<N, I, GM>
where
    GM: GenMapper,
    I: Iterator<Item = Item<GM::Val, N>>,
{
    /// Builds the [`Generator`] iterator.
    pub fn build(self) -> Generator<N, GM, I> {
        Generator::new(self.inner, self.mapper, self.use_toggle)
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Builder;
    use heapless::Vec;

    // ── Default bool ──────────────────────────────────────────────────────────

    #[test]
    fn test_builder_toggle_default_is_false() {
        // Default use_toggle=false → explicit chars, no toggle character
        let items: Vec<_, 5> = Builder::<1>::new_from_string("_|‾|_")
            .with_def_bool_mapper().build().collect();
        let result: Vec<Vec<char, 1>, 5> = GeneratorBuilder::new(items.into_iter())
            .with_def_bool_mapper()
            .build()
            .collect();
        let expected: &[&[char]] = &[&['_'], &['‾'], &['‾'], &['_'], &['_']];
        for (r, e) in result.iter().zip(expected.iter()) {
            assert_eq!(r.as_slice(), *e);
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_def_bool_with_toggle() {
        let items = Builder::<1>::new_from_string("_|‾|_")
            .with_def_bool_mapper().build();
        let s = GeneratorBuilder::new(items)
            .with_def_bool_mapper()
            .with_toggle(true)
            .build()
            .to_waveform_string();
        assert_eq!(s, "_|‾|_");
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_toggle_before_mapper() {
        // with_toggle can be called before the mapper selection
        let items = Builder::<1>::new_from_string("_|‾|_")
            .with_def_bool_mapper().build();
        let s = GeneratorBuilder::new(items)
            .with_toggle(true)
            .with_def_bool_mapper()
            .build()
            .to_waveform_string();
        assert_eq!(s, "_|‾|_");
    }

    // ── Other mappers: round-trip (std) ───────────────────────────────────────

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_def_num() {
        let items = Builder::<1>::new_from_string("_|‾|_")
            .with_def_num_mapper::<u8>().build();
        let s = GeneratorBuilder::new(items)
            .with_def_num_mapper::<u8>()
            .with_toggle(true)
            .build()
            .to_waveform_string();
        assert_eq!(s, "_|‾|_");
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_const_bool() {
        const MAP: [(char, Entry<bool>); 3] = [
            ('H', Entry::Value(true)),
            ('L', Entry::Value(false)),
            ('|', Entry::Toggle),
        ];
        let items = Builder::<1>::new_from_string("L|H|L")
            .with_const_bool_map(&MAP).build();
        let s = GeneratorBuilder::new(items)
            .with_const_bool_map(&MAP)
            .with_toggle(true)
            .build()
            .to_waveform_string();
        assert_eq!(s, "L|H|L");
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_const_num() {
        const MAP: [(char, Entry<i8>); 3] = [
            ('X', Entry::Value(5)),
            ('_', Entry::Value(0)),
            ('|', Entry::Toggle),
        ];
        let items = Builder::<1>::new_from_string("_|X|_")
            .with_const_num_mapper::<i8>(&MAP).build();
        let s = GeneratorBuilder::new(items)
            .with_const_num_mapper::<i8>(&MAP)
            .with_toggle(true)
            .build()
            .to_waveform_string();
        assert_eq!(s, "_|X|_");
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_hash_num() {
        use std::collections::HashMap;
        let parser_map: HashMap<char, Entry<i8>> = [
            ('X', Entry::Value(5i8)),
            ('_', Entry::Value(0i8)),
            ('|', Entry::Toggle),
        ].into();
        let gen_map: HashMap<i8, char> = [(5i8, 'X'), (0i8, '_')].into();
        let items = Builder::<1>::new_from_string("_|X|_")
            .with_hash_num_mapper::<i8>(&parser_map).build();
        let s = GeneratorBuilder::new(items)
            .with_hash_num_mapper::<i8>(&gen_map, Some('|'))
            .with_toggle(true)
            .build()
            .to_waveform_string();
        assert_eq!(s, "_|X|_");
    }
}
