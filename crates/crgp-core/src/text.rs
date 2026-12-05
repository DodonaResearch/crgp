pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !is_line_break(c) {
            continue;
        }
        lines.push(&text[start..at]);
        let mut end = at + c.len_utf8();
        if c == '\r'
            && let Some(&(next, '\n')) = chars.peek()
        {
            chars.next();
            end = next + 1;
        }
        start = end;
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r'
            | '\u{0b}'
            | '\u{0c}'
            | '\u{1c}'
            | '\u{1d}'
            | '\u{1e}'
            | '\u{85}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

pub fn tokens(text: &str, chars_per_token: usize) -> usize {
    text.chars().count().div_ceil(chars_per_token.max(1))
}

pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

pub fn code_point(c: char) -> String {
    format!("U+{:04X}", c as u32)
}

const HIDDEN: &[(u32, u32)] = &[
    (0x00AD, 0x00AD),
    (0x034F, 0x034F),
    (0x0600, 0x0605),
    (0x061C, 0x061C),
    (0x06DD, 0x06DD),
    (0x070F, 0x070F),
    (0x0890, 0x0891),
    (0x08E2, 0x08E2),
    (0x115F, 0x1160),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x200B, 0x200F),
    (0x2028, 0x202E),
    (0x2060, 0x206F),
    (0x2800, 0x2800),
    (0x3164, 0x3164),
    (0xFE00, 0xFE0F),
    (0xFEFF, 0xFEFF),
    (0xFFA0, 0xFFA0),
    (0xFFF0, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0000, 0xE0FFF),
];

pub fn is_format(c: char) -> bool {
    let code = c as u32;
    HIDDEN
        .binary_search_by(|&(low, high)| {
            if high < code {
                std::cmp::Ordering::Less
            } else if low > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

pub fn is_unsafe_control(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t') || is_format(c)
}

pub fn has_hidden(text: &str) -> bool {
    text.chars().any(is_unsafe_control)
}

pub fn escape_terminal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_unsafe_control(c) {
            out.push_str(&format!("\\u{{{:04x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

pub fn escape_line(text: &str) -> String {
    escape_terminal(text).replace('\n', "\\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_terminal_controls_but_keeps_layout() {
        assert_eq!(escape_terminal("a\u{1b}[2Jb"), "a\\u{001b}[2Jb");
        assert_eq!(escape_terminal("line\n\tindent"), "line\n\tindent");
        assert_eq!(escape_terminal("x\ry"), "x\\u{000d}y");
        assert_eq!(escape_terminal("\u{202e}abc"), "\\u{202e}abc");
        assert_eq!(escape_terminal("\u{9b}31m"), "\\u{009b}31m");
        assert_eq!(escape_line("one\ntwo"), "one\\ntwo");
        assert_eq!(escape_terminal("caf\u{e9}"), "caf\u{e9}");
        assert_eq!(escape_terminal("a\u{200b}b"), "a\\u{200b}b");
        assert_eq!(escape_terminal("a\u{061c}b"), "a\\u{061c}b");
        assert_eq!(escape_terminal("a\u{2028}b"), "a\\u{2028}b");
        assert_eq!(
            escape_terminal("\u{e0041}\u{e007f}"),
            "\\u{e0041}\\u{e007f}"
        );
        assert_eq!(escape_terminal("\u{feff}x"), "\\u{feff}x");
        assert!(has_hidden("x\u{2066}y"));
        for c in [
            '\u{034f}',
            '\u{115f}',
            '\u{1160}',
            '\u{3164}',
            '\u{ffa0}',
            '\u{180b}',
            '\u{180c}',
            '\u{180d}',
            '\u{180e}',
            '\u{180f}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{2800}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{e0100}',
            '\u{e01ef}',
            '\u{e0fff}',
            '\u{1d173}',
            '\u{fff0}',
            '\u{00ad}',
            '\u{061c}',
        ] {
            assert!(is_format(c), "{:04X}", c as u32);
            assert!(
                escape_terminal(&c.to_string()).starts_with("\\u{"),
                "{:04X}",
                c as u32
            );
        }
        for c in [
            'a',
            '\u{00a0}',
            '\u{3000}',
            '\u{1d159}',
            '\u{1f600}',
            '\u{e1000}',
            '\u{fe10}',
        ] {
            assert!(!is_format(c), "{:04X}", c as u32);
        }
        let mut sorted = HIDDEN.to_vec();
        sorted.sort();
        assert_eq!(sorted, HIDDEN.to_vec());
        assert!(HIDDEN.windows(2).all(|w| w[0].1 < w[1].0));
        assert!(!has_hidden("plain text\n"));
    }

    #[test]
    fn splits_like_python_splitlines() {
        assert_eq!(split_lines(""), Vec::<&str>::new());
        assert_eq!(split_lines("a\n"), vec!["a"]);
        assert_eq!(split_lines("a\n\nb"), vec!["a", "", "b"]);
        assert_eq!(split_lines("a\r\nb\rc"), vec!["a", "b", "c"]);
        assert_eq!(split_lines("a\u{0c}b\u{2028}c\n"), vec!["a", "b", "c"]);
    }

    #[test]
    fn counts_tokens_by_characters_rounding_up() {
        assert_eq!(tokens("", 4), 0);
        assert_eq!(tokens("abcd", 4), 1);
        assert_eq!(tokens("abcde", 4), 2);
        assert_eq!(tokens("\u{e9}\u{e9}\u{e9}\u{e9}", 4), 1);
    }

    #[test]
    fn formats_thousands() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1,000");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn formats_code_points() {
        assert_eq!(code_point('\u{2014}'), "U+2014");
        assert_eq!(code_point('a'), "U+0061");
    }
}
