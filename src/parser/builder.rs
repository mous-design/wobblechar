use super::{Parser, Mapper, BoolMapper, NumMapper};
use super::mapper::{Entry, default, constant};
#[cfg(feature = "std")]
use super::mapper::hash;
use super::line_parser::ParseError;
use num_traits::{Num, WrappingAdd, WrappingSub};

/// Marker type used before a mapper has been selected.
pub struct NoMapper;

/// Builder for constructing a [`Parser`].
///
/// `N` is the number of output values (channels) the parsed needs to produce.
/// Start with [`new_from_string`](Builder::new_from_string), chain a mapper
/// method to select the character-to-value mapping, then call
/// [`build`](Builder::build) to obtain an iterator.
///
/// # Example
/// ```
/// use wobblechar::Builder;
/// let parser = Builder::<1>::new_from_string("_|‾|_")
///     .with_def_bool_mapper()
///     .build();
/// ```
pub struct Builder<'a, const N:usize, M = NoMapper>
{
    string: &'a str,
    mapper: M,
}
impl<'a, const N: usize> Builder<'a, N> {
    /// Creates a new `Builder` from a waveform string.
    ///
    /// Multiple lines are separated by `\n`. Leading and trailing whitespace
    /// per line is ignored, as are lines that are empty or consist only of
    /// a `#` comment. A line may carry a label prefix (`Name: content`) to
    /// allow non-contiguous continuation across blocks.
    pub fn new_from_string(string: &'a str) -> Self {
        Self { string, mapper: NoMapper }
    }

    /// Uses the default boolean mapper.
    ///
    /// Character mapping: `'_'` → `false`, `'|'` → toggle, any other character → `true`.
    pub fn with_def_bool_mapper(self) -> Builder<'a, N, BoolMapper<default::LookupBool>> {
        let lookup = default::LookupBool::new();
        let mapper =  BoolMapper::new(lookup);
        Builder {
            string: self.string,
            mapper,
        }
    }

    /// Uses the default numeric mapper with output type `T`.
    ///
    /// Character mapping: `'_'` → `T::zero()`, `'|'` → toggle, any other character → `T::one()`.
    pub fn with_def_num_mapper<T>(self) -> Builder<'a, N, NumMapper<default::LookupNum<T>>>
        where T: Num + Copy + Ord + WrappingAdd + WrappingSub,
    {
        let lookup = default::LookupNum::<T>::new();
        let mapper = NumMapper::new(lookup);
        Builder {
            string: self.string,
            mapper,
        }
    }

    /// Uses a boolean mapper backed by a `HashMap`.
    ///
    /// Characters not present in `map` are treated as unknown and will stop
    /// the parser when encountered.
    #[cfg(feature = "std")]
    pub fn with_hash_bool_mapper<'b>(self, map:&'b std::collections::HashMap<char, Entry<bool>>)
        -> Builder<'a, N, BoolMapper<hash::LookupBool<'b>>>
    {
        let lookup = hash::LookupBool::new(map);
        let mapper = BoolMapper::new(lookup);
        Builder {
            string: self.string,
            mapper,
        }
    }

    /// Uses a numeric mapper with output type `T` backed by a `HashMap`.
    ///
    /// `min` and `max` are derived from the smallest and largest values in `map`.
    /// Characters not present in `map` are treated as unknown and will stop
    /// the parser when encountered.
    #[cfg(feature = "std")]
    pub fn with_hash_num_mapper<'b, T>(self, map:&'b std::collections::HashMap<char, Entry<T>>)
        -> Builder<'a, N, NumMapper<hash::LookupNum<'b, T>>>
        where T: Num + Copy + Ord + WrappingAdd + WrappingSub,
    {
        let lookup = hash::LookupNum::<T>::new(map);
        let mapper = NumMapper::new(lookup);
        Builder {
            string: self.string,
            mapper,
        }
    }

    /// Uses a boolean mapper backed by a compile-time slice of `(char, Entry<bool>)` pairs.
    ///
    /// Suitable for `no_std` environments. Characters not present in `map` are
    /// treated as unknown and will stop the parser when encountered.
    pub fn with_const_bool_map<'b>(self, map:&'b [(char, Entry<bool>)])
        -> Builder<'a, N, BoolMapper<constant::LookupBool<'b>>>
    {
        let lookup = constant::LookupBool::new(map);
        let mapper = BoolMapper::new(lookup);
        Builder {
            string: self.string,
            mapper,
        }
    }

    /// Uses a numeric mapper with output type `T` backed by a compile-time slice
    /// of `(char, Entry<T>)` pairs.
    /// This mapper allows you to have any number of values, for example for 
    /// tri-state logic.
    ///
    /// `min` and `max` are derived from the smallest and largest values in `map`.
    /// Suitable for `no_std` environments. Characters not present in `map` are
    /// treated as unknown and will stop the parser when encountered.
    pub fn with_const_num_mapper<'b, T>(self, map:&'b [(char, Entry<T>)])
        -> Builder<'a, N, NumMapper<constant::LookupNum<'b,T>>>
        where T: Num + Copy + Ord + WrappingAdd + WrappingSub,
    {
        let lookup = constant::LookupNum::<T>::new(map);
        let mapper = NumMapper::new(lookup);
        Builder {
            string: self.string,
            mapper,
        }
    }
}

