//! Platform-independent helpers for working with recognized text.

/// One word found by OCR, with its bounding box in pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrWord {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl OcrWord {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

/// A phrase located on screen or in an image: the box around all of its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextMatch {
    pub text: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl TextMatch {
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

/// Lowercases, drops punctuation and collapses whitespace: `"Hello,  World!"` → `"hello world"`.
pub fn normalize(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn compact(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Case-insensitive phrase search that ignores punctuation and tolerates OCR
/// splitting or merging words (`"Start Game"` matches `"STARTGAME"`).
pub fn contains_phrase(text: &str, phrase: &str) -> bool {
    let phrase_compact = compact(phrase);
    if phrase_compact.is_empty() {
        return false;
    }
    normalize(text).contains(&normalize(phrase)) || compact(text).contains(&phrase_compact)
}

/// Finds the first run of consecutive words that spells `phrase` and returns its bounding box.
pub fn find_phrase(words: &[OcrWord], phrase: &str) -> Option<TextMatch> {
    let target: Vec<String> = normalize(phrase)
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    if target.is_empty() || target.len() > words.len() {
        return None;
    }
    let normalized: Vec<String> = words.iter().map(|w| normalize(&w.text)).collect();
    let start = normalized
        .windows(target.len())
        .position(|window| window == target.as_slice())?;
    let hit = &words[start..start + target.len()];
    let left = hit.iter().map(|w| w.x).min()?;
    let top = hit.iter().map(|w| w.y).min()?;
    let right = hit.iter().map(|w| w.x + w.width).max()?;
    let bottom = hit.iter().map(|w| w.y + w.height).max()?;
    Some(TextMatch {
        text: hit
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: i32) -> OcrWord {
        OcrWord {
            text: text.into(),
            x,
            y: 10,
            width: 40,
            height: 12,
        }
    }

    #[test]
    fn normalizes_text() {
        assert_eq!(normalize("  Hello,   WORLD! "), "hello world");
    }

    #[test]
    fn phrase_search_is_forgiving() {
        assert!(contains_phrase("Press START GAME now", "start game"));
        assert!(contains_phrase("PressSTARTGAME", "start game"));
        assert!(!contains_phrase("Press start", "start game"));
        assert!(!contains_phrase("anything", "  !! "));
    }

    #[test]
    fn finds_phrase_box() {
        let words = [word("Click", 0), word("the", 50), word("Button!", 100)];
        let hit = find_phrase(&words, "the button").unwrap();
        assert_eq!((hit.x, hit.y, hit.width, hit.height), (50, 10, 90, 12));
        assert_eq!(hit.center(), (95, 16));
        assert!(find_phrase(&words, "missing").is_none());
        assert!(find_phrase(&words, "click the button and more").is_none());
    }
}
