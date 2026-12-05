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

pub fn is_format(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}'
            | '\u{0600}'..='\u{0605}'
            | '\u{061c}'
            | '\u{06dd}'
            | '\u{070f}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08e2}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e007f}'
    )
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
