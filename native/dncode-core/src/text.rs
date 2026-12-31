//! Text positions and edits. Columns are UTF-16 code units, which is both the
//! LSP default and the unit used by Java strings in the editor.

use crate::error::{Error, Result};
use regex::{NoExpand, Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pos {
    pub line: u32,
    pub character: u32,
}

#[derive(Debug, Clone)]
pub struct Edit {
    pub start: Pos,
    pub end: Pos,
    pub text: String,
}

/// Byte offset of a position, clamped to the end of its line or of the text.
pub fn offset_of(text: &str, pos: Pos) -> usize {
    let mut line_start = 0;
    for _ in 0..pos.line {
        match text[line_start..].find('\n') {
            Some(i) => line_start += i + 1,
            None => return text.len(),
        }
    }
    let mut units = 0u32;
    for (i, ch) in text[line_start..].char_indices() {
        if ch == '\n' || ch == '\r' || units >= pos.character {
            return line_start + i;
        }
        units += ch.len_utf16() as u32;
    }
    text.len()
}

/// `offset` must lie on a character boundary.
pub fn position_of(text: &str, offset: usize) -> Pos {
    let before = &text[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count() as u32;
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let character = before[line_start..].encode_utf16().count() as u32;
    Pos { line, character }
}

/// Applies non-overlapping LSP text edits.
pub fn apply_edits(text: &str, edits: &[Edit]) -> Result<String> {
    let mut spans: Vec<(usize, usize, usize)> = edits
        .iter()
        .enumerate()
        .map(|(i, e)| (offset_of(text, e.start), offset_of(text, e.end), i))
        .collect();
    // Back to front; equal starts in reverse order keeps array order in the output.
    spans.sort_by(|a, b| b.0.cmp(&a.0).then(b.2.cmp(&a.2)));
    let mut out = text.to_owned();
    let mut limit = text.len();
    for (start, end, i) in spans {
        if start > end || end > limit {
            return Err(Error::new("edit.overlap", "overlapping or invalid text edits"));
        }
        out.replace_range(start..end, &edits[i].text);
        limit = start;
    }
    Ok(out)
}

pub fn matcher(query: &str, is_regex: bool, case_sensitive: bool) -> Result<Regex> {
    if query.is_empty() {
        return Err(Error::new("search.empty", "kata pencarian kosong"));
    }
    let pattern = if is_regex { query.to_owned() } else { regex::escape(query) };
    RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .multi_line(true)
        .build()
        .map_err(|e| Error::new("search.regex", e.to_string()))
}

pub fn find_all(text: &str, re: &Regex, limit: usize) -> Vec<(Pos, Pos)> {
    re.find_iter(text)
        .filter(|m| !m.is_empty())
        .take(limit)
        .map(|m| (position_of(text, m.start()), position_of(text, m.end())))
        .collect()
}

pub fn replace_all(text: &str, re: &Regex, replacement: &str, is_regex: bool) -> (String, usize) {
    let count = re.find_iter(text).count();
    let out = if is_regex {
        re.replace_all(text, replacement).into_owned()
    } else {
        re.replace_all(text, NoExpand(replacement)).into_owned()
    };
    (out, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(line: u32, character: u32) -> Pos {
        Pos { line, character }
    }

    #[test]
    fn utf16_columns_round_trip() {
        let text = "a\n\u{1F980}x = 1;\n";
        let offset = offset_of(text, pos(1, 2));
        assert_eq!(&text[offset..offset + 1], "x");
        assert_eq!(position_of(text, offset), pos(1, 2));
    }

    #[test]
    fn edits_apply_back_to_front() {
        let edits = vec![
            Edit { start: pos(0, 0), end: pos(0, 0), text: "use a;\n".into() },
            Edit { start: pos(1, 0), end: pos(1, 2), text: "HashMap".into() },
        ];
        assert_eq!(apply_edits("x\nHa", &edits).unwrap(), "use a;\nx\nHashMap");
    }

    #[test]
    fn literal_replacement_does_not_expand() {
        let re = matcher("a.b", false, true).unwrap();
        assert_eq!(replace_all("a.b axb", &re, "$1", false), ("$1 axb".to_owned(), 1));
    }
}
