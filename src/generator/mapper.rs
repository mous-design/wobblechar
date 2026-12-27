/// Trait for mapping values back to characters.
///
/// This is the reverse of the parser's [`Mapper`](crate::Mapper) trait:
/// it takes a decoded value and produces the character that represents it.
pub trait GenMapper {
    /// The value type this mapper handles.
    type Val: Copy + PartialEq;

    /// Maps a value to its character representation.
    ///
    /// Returns `None` if the value has no known character mapping.
    fn to_char(&self, val: Self::Val) -> Option<char>;

    /// Returns the toggle character, if this mapper supports one.
    fn toggle_char(&self) -> Option<char>;

    /// Returns `true` if the transition from `prev` to `next` can be
    /// expressed as a toggle (i.e. emitting the toggle character is correct).
    fn can_toggle(&self, prev: Self::Val, next: Self::Val) -> bool;
}

// ── Default mappers ───────────────────────────────────────────────────────────

/// [`GenMapper`] implementations using the default character set.
///
/// `false`/`0` → `'_'`, `true`/non-zero → `'‾'`, toggle character: `'|'`.
pub mod default {
    use super::GenMapper;
    use core::marker::PhantomData;
    use num_traits::Num;

    /// [`GenMapper`] for `bool` values using the default character set.
    ///
    /// `false` → `'_'`, `true` → `'‾'`, toggle character: `'|'`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct BoolGenMapper;

    impl BoolGenMapper {
        /// Creates a new `BoolGenMapper`.
        pub fn new() -> Self { Self }
    }

    impl GenMapper for BoolGenMapper {
        type Val = bool;

        fn to_char(&self, val: bool) -> Option<char> {
            Some(if val { '‾' } else { '_' })
        }

        fn toggle_char(&self) -> Option<char> { Some('|') }

        fn can_toggle(&self, prev: bool, next: bool) -> bool {
            prev != next
        }
    }

    /// [`GenMapper`] for numeric values using the default character set.
    ///
    /// `T::zero()` → `'_'`, any other value → `'‾'`, toggle character: `'|'`.
    /// Toggle is only possible between `T::zero()` and `T::one()`.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct NumGenMapper<T>(PhantomData<T>);

    impl<T> NumGenMapper<T> {
        /// Creates a new `NumGenMapper`.
        pub fn new() -> Self { Self(PhantomData) }
    }

    impl<T> GenMapper for NumGenMapper<T>
    where T: Num + Copy + PartialEq
    {
        type Val = T;

        fn to_char(&self, val: T) -> Option<char> {
            Some(if val == T::zero() { '_' } else { '‾' })
        }

        fn toggle_char(&self) -> Option<char> { Some('|') }

        fn can_toggle(&self, prev: T, next: T) -> bool {
            (prev.is_zero() && next.is_one()) || (prev.is_one() && next.is_zero())
        }
    }
}

// ── Const mappers ─────────────────────────────────────────────────────────────

/// [`GenMapper`] implementations backed by a compile-time slice of
/// `(char, Entry<T>)` pairs. Suitable for `no_std` environments.
pub mod constant {
    use super::GenMapper;
    use crate::Entry;
    use num_traits::{Num, WrappingAdd};

    /// [`GenMapper`] for `bool` values backed by a compile-time slice of
    /// `(char, Entry<bool>)` pairs.
    ///
    /// Uses reverse lookup to find the character for each value.
    /// Suitable for `no_std` environments.
    #[derive(Clone, Copy, Debug)]
    pub struct BoolGenMapper<'a> {
        map: &'a [(char, Entry<bool>)],
        toggle: Option<char>,
    }

    impl<'a> BoolGenMapper<'a> {
        /// Creates a new `BoolGenMapper` from a character map.
        pub fn new(map: &'a [(char, Entry<bool>)]) -> Self {
            let toggle = map.iter()
                .find(|(_, e)| matches!(e, Entry::Toggle))
                .map(|(c, _)| *c);
            Self { map, toggle }
        }
    }

    impl GenMapper for BoolGenMapper<'_> {
        type Val = bool;

        fn to_char(&self, val: bool) -> Option<char> {
            self.map.iter()
                .find(|(_, e)| matches!(e, Entry::Value(v) if *v == val))
                .map(|(c, _)| *c)
        }

        fn toggle_char(&self) -> Option<char> { self.toggle }

        fn can_toggle(&self, prev: bool, next: bool) -> bool { prev != next }
    }

    /// [`GenMapper`] for numeric values backed by a compile-time slice of
    /// `(char, Entry<T>)` pairs.
    ///
    /// Uses reverse lookup. Toggle is possible when the value changes and
    /// `prev + next == min + max`.
    /// Suitable for `no_std` environments.
    #[derive(Clone, Copy, Debug)]
    pub struct NumGenMapper<'a, T> {
        map: &'a [(char, Entry<T>)],
        toggle: Option<char>,
        min: T,
        max: T,
    }

    impl<'a, T: Num + Copy + Ord> NumGenMapper<'a, T> {
        /// Creates a new `NumGenMapper` from a character map.
        ///
        /// `min` and `max` are derived from the smallest and largest values in `map`.
        pub fn new(map: &'a [(char, Entry<T>)]) -> Self {
            let toggle = map.iter()
                .find(|(_, e)| matches!(e, Entry::Toggle))
                .map(|(c, _)| *c);
            let min = map.iter()
                .filter_map(|(_, e)| if let Entry::Value(v) = e { Some(*v) } else { None })
                .reduce(T::min)
                .unwrap_or(T::zero());
            let max = map.iter()
                .filter_map(|(_, e)| if let Entry::Value(v) = e { Some(*v) } else { None })
                .reduce(T::max)
                .unwrap_or(T::one());
            Self { map, toggle, min, max }
        }
    }

    impl<T: Num + Copy + Ord + WrappingAdd> GenMapper for NumGenMapper<'_, T> {
        type Val = T;

        fn to_char(&self, val: T) -> Option<char> {
            self.map.iter()
                .find(|(_, e)| matches!(e, Entry::Value(v) if *v == val))
                .map(|(c, _)| *c)
        }

        fn toggle_char(&self) -> Option<char> { self.toggle }

        fn can_toggle(&self, prev: T, next: T) -> bool {
            prev != next && prev.wrapping_add(&next) == self.min.wrapping_add(&self.max)
        }
    }
}