impl<'a, const N: usize, M> Builder<'a, N, M>
where M:Mapper
{
    /// Builds the parser, returning an error if the input cannot be parsed
    /// (e.g. the number of output lines exceeds `N`).
    pub fn try_build(self) -> Result<Parser<'a, N, M>, ParseError> {
        Parser::new(self.string, self.mapper)
    }

    /// Builds the parser. Panics if the input cannot be parsed. Good for testing.
    ///
    /// Use [`try_build`](Builder::try_build) to handle errors explicitly.
    pub fn build(self) -> Parser<'a, N, M> {
        self.try_build().unwrap()
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Item;
    use heapless::Vec;

    #[test]
    fn test_builder_def_bool() {
        let items: Vec<Item<bool, 1>, 10> =
            Builder::<1>::new_from_string("_|‾|_").with_def_bool_mapper().build().collect();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].values[0], false);
        assert_eq!(items[2].values[0], true);
    }

    #[test]
    fn test_builder_def_num() {
        let items: Vec<Item<u8, 1>, 10> =
            Builder::<1>::new_from_string("_|‾|_").with_def_num_mapper::<u8>().build().collect();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].values[0], 0u8);
        assert_eq!(items[2].values[0], 1u8);
    }

    #[test]
    fn test_builder_const_bool() {
        const MAP: [(char, Entry<bool>); 3] = [
            ('H', Entry::Value(true)),
            ('L', Entry::Value(false)),
            ('|', Entry::Toggle),
        ];
        let items: Vec<Item<bool, 1>, 10> =
            Builder::<1>::new_from_string("L|H|L").with_const_bool_map(&MAP).build().collect();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].values[0], false);
        assert_eq!(items[2].values[0], true);
    }

    #[test]
    fn test_builder_const_num() {
        const MAP: [(char, Entry<i8>); 3] = [
            ('X', Entry::Value(5i8)),
            ('_', Entry::Value(0i8)),
            ('|', Entry::Toggle),
        ];
        let items: Vec<Item<i8, 1>, 10> =
            Builder::<1>::new_from_string("_|X|_").with_const_num_mapper::<i8>(&MAP).build().collect();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].values[0], 0i8);
        assert_eq!(items[2].values[0], 5i8);
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_hash_bool() {
        use std::collections::HashMap;
        let map: HashMap<char, Entry<bool>> = [
            ('H', Entry::Value(true)),
            ('L', Entry::Value(false)),
            ('|', Entry::Toggle),
        ].into();
        let items: Vec<Item<bool, 1>, 10> =
            Builder::<1>::new_from_string("L|H|L").with_hash_bool_mapper(&map).build().collect();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].values[0], false);
        assert_eq!(items[2].values[0], true);
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_builder_hash_num() {
        use std::collections::HashMap;
        let map: HashMap<char, Entry<i8>> = [
            ('X', Entry::Value(5i8)),
            ('_', Entry::Value(0i8)),
            ('|', Entry::Toggle),
        ].into();
        let items: Vec<Item<i8, 1>, 10> =
            Builder::<1>::new_from_string("_|X|_").with_hash_num_mapper::<i8>(&map).build().collect();
        assert_eq!(items.len(), 5);
        assert_eq!(items[0].values[0], 0i8);
        assert_eq!(items[2].values[0], 5i8);
    }

    #[test]
    fn test_builder_try_build_ok() {
        assert!(Builder::<1>::new_from_string("_|‾").with_def_bool_mapper().try_build().is_ok());
    }

    #[test]
    fn test_builder_try_build_err() {
        // 2 lines but N=1 → should fail
        assert!(Builder::<1>::new_from_string("_|‾\n‾|_").with_def_bool_mapper().try_build().is_err());
    }
}
