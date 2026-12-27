# wobblechar

Parse ASCII/UTF-8 waveform diagrams into a stream of decoded samples, and
generate diagrams from samples.

`wobblechar` creates a bridge between the human-friendly world of text waveforms
and the structured data needed for programmatic processing. It was born out of the
need to make testing less tedious and more intuitive.

```text
CLK: _|‾|_|‾|_
DAT: ___|‾‾‾|_
```

## Getting started

Add to your `Cargo.toml`:

```toml
[dependencies]
wobblechar = "0.1"
```

Then parse a waveform:

```rust
use wobblechar::Builder;

for item in Builder::<2>::new_from_string("
    _|‾|_
    ‾|_|‾
")
    .with_def_bool_mapper()
    .build()
{
    println!("t={} values={:?} changed={}", item.index, item.values, item.changed);
}
```

## Default character mapping

| Character | Meaning |
|-----------|---------|
| `_` | Low (`false` / `0`) |
| `\|` | Edge — toggles the previous value |
| anything else (e.g. `‾`, `X`) | High (`true` / `1`) |

Custom mappings can be provided via `Builder::with_const_bool_map`,
`Builder::with_const_num_mapper`, or (with the `std` feature) the
`HashMap`-based variants.

## Multi-line labeled format

Lines can carry a label prefix (`Name: content`) to allow non-contiguous
continuation across blocks. This is useful when interleaving multiple signals:

```text
CLK: _|‾|_|‾|_   # clock
DAT: ___|‾‾|__   # data
# some comment
CLK: |‾|_|‾|_    # clock continued
DAT: __|‾‾‾|_    # data continued
```

## Generating waveforms

`GeneratorBuilder` does the reverse: it turns a stream of `Item`s back into text.

```rust
use wobblechar::{Builder, GeneratorBuilder};

let items = Builder::<2>::new_from_string("
    _|‾|_
    ‾|_|‾
")
    .with_def_bool_mapper()
    .build();

let waveform = GeneratorBuilder::new(items)
    .with_def_bool_mapper()
    .with_toggle(true) // write changes as `|`
    .build()
    .to_waveform_string();

assert_eq!(waveform, "_|‾|_\n‾|_|‾");
```

The values survive the round trip, but the text can differ: labels and comments
are lost, and `__‾‾__` comes back as `__|‾|_`.

`to_waveform_string` needs the `std` feature. Without it, use `to_waveform_str`,
which writes into a `heapless::String`.

## `no_std` support

The `std` feature is on by default and adds the `HashMap`-backed mappers.
Disable the default features to use `wobblechar` in embedded environments:

```toml
[dependencies]
wobblechar = { version = "0.1", default-features = false }
```

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option.

---

[Repository](https://github.com/mous-design/wobblechar) · [Documentation](https://docs.rs/wobblechar)