// ── Hash mappers (std only) ───────────────────────────────────────────────────

/// [`GenMapper`] implementations backed by a [`std::collections::HashMap`].
///
/// These mappers take a `HashMap<Val, char>` (value → character direction),
/// which is the reverse of the parser's `HashMap<char, Entry<Val>>`.
/// This gives O(1) lookups in [`GenMapper::to_char`].
///
/// Requires the `std` feature.
#[cfg(feature = "std")]
pub mod hash {
    use super::GenMapper;
    use std::collections::HashMap;
    use num_traits::{Num, WrappingAdd};

    /// [`GenMapper`] for numeric values backed by a `HashMap<T, char>`.
    pub struct NumGenMapper<'a, T> {
        val_to_char: &'a HashMap<T, char>,
        toggle: Option<char>,
        min: T,
        max: T,
    }

    impl<'a, T: Num + Copy + Ord + Eq + core::hash::Hash> NumGenMapper<'a, T> {
        /// Creates a new `NumGenMapper`.
        ///
        /// - `val_to_char`: maps each numeric value to its character
        /// - `toggle`: the toggle character, if any
        ///
        /// `min` and `max` for toggle detection are derived from the keys of `val_to_char`.
        pub fn new(val_to_char: &'a HashMap<T, char>, toggle: Option<char>) -> Self {
            let min = val_to_char.keys().copied().reduce(T::min)
                .unwrap_or(T::zero());
            let max = val_to_char.keys().copied().reduce(T::max)
                .unwrap_or(T::one());
            Self { val_to_char, toggle, min, max }
        }
    }

    impl<T: Num + Copy + Ord + Eq + core::hash::Hash + WrappingAdd> GenMapper for NumGenMapper<'_, T> {
        type Val = T;

        fn to_char(&self, val: T) -> Option<char> {
            self.val_to_char.get(&val).copied()
        }

        fn toggle_char(&self) -> Option<char> { self.toggle }

        fn can_toggle(&self, prev: T, next: T) -> bool {
            prev != next && prev.wrapping_add(&next) == self.min.wrapping_add(&self.max)
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::{GenMapper, constant, default};
    #[cfg(feature = "std")]
    use super::hash;
    use crate::Entry;

    // 5 lies halfway between min and max, so it is its own toggle counterpart.
    #[test]
    fn test_const_num_can_toggle() {
        const MAP: [(char, Entry<u8>); 4] = [
            ('L', Entry::Value(0)),
            ('M', Entry::Value(5)),
            ('H', Entry::Value(10)),
            ('|', Entry::Toggle),
        ];
        let mapper = constant::NumGenMapper::new(&MAP);
        assert!(mapper.can_toggle(0, 10));
        assert!(!mapper.can_toggle(0, 5));
        assert!(!mapper.can_toggle(5, 5));
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_hash_num_can_toggle() {
        let map = [(0u8, 'L'), (5, 'M'), (10, 'H')].into();
        let mapper = hash::NumGenMapper::new(&map, Some('|'));
        assert!(mapper.can_toggle(0, 10));
        assert!(!mapper.can_toggle(0, 5));
        assert!(!mapper.can_toggle(5, 5));
    }

    #[test]
    fn test_def_num_can_toggle_all_u8() {
        let mapper = default::NumGenMapper::<u8>::new();
        for prev in u8::MIN..=u8::MAX {
            for next in u8::MIN..=u8::MAX {
                let exp = matches!((prev, next), (0, 1) | (1, 0));
                assert_eq!(mapper.can_toggle(prev, next), exp, "prev={prev} next={next}");
            }
        }
    }

    #[test]
    fn test_const_num_can_toggle_all_u8() {
        for (min, max) in [(0u8, 255u8), (0, 10), (100, 200), (254, 255)] {
            let map = [('L', Entry::Value(min)), ('H', Entry::Value(max))];
            let mapper = constant::NumGenMapper::new(&map);
            for prev in min..=max {
                for next in min..=max {
                    let exp = prev != next && prev as i16 + next as i16 == min as i16 + max as i16;
                    assert_eq!(mapper.can_toggle(prev, next), exp, "min={min} max={max} prev={prev} next={next}");
                }
            }
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn test_hash_num_can_toggle_all_i8() {
        for (min, max) in [(-128i8, 127i8), (-5, 5), (-120, -100), (100, 120)] {
            let map = [(min, 'L'), (max, 'H')].into();
            let mapper = hash::NumGenMapper::new(&map, Some('|'));
            for prev in min..=max {
                for next in min..=max {
                    let exp = prev != next && prev as i16 + next as i16 == min as i16 + max as i16;
                    assert_eq!(mapper.can_toggle(prev, next), exp, "min={min} max={max} prev={prev} next={next}");
                }
            }
        }
    }
}
