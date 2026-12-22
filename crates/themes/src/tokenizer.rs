//! Dependency-free JSON/JSONC tokenizer used by both the runtime highlighter
//! and the build script that derives theme palettes.
//!
//! The token classes mirror the scope structure of `assets/syntax/JSON.sublime-syntax`
//! so that the build script can align syntect's highlighted spans with these
//! tokens and record one color per class per theme.

/// Token classes, one per distinct scope stack the JSON syntax can produce.
///
/// The build script verifies that every class maps to exactly one color per
/// theme; if a class ever shows two colors the build fails loudly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Class {
    /// Whitespace, BOM and any unrecognized character.
    Text,
    /// `{` `}` `[` `]` `,`
    Punct,
    /// `:`
    Colon,
    /// Opening `"` of an object key.
    KeyQuoteOpen,
    /// Closing `"` of an object key.
    KeyQuoteClose,
    /// Object key content.
    Key,
    /// Escape sequence inside an object key.
    KeyEscape,
    /// Opening `"` of a string value.
    StrQuoteOpen,
    /// Closing `"` of a string value.
    StrQuoteClose,
    /// String value content.
    Str,
    /// Escape sequence inside a string value.
    StrEscape,
    /// Digits and exponent characters of a number.
    Num,
    /// Leading `-` of a number.
    NumSign,
    /// `.` inside a number.
    NumDot,
    /// `true`
    KwTrue,
    /// `false`
    KwFalse,
    /// `null`
    KwNull,
    /// `//` line comment marker (and leading `*` lines in block comments share
    /// the `punctuation.definition.comment` scope, but sit on a different scope
    /// stack, so they are tracked separately as [`Class::CommentStar`]).
    CommentMarkLine,
    /// `/*` block comment opener.
    CommentMarkOpen,
    /// `*/` block comment closer.
    CommentMarkClose,
    /// `//` comment body, including the trailing newline.
    CommentLine,
    /// `/* */` comment body.
    CommentBlock,
    /// Leading `*` of a line inside a block comment.
    CommentStar,
}

impl Class {
    /// Every variant, in declaration order.
    pub const ALL: &[Class] = &[
        Class::Text,
        Class::Punct,
        Class::Colon,
        Class::KeyQuoteOpen,
        Class::KeyQuoteClose,
        Class::Key,
        Class::KeyEscape,
        Class::StrQuoteOpen,
        Class::StrQuoteClose,
        Class::Str,
        Class::StrEscape,
        Class::Num,
        Class::NumSign,
        Class::NumDot,
        Class::KwTrue,
        Class::KwFalse,
        Class::KwNull,
        Class::CommentMarkLine,
        Class::CommentMarkOpen,
        Class::CommentMarkClose,
        Class::CommentLine,
        Class::CommentBlock,
        Class::CommentStar,
    ];

    /// Name of the corresponding [`crate::Palette`] field.
    ///
    /// The build script emits struct literals using these names, so a drift
    /// between this list and the `Palette` struct is a compile error.
    pub fn field_name(self) -> &'static str {
        match self {
            Class::Text => "text",
            Class::Punct => "punct",
            Class::Colon => "colon",
            Class::KeyQuoteOpen => "key_quote_open",
            Class::KeyQuoteClose => "key_quote_close",
            Class::Key => "key",
            Class::KeyEscape => "key_escape",
            Class::StrQuoteOpen => "str_quote_open",
            Class::StrQuoteClose => "str_quote_close",
            Class::Str => "str_content",
            Class::StrEscape => "str_escape",
            Class::Num => "num",
            Class::NumSign => "num_sign",
            Class::NumDot => "num_dot",
            Class::KwTrue => "kw_true",
            Class::KwFalse => "kw_false",
            Class::KwNull => "kw_null",
            Class::CommentMarkLine => "comment_mark_line",
            Class::CommentMarkOpen => "comment_mark_open",
            Class::CommentMarkClose => "comment_mark_close",
            Class::CommentLine => "comment_line",
            Class::CommentBlock => "comment_block",
            Class::CommentStar => "comment_star",
        }
    }
}

