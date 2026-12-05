use std::collections::BTreeMap;

use serde_json::Value;

pub type Fields = BTreeMap<String, Value>;

fn block(text: &str) -> Option<(&str, &str)> {
    if !text.starts_with("---\n") {
        return None;
    }
    let end = text[4..].find("\n---\n")? + 4;
    Some((&text[4..end], &text[end + 5..]))
}

pub fn parse(text: &str) -> Result<(Fields, &str), String> {
    if !text.starts_with("---\n") {
        return Err("no frontmatter block".into());
    }
    let (head, body) = block(text).ok_or_else(|| "frontmatter block not closed".to_string())?;
    let mut fields = Fields::new();
    for (i, line) in block_lines(head).into_iter().enumerate() {
        let n = i + 2;
        if line.ends_with('\r') {
            return Err(format!(
                "line {n}: a carriage return before the line feed is not allowed in frontmatter"
            ));
        }
        let (key, raw) = match line.split_once(": ") {
            Some((key, raw)) if is_key(key) => (key, raw),
            _ => return Err(format!("line {n}: expected 'key: <json value>'")),
        };
        if fields.contains_key(key) {
            return Err(format!("line {n}: duplicate key {key}"));
        }
        let value: Value = serde_json::from_str(raw)
            .map_err(|_| format!("line {n}: value for {key} is not a JSON value"))?;
        fields.insert(key.to_string(), value);
    }
    Ok((fields, body))
}

pub fn parse_lenient(text: &str) -> (Fields, &str) {
    let Some((head, body)) = block(text) else {
        return (Fields::new(), text);
    };
    let mut fields = Fields::new();
    for line in block_lines(head) {
        let line = line.trim_end_matches('\r');
        match line.split_once(": ") {
            Some((key, raw)) => {
                let value = serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.into()));
                fields.insert(key.to_string(), value);
            }
            None => {
                fields.insert(line.to_string(), Value::Null);
            }
        }
    }
    (fields, body)
}

fn block_lines(head: &str) -> Vec<&str> {
    if head.is_empty() {
        return Vec::new();
    }
    head.split('\n').collect()
}

fn is_key(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

pub fn string<'a>(fields: &'a Fields, key: &str) -> Option<&'a str> {
    fields.get(key).and_then(Value::as_str)
}

pub fn strings<'a>(fields: &'a Fields, key: &str) -> Vec<&'a str> {
    match fields.get(key) {
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const GOOD: &str =
        "---\ntitle: \"Deploy\"\nkind: \"topic\"\nroutes: [\"deploy\", \"CI\"]\n---\n\n# Deploy\n";

    #[test]
    fn parses_one_json_value_per_line() {
        let (fields, body) = parse(GOOD).unwrap();
        assert_eq!(fields["title"], json!("Deploy"));
        assert_eq!(fields["routes"], json!(["deploy", "CI"]));
        assert_eq!(body, "\n# Deploy\n");
        assert_eq!(strings(&fields, "routes"), vec!["deploy", "CI"]);
        assert_eq!(string(&fields, "kind"), Some("topic"));
    }

    #[test]
    fn reports_a_missing_block() {
        assert_eq!(parse("# Title\n").unwrap_err(), "no frontmatter block");
        assert_eq!(
            parse("---\ntitle: \"x\"\n").unwrap_err(),
            "frontmatter block not closed"
        );
        assert_eq!(
            parse("---\n---\n").unwrap_err(),
            "frontmatter block not closed"
        );
    }

    #[test]
    fn reports_malformed_lines() {
        assert_eq!(
            parse("---\ntitle \"x\"\n---\n").unwrap_err(),
            "line 2: expected 'key: <json value>'"
        );
        assert_eq!(
            parse("---\nTitle: \"x\"\n---\n").unwrap_err(),
            "line 2: expected 'key: <json value>'"
        );
        assert_eq!(
            parse("---\ntitle: x\n---\n").unwrap_err(),
            "line 2: value for title is not a JSON value"
        );
        assert_eq!(
            parse("---\ntitle: \"a\"\ntitle: \"b\"\n---\n").unwrap_err(),
            "line 3: duplicate key title"
        );
    }

    #[test]
    fn only_line_feed_ends_a_frontmatter_line() {
        let crlf = "---\ntitle: \"x\"\r\nkind: \"topic\"\n---\nbody";
        assert!(parse(crlf).unwrap_err().contains("carriage return"));
        let separated = "---\ntitle: \"x\"\u{2028}kind: \"topic\"\n---\nbody";
        assert_eq!(
            parse(separated).unwrap_err(),
            "line 2: value for title is not a JSON value"
        );
        let inside = "---\ntitle: \"a\u{2028}b\"\nkind: \"topic\"\n---\nbody";
        let (fields, _) = parse(inside).unwrap();
        assert_eq!(fields["title"], json!("a\u{2028}b"));
        assert_eq!(fields["kind"], json!("topic"));
    }

    #[test]
    fn empty_block_parses() {
        let (fields, body) = parse("---\n\n---\nbody").unwrap();
        assert!(fields.is_empty());
        assert_eq!(body, "body");
    }

    #[test]
    fn lenient_parse_keeps_raw_values() {
        let (fields, body) = parse_lenient("---\ntitle: plain words\nbroken\n---\nbody");
        assert_eq!(fields["title"], json!("plain words"));
        assert_eq!(fields["broken"], Value::Null);
        assert_eq!(body, "body");
        let (fields, body) = parse_lenient("no block");
        assert!(fields.is_empty());
        assert_eq!(body, "no block");
    }
}
