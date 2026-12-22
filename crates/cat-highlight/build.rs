//! Build script: derives a static color palette per embedded theme.
//!
//! For each theme in the upstream `themes` crate's assets (read in place at
//! `../themes/assets`, never modified here) this runs the same syntect
//! highlighting pipeline `sfsu cat` used at runtime, aligns the highlighted
//! spans with the token classes from `src/tokenizer.rs`, and records one
//! color per class.
//! The result is emitted as `palettes.rs` in OUT_DIR and included by the
//! crate, so runtime highlighting needs no deserialization or regex work.
//!
//! If a token class ever maps to two different colors (meaning the tokenizer
//! classes do not match the syntax definition's scope structure), the build
//! fails with the offending context instead of silently picking one.

#[path = "src/tokenizer.rs"]
mod tokenizer;

use std::collections::BTreeMap;
use std::path::Path;

use syntect::easy::HighlightLines;
use syntect::highlighting::ThemeSet;
use syntect::parsing::{SyntaxSet, SyntaxSetBuilder};
use syntect::util::{as_24_bit_terminal_escaped, LinesWithEndings};
use tokenizer::{tokenize, Class};

/// Sample document exercising every token class. Keep in sync with
/// `Class::ALL`; the build fails if a class is not exercised.
const SAMPLE: &str = r#"{
    "key": "value",
    "ke\"y": "esc \" \\ \/ \b \f \n \r \t A",
    "int": 42,
    "neg": -17,
    "float": 3.14,
    "exp": 1.5e-10,
    "exp2": 6.022E+23,
    "zero": 0,
    "t": true,
    "f": false,
    "n": null,
    "empty_obj": {},
    "empty_arr": [],
    "nested": {"arr": [1, "two", true, null, {"deep": [false]}]},
    // line comment
    /* block comment */
    /*
     * starred block
     */
    "after": "comments"
}
"#;

type Rgb = (u8, u8, u8);

/// Highlight `sample` with `theme` and return `(color, start, end)` spans
/// covering the sample exactly, where color is the exact RGB that
/// `as_24_bit_terminal_escaped` emits (post foreground/background blending).
fn highlight_spans(theme: &syntect::highlighting::Theme, ps: &SyntaxSet, sample: &str) -> Vec<(Rgb, usize, usize)> {
    let syntax = ps
        .find_syntax_by_extension("json")
        .expect("JSON syntax missing");
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut spans = Vec::new();
    let mut pos = 0;
    for line in LinesWithEndings::from(sample) {
        let ranges = highlighter
            .highlight_line(line, ps)
            .expect("highlighting failed");
        for (style, text) in ranges {
            // Capture the exact emitted color by running the real emission
            // function on an empty string and parsing the SGR sequence.
            let esc = as_24_bit_terminal_escaped(&[(style, "")], false);
            let rgb = parse_sgr(&esc);
            let end = pos + text.len();
            assert_eq!(&sample[pos..end], text, "span text mismatch");
            spans.push((rgb, pos, end));
            pos = end;
        }
    }
    assert_eq!(pos, sample.len(), "spans do not cover the sample");
    spans
}

/// Parse `\x1b[38;2;r;g;bm` into `(r, g, b)`.
fn parse_sgr(esc: &str) -> Rgb {
    let body = esc
        .strip_prefix("\x1b[38;2;")
        .and_then(|s| s.strip_suffix('m'))
        .unwrap_or_else(|| panic!("unexpected SGR sequence: {esc:?}"));
    let mut parts = body.split(';');
    let r = parts.next().and_then(|p| p.parse().ok());
    let g = parts.next().and_then(|p| p.parse().ok());
    let b = parts.next().and_then(|p| p.parse().ok());
    match (r, g, b, parts.next()) {
        (Some(r), Some(g), Some(b), None) => (r, g, b),
        _ => panic!("unexpected SGR sequence: {esc:?}"),
    }
}

/// Align highlighted spans with tokenizer classes and return one color per
/// class. Panics on conflicts or unexercised classes.
fn derive_palette(spans: &[(Rgb, usize, usize)], sample: &str) -> BTreeMap<Class, Rgb> {
    let tokens = tokenize(sample);

    // Tokens must cover the sample exactly.
    let mut pos = 0;
    for (_, start, end) in &tokens {
        assert_eq!(*start, pos, "tokenizer gap in sample");
        pos = *end;
    }
    assert_eq!(pos, sample.len(), "tokenizer does not cover sample");

    let mut colors: BTreeMap<Class, Rgb> = BTreeMap::new();
    for (class, tok_start, tok_end) in &tokens {
        for (rgb, span_start, span_end) in spans {
            if *span_end <= *tok_start {
                continue;
            }
            if *span_start >= *tok_end {
                break;
            }
            match colors.get(class) {
                Some(existing) if existing != rgb => panic!(
                    "color conflict for {class:?}: {existing:?} vs {rgb:?} near {:?}",
                    &sample[*tok_start..(*tok_end).min(tok_start + 40)]
                ),
                _ => {
                    colors.insert(*class, *rgb);
                }
            }
        }
    }

    for class in Class::ALL {
        assert!(
            colors.contains_key(class),
            "sample does not exercise {class:?}"
        );
    }
    colors
}

fn main() {
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR missing");
    let manifest_dir =
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing");
    // Upstream `themes` crate assets, read in place; watch them (and the
    // tokenizer) so palette derivation reruns when they change.
    let assets = Path::new(&manifest_dir).join("../themes/assets");
    println!("cargo:rerun-if-changed=src/tokenizer.rs");
    println!("cargo:rerun-if-changed={}", assets.join("themes").display());
    println!("cargo:rerun-if-changed={}", assets.join("syntax").display());

    let mut theme_set =
        ThemeSet::load_from_folder(assets.join("themes")).expect("failed to load theme set");
    theme_set
        .themes
        .retain(|name, _| name.starts_with("Catppuccin"));
    println!("deriving palettes for {} themes", theme_set.themes.len());

    let mut builder = SyntaxSetBuilder::new();
    builder
        .add_from_folder(assets.join("syntax"), true)
        .expect("failed to load syntaxes");
    let ps = builder.build();

    let mut code = String::from("pub static PALETTES: &[(&str, Palette)] = &[\n");
    for (name, theme) in &theme_set.themes {
        let spans = highlight_spans(theme, &ps, SAMPLE);
        let colors = derive_palette(&spans, SAMPLE);
        code.push_str(&format!("    ({name:?}, Palette {{\n"));
        for class in Class::ALL {
            let (r, g, b) = colors[class];
            code.push_str(&format!("        {}: ({r}, {g}, {b}),\n", class.field_name()));
        }
        code.push_str("    }),\n");
    }
    code.push_str("];\n");

    std::fs::write(Path::new(&out_dir).join("palettes.rs"), code)
        .expect("failed to write palettes.rs");
}