/// Length in bytes of the UTF-8 character starting with `first`.
///
/// Input is always valid UTF-8 (`&str`), so continuation bytes are present.
fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        _ => 4,
    }
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Tokenize `input` into `(class, start, end)` byte ranges that cover the
/// input exactly, in order, without gaps or overlaps.
///
/// Lenient by design: malformed JSON still tokenizes without panicking;
/// unrecognized input falls back to [`Class::Text`].
pub fn tokenize(input: &str) -> Vec<(Class, usize, usize)> {
    let b = input.as_bytes();
    let n = b.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        match b[i] {
            b' ' | b'\t' | b'\r' | b'\n' => {
                let start = i;
                while i < n && matches!(b[i], b' ' | b'\t' | b'\r' | b'\n') {
                    i += 1;
                }
                out.push((Class::Text, start, i));
            }
            b'{' | b'}' | b'[' | b']' | b',' => {
                out.push((Class::Punct, i, i + 1));
                i += 1;
            }
            b':' => {
                out.push((Class::Colon, i, i + 1));
                i += 1;
            }
            b'"' => {
                i = lex_string(input, i, &mut out);
            }
            b'-' | b'0'..=b'9' => {
                i = lex_number(input, i, &mut out);
            }
            b't' => {
                i = lex_keyword(input, i, "true", Class::KwTrue, &mut out);
            }
            b'f' => {
                i = lex_keyword(input, i, "false", Class::KwFalse, &mut out);
            }
            b'n' => {
                i = lex_keyword(input, i, "null", Class::KwNull, &mut out);
            }
            b'/' => {
                i = lex_slash(input, i, &mut out);
            }
            _ => {
                let len = utf8_len(b[i]).min(n - i);
                out.push((Class::Text, i, i + len));
                i += len;
            }
        }
    }
    out
}

/// True when, after position `j`, only whitespace and comments precede a `:`.
///
/// On valid JSON this is equivalent to the syntax definition's context rule
/// (a string is a key exactly where a key is expected); it also tolerates
/// JSONC comments between the key and the colon.
fn follows_colon(input: &str, mut j: usize) -> bool {
    let b = input.as_bytes();
    let n = b.len();
    loop {
        while j < n && matches!(b[j], b' ' | b'\t' | b'\r' | b'\n') {
            j += 1;
        }
        if j + 1 < n && b[j] == b'/' && b[j + 1] == b'/' {
            while j < n && b[j] != b'\n' {
                j += 1;
            }
            continue;
        }
        if j + 1 < n && b[j] == b'/' && b[j + 1] == b'*' {
            j += 2;
            while j + 1 < n && !(b[j] == b'*' && b[j + 1] == b'/') {
                j += 1;
            }
            j = (j + 2).min(n);
            continue;
        }
        break;
    }
    j < n && b[j] == b':'
}

/// Lex a string starting at the opening `"` at `start`; returns the position
/// after the string.
fn lex_string(input: &str, start: usize, out: &mut Vec<(Class, usize, usize)>) -> usize {
    let b = input.as_bytes();
    let n = b.len();
    let mut i = start + 1;
    let content_start = i;
    let mut escapes: Vec<(usize, usize)> = Vec::new();
    let mut closed = false;
    while i < n {
        match b[i] {
            b'\\' => {
                let esc_start = i;
                i += 1;
                if i < n {
                    if b[i] == b'u' {
                        i += 1;
                        let hex_start = i;
                        while i < n && i - hex_start < 4 && b[i].is_ascii_hexdigit() {
                            i += 1;
                        }
                    } else {
                        i += utf8_len(b[i]).min(n - i);
                    }
                }
                escapes.push((esc_start, i));
            }
            b'"' => {
                closed = true;
                break;
            }
            // A raw newline terminates the string (the syntax flags it as
            // invalid); the newline itself is left for the whitespace rule.
            b'\n' => break,
            _ => {
                i += utf8_len(b[i]).min(n - i);
            }
        }
    }

    let is_key = closed && follows_colon(input, i + 1);
    let (quote_open, quote_close, content, escape) = if is_key {
        (
            Class::KeyQuoteOpen,
            Class::KeyQuoteClose,
            Class::Key,
            Class::KeyEscape,
        )
    } else {
        (
            Class::StrQuoteOpen,
            Class::StrQuoteClose,
            Class::Str,
            Class::StrEscape,
        )
    };

    out.push((quote_open, start, start + 1));
    let mut cur = content_start;
    for (esc_start, esc_end) in escapes {
        if esc_start > cur {
            out.push((content, cur, esc_start));
        }
        out.push((escape, esc_start, esc_end));
        cur = esc_end;
    }
    if i > cur {
        out.push((content, cur, i));
    }
    if closed {
        out.push((quote_close, i, i + 1));
        i + 1
    } else {
        i
    }
}

