// Windows counterpart of MarkEdit's EditorModuleTokenizer (NLTokenizer on macOS).
// Semantics mirrored from MarkEditKit/Sources/Bridge/Native/Modules/EditorModuleTokenizer.swift:
// all indices are UTF-16 code units within the anchor line; tokenize returns a
// line-local {from, to} (at least one character), the move functions return
// absolute positions (line-local + anchor.offset) and fall back to ±1 character.

use icu_segmenter::WordSegmenter;

// WordSegmenter is not Sync, so cache one per thread (bridge commands run on
// Tauri's async pool threads).
thread_local! {
    static SEGMENTER: WordSegmenter = WordSegmenter::new_auto();
}

/// Word-like segments of `text` as (start, end) pairs in UTF-16 code units.
fn word_ranges(text: &str) -> Vec<(usize, usize)> {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    SEGMENTER.with(|segmenter| {
        let mut iter = segmenter.segment_utf16(&utf16);
        let mut ranges = Vec::new();
        let mut prev = 0usize;
        while let Some(boundary) = iter.next() {
            if boundary == 0 {
                continue;
            }
            if iter.word_type().is_word_like() {
                ranges.push((prev, boundary));
            }
            prev = boundary;
        }
        ranges
    })
}

/// The word-like token range containing `pos`, if any (UTF-16 indices).
pub fn token_range_at(text: &str, pos: usize) -> Option<(usize, usize)> {
    word_ranges(text)
        .into_iter()
        .find(|&(from, to)| from <= pos && pos < to)
}

/// Unique word-like tokens in order of first appearance (like the Swift
/// EditorModuleCompletion.tokens).
pub fn words(text: &str) -> Vec<String> {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut seen = std::collections::HashSet::new();
    let mut result = Vec::new();
    for (from, to) in word_ranges(text) {
        let word = String::from_utf16_lossy(&utf16[from..to]);
        if seen.insert(word.clone()) {
            result.push(word);
        }
    }
    result
}

/// Token range containing `pos` (line-local, UTF-16). At least one character.
pub fn tokenize(text: &str, pos: usize) -> (usize, usize) {
    let ranges = word_ranges(text);
    if let Some(&(from, to)) = ranges.iter().find(|&&(from, to)| from <= pos && pos < to) {
        return (from, to.max(from + 1));
    }
    // pos sits on whitespace/punctuation or tokenization failed: select one character
    (pos, pos + 1)
}

/// Absolute position after moving one word backward from `pos` (line-local).
pub fn move_word_backward(text: &str, pos: usize, offset: i64) -> i64 {
    let location = locations(text).into_iter().rev().find(|&loc| loc < pos);
    match location {
        Some(loc) => loc as i64 + offset,
        None => pos as i64 + offset - 1,
    }
}

/// Absolute position after moving one word forward from `pos` (line-local).
pub fn move_word_forward(text: &str, pos: usize, offset: i64) -> i64 {
    let location = locations(text).into_iter().find(|&loc| loc > pos);
    match location {
        Some(loc) => loc as i64 + offset,
        None => pos as i64 + offset + 1,
    }
}

/// Sorted bounds (start and end) of every word-like token, like the Swift `locations`.
fn locations(text: &str) -> Vec<usize> {
    let mut result: Vec<usize> = word_ranges(text)
        .into_iter()
        .flat_map(|(from, to)| [from, to])
        .collect();
    result.dedup();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenize_japanese() {
        // 今日/は/良い/天気/です — pos 3 is inside 良い (UTF-16: 今=0 日=1 は=2 良=3 い=4)
        let (from, to) = tokenize("今日は良い天気です", 3);
        assert!(from <= 3 && to > 3 && to > from);
    }

    #[test]
    fn tokenize_on_space_selects_one_char() {
        assert_eq!(tokenize("ab cd", 2), (2, 3));
    }

    #[test]
    fn moves_are_absolute() {
        let text = "今日は良い天気です";
        let forward = move_word_forward(text, 0, 100);
        assert!(forward > 100);
        let backward = move_word_backward(text, 5, 100);
        assert!((100..105).contains(&backward));
    }
}
