//! Parse ASCII/UTF-8 waveform diagrams into a stream of decoded samples. And 
//! the other way around.
//!
//! `wobblechar` creates a bridge between the human-friendly world of text
//! waveforms and the structured data needed for programmatic processing. It was
//! born out of the need to make testing less tedious and more intuitive. 
//! 
//! `wobblechar` parser takes one or more lines of text waveforms and converts them 
//! into an iterator of [`Item`]s, one per character position. Each item carries
//! the decoded value for every line and a `changed` flag that is `true` 
//! whenever at least one line changed since the previous timestep.
//! 
//! `wobblechar` generator takes an iterator of [`Item`]s and converts it to an 
//! iterator of arrays with one or more chars for each step. 
//!
//! ## Getting started
//!
//! Use [`Builder`] to construct a parser:
//!
//! ```
//! use wobblechar::Builder;
//!
//! // Two-line waveform; each character is one timestep.
//! for item in Builder::<2>::new_from_string("
//! _|‾|_
//! ‾|_|‾
//! ")
//!     .with_def_bool_mapper()
//!     .build()
//! {
//!     println!("t={} values={:?} changed={}", item.index, item.values, item.changed);
//! }
//! ```
//!
//! ## Default character mapping
//!
//! The default mappers (`with_def_bool_mapper` / `with_def_num_mapper`) use:
//!
//! | Character | Meaning |
//! |-----------|---------|
//! | `_`       | Low (`false` / `0`) |
//! | `\|`      | Edge — toggles the previous value |
//! | anything else (e.g. `‾`, `X`) | High (`true` / `1`) |
//!
//! Custom mappings can be provided via [`Builder::with_const_bool_map`],
//! [`Builder::with_const_num_mapper`], or (with the `std` feature) the
//! `HashMap`-based variants.
//!
//! ## Multi-line input format
//!
//! Lines are separated by `\n`. Leading/trailing whitespace and `#` comments
//! are stripped. Lines may carry a label prefix (`Name: content`) to allow
//! interleaved or non-contiguous line blocks:
//!
//! ```text
//! CLK: _|‾|_|‾|_   # clock
//! DAT: ___|‾‾‾|_   # data
//! # some comment
//! CLK: ‾‾‾___‾‾‾   # clock continued
//! DAT: ___|‾‾‾|__  # data continued
//! ```
//! 
//! Any set of characters, starting from the first non-whitespace character 
//! up to the first `:` is considered the label. Except of course for the
//! `#`-character.
//! 
//! ## Parser and generator builders
//!
//! [`Builder`] and [`GeneratorBuilder`] are symmetric: both offer the same
//! mapper-selection methods (`with_def_bool_mapper`, `with_const_bool_map`,
//! etc.) and both follow the same pattern of chaining one mapper method then
//! calling `build()`.
//!
//! The one difference is that `GeneratorBuilder` has an extra
//! [`with_toggle`](GeneratorBuilder::with_toggle) method. When set to `true`,
//! the generator emits the toggle character (e.g. `'|'`) on value changes
//! instead of the explicit value character. This enables a round-trip: parsing
//! a waveform string, generating it back and parsing that again gives the same
//! values.
//!
//! The text itself can differ from the original, because an [`Item`] holds only
//! decoded values. Labels and comments are lost, and with `with_toggle(true)`
//! `__‾‾__` comes back as `__|‾|_`.
//!
//! Note: there is no `HashBoolGenMapper` — a `HashMap<bool, char>` with two
//! entries adds no value over `ConstBoolGenMapper`. Use that instead.
//!
//! ## `no_std` support
//!
//! The `std` feature is on by default and adds the `HashMap`-backed mappers.
//! For `no_std` environments, disable it with `default-features = false`.


#![cfg_attr(not(feature = "std"), no_std)]  // Set no_std if std is off

pub mod item;
pub use item::Item;

pub mod parser;
pub use parser::{
    Parser,
    Entry,
    ParseError,
    BoolMapper,
    NumMapper,
    LookupMap,
    Mapper,
    mapper,
};
pub use parser::builder::Builder;

pub mod generator;
pub use generator::{Generator, GenMapper, WaveformStrError};
pub use generator::mapper::default::{
    BoolGenMapper as DefaultBoolGenMapper,
    NumGenMapper as DefaultNumGenMapper
};
pub use generator::mapper::constant::{
    BoolGenMapper as ConstBoolGenMapper,
    NumGenMapper as ConstNumGenMapper
};
pub use generator::mapper as gen_mapper;
pub use generator::builder::GeneratorBuilder;