/// Lex a number starting at `start`; returns the position after the number.
///
/// Mirrors the syntax definition's integer/float patterns: a leading `-` and
/// a decimal `.` are only recognized when digits follow, and an exponent is
/// only consumed when it is complete (`[eE][-+]?\d+`).
fn lex_number(input: &str, start: usize, out: &mut Vec<(Class, usize, usize)>) -> usize {
    let b = input.as_bytes();
    let n = b.len();
    let mut i = start;

    if b[i] == b'-' {
        if i + 1 < n && b[i + 1].is_ascii_digit() {
            out.push((Class::NumSign, i, i + 1));
            i += 1;
        } else {
            out.push((Class::Text, i, i + 1));
            return i + 1;
        }
    }

    let int_start = i;
    while i < n && b[i].is_ascii_digit() {
        i += 1;
    }
    if i > int_start {
        out.push((Class::Num, int_start, i));
    }

    if i + 1 < n && b[i] == b'.' && b[i + 1].is_ascii_digit() {
        out.push((Class::NumDot, i, i + 1));
        i += 1;
        let frac_start = i;
        while i < n && b[i].is_ascii_digit() {
            i += 1;
        }
        out.push((Class::Num, frac_start, i));
    }

    if i < n && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < n && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < n && b[j].is_ascii_digit() {
            while j < n && b[j].is_ascii_digit() {
                j += 1;
            }
            out.push((Class::Num, i, j));
            i = j;
        }
    }

    i
}

/// Lex a keyword at `start` if it matches exactly with word boundaries
/// (the syntax uses `\btrue\b` etc.); otherwise emit one `Text` character.
fn lex_keyword(
    input: &str,
    start: usize,
    word: &str,
    class: Class,
    out: &mut Vec<(Class, usize, usize)>,
) -> usize {
    let b = input.as_bytes();
    let n = b.len();
    let end = start + word.len();
    let before_ok = start == 0 || !is_word_byte(b[start - 1]);
    let after_ok = end >= n || !is_word_byte(b[end]);
    if before_ok && after_ok && end <= n && &b[start..end] == word.as_bytes() {
        out.push((class, start, end));
        end
    } else {
        out.push((Class::Text, start, start + 1));
        start + 1
    }
}

/// Lex a `/`: a line comment, a block comment, or a plain `Text` character.
fn lex_slash(input: &str, start: usize, out: &mut Vec<(Class, usize, usize)>) -> usize {
    let b = input.as_bytes();
    let n = b.len();
    let mut i = start;

    if i + 1 < n && b[i + 1] == b'/' {
        out.push((Class::CommentMarkLine, i, i + 2));
        i += 2;
        let body_start = i;
        while i < n && b[i] != b'\n' {
            i += utf8_len(b[i]).min(n - i);
        }
        // The syntax's `$\n?` match keeps the trailing newline in the comment
        // scope, so it belongs to the body token.
        if i < n {
            i += 1;
        }
        out.push((Class::CommentLine, body_start, i));
        return i;
    }

    if i + 1 < n && b[i + 1] == b'*' {
        out.push((Class::CommentMarkOpen, i, i + 2));
        i += 2;
        let mut seg_start = i;
        let mut line_start = false;
        while i < n {
            if b[i] == b'*' && i + 1 < n && b[i + 1] == b'/' {
                if i > seg_start {
                    out.push((Class::CommentBlock, seg_start, i));
                }
                out.push((Class::CommentMarkClose, i, i + 2));
                return i + 2;
            }
            if b[i] == b'\n' {
                i += 1;
                line_start = true;
                continue;
            }
            if line_start {
                // `^\s*(\*)` with the star captured as
                // `punctuation.definition.comment`; the whitespace stays body.
                while i < n && matches!(b[i], b' ' | b'\t') {
                    i += 1;
                }
                if i < n && b[i] == b'\n' {
                    // Blank line: the newline handler at the loop top runs.
                    continue;
                }
                if i + 1 < n && b[i] == b'*' && b[i + 1] == b'/' {
                    // Closing marker after leading whitespace; the close
                    // check at the loop top handles it.
                    continue;
                }
                if i < n
                    && b[i] == b'*'
                    && !(i + 1 < n && (b[i + 1] == b'/' || b[i + 1] == b'*'))
                {
                    if i > seg_start {
                        out.push((Class::CommentBlock, seg_start, i));
                    }
                    out.push((Class::CommentStar, i, i + 1));
                    i += 1;
                    seg_start = i;
                    line_start = false;
                    continue;
                }
                line_start = false;
                if i >= n {
                    break;
                }
            }
            i += utf8_len(b[i]).min(n - i);
        }
        if i > seg_start {
            out.push((Class::CommentBlock, seg_start, i));
        }
        return i;
    }

    out.push((Class::Text, i, i + 1));
    i + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(input: &str) -> Vec<(Class, String)> {
        tokenize(input)
            .into_iter()
            .map(|(c, s, e)| (c, input[s..e].to_string()))
            .collect()
    }

    #[test]
    fn tokenize_covers_input_exactly() {
        let inputs = [
            "{}",
            "{\"a\": 1}",
            "{\r\n    \"key\": \"value\",\r\n    \"n\": -1.5e+10\r\n}",
            "// c\n/* b */\n[true, false, null]",
            "\"unterminated",
            "{\"a\": \"b\" // tail",
            "\u{FEFF}{\"bom\": true}",
            "-x 1. 1e truex null_",
        ];
        for input in inputs {
            let tokens = tokenize(input);
            let mut pos = 0;
            for (_, s, e) in &tokens {
                assert_eq!(*s, pos, "gap in {input:?}");
                pos = *e;
            }
            assert_eq!(pos, input.len(), "tokens do not cover {input:?}");
        }
    }

    #[test]
    fn distinguishes_keys_from_string_values() {
        assert_eq!(
            classes("{\"a\": \"b\"}"),
            vec![
                (Class::Punct, "{".into()),
                (Class::KeyQuoteOpen, "\"".into()),
                (Class::Key, "a".into()),
                (Class::KeyQuoteClose, "\"".into()),
                (Class::Colon, ":".into()),
                (Class::Text, " ".into()),
                (Class::StrQuoteOpen, "\"".into()),
                (Class::Str, "b".into()),
                (Class::StrQuoteClose, "\"".into()),
                (Class::Punct, "}".into()),
            ]
        );
        // A string in an array is a value even when followed by a colon
        // (invalid JSON, but the lookahead must not misfire on valid input).
        assert_eq!(
            classes("[\"a\", \"b\"]")[1],
            (Class::StrQuoteOpen, "\"".into())
        );
    }

    #[test]
    fn splits_number_sign_dot_and_exponent() {
        assert_eq!(
            classes("-1.5e+10"),
            vec![
                (Class::NumSign, "-".into()),
                (Class::Num, "1".into()),
                (Class::NumDot, ".".into()),
                (Class::Num, "5".into()),
                (Class::Num, "e+10".into()),
            ]
        );
        // Incomplete constructs stay plain text, mirroring the syntax regexes.
        assert_eq!(classes("1.")[1], (Class::Text, ".".into()));
        assert_eq!(classes("1e")[1], (Class::Text, "e".into()));
        assert_eq!(classes("-x")[0], (Class::Text, "-".into()));
    }

    #[test]
    fn keywords_require_word_boundaries() {
        assert_eq!(classes("true")[0], (Class::KwTrue, "true".into()));
        assert_eq!(classes("false")[0], (Class::KwFalse, "false".into()));
        assert_eq!(classes("null")[0], (Class::KwNull, "null".into()));
        assert!(classes("truex").iter().all(|(c, _)| *c == Class::Text));
        assert!(classes("null_").iter().all(|(c, _)| *c == Class::Text));
    }

    #[test]
    fn separates_escapes_from_string_content() {
        assert_eq!(
            classes("\"a\\n\\u0041b\""),
            vec![
                (Class::StrQuoteOpen, "\"".into()),
                (Class::Str, "a".into()),
                (Class::StrEscape, "\\n".into()),
                (Class::StrEscape, "\\u0041".into()),
                (Class::Str, "b".into()),
                (Class::StrQuoteClose, "\"".into()),
            ]
        );
        let key_tokens = classes("{\"k\\\"y\": 1}");
        assert!(key_tokens.contains(&(Class::KeyEscape, "\\\"".into())));
        assert!(key_tokens.contains(&(Class::Key, "k".into())));
        assert!(key_tokens.contains(&(Class::Key, "y".into())));
    }

    #[test]
    fn line_comment_body_includes_trailing_newline() {
        assert_eq!(
            classes("// hi\nnext"),
            vec![
                (Class::CommentMarkLine, "//".into()),
                (Class::CommentLine, " hi\n".into()),
                (Class::Text, "n".into()),
                (Class::Text, "e".into()),
                (Class::Text, "x".into()),
                (Class::Text, "t".into()),
            ]
        );
    }

    #[test]
    fn block_comment_marks_body_and_leading_stars() {
        assert_eq!(
            classes("/* a\n * b\n */"),
            vec![
                (Class::CommentMarkOpen, "/*".into()),
                (Class::CommentBlock, " a\n ".into()),
                (Class::CommentStar, "*".into()),
                (Class::CommentBlock, " b\n ".into()),
                (Class::CommentMarkClose, "*/".into()),
            ]
        );
    }

    #[test]
    fn comments_do_not_start_inside_strings() {
        let tokens = classes("\"http://x\"");
        assert!(tokens.iter().all(|(c, _)| *c != Class::CommentMarkLine));
        assert_eq!(tokens[1], (Class::Str, "http://x".into()));
    }
}
