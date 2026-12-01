//! Furigana: the hiragana reading over each run of kanji in Japanese lyrics.
//!
//! Readings come from Lindera's IPADIC dictionary (pure Rust; built into the program, where
//! the system loads only the pages it reads). Each word the dictionary splits off with kanji
//! in it is matched against its reading so that kana written in the word (okurigana, as in
//! 降って) stay bare and only the kanji get a reading: 夜明け → 夜明(よあ)け.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::OnceLock;

use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;

/// A reading over the characters `chars` (indices of `char`s, not bytes) of a text.
#[derive(Debug, Clone, PartialEq)]
pub struct Ruby {
    pub chars: Range<usize>,
    pub reading: String,
}

/// A kanji, or a mark that stands for one (々 repeats the one before, ヶ in place names).
pub fn is_kanji(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x2FA1F | 0x3005 | 0x3006 | 0x30F6)
}

/// Hiragana or katakana (the prolonged sound mark too).
fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3041..=0x3096 | 0x309D..=0x309F | 0x30A1..=0x30FA | 0x30FC..=0x30FF)
}

/// Lyrics are Japanese when some line has kana in it: Chinese lyrics have kanji only, and
/// would get Japanese readings.
pub fn japanese<'a>(mut lines: impl Iterator<Item = &'a str>) -> bool {
    lines.any(|l| l.chars().any(is_kana))
}

/// Katakana as hiragana; everything else as it is.
fn hiragana(s: &str) -> String {
    s.chars().map(|c| if matches!(c as u32, 0x30A1..=0x30F6) { char::from_u32(c as u32 - 0x60).unwrap_or(c) } else { c }).collect()
}

fn segmenter() -> Option<&'static Segmenter> {
    static SEG: OnceLock<Option<Segmenter>> = OnceLock::new();
    SEG.get_or_init(|| match load_dictionary("embedded://ipadic") {
        Ok(d) => Some(Segmenter::new(Mode::Normal, d, None)),
        Err(e) => {
            log::warn!("furigana: no dictionary: {e}");
            None
        }
    })
    .as_ref()
}

/// The readings over `text`'s kanji, in order. None for text without kanji.
pub fn annotate(text: &str) -> Vec<Ruby> {
    if !text.chars().any(is_kanji) {
        return Vec::new();
    }
    let Some(seg) = segmenter() else { return Vec::new() };
    let Ok(mut tokens) = seg.segment(Cow::Borrowed(text)) else { return Vec::new() };
    let mut out = Vec::new();
    for t in tokens.iter_mut() {
        let surface = t.surface.to_string();
        if !surface.chars().any(is_kanji) {
            continue;
        }
        // Where the token starts, in characters.
        let at = text[..t.byte_start.min(text.len())].chars().count();
        // IPADIC: the reading is the 8th field ("*" for words it doesn't know).
        let Some(reading) = t.get_detail(7).filter(|r| *r != "*" && !r.is_empty()).map(hiragana) else { continue };
        for r in split(&surface, &reading) {
            out.push(Ruby { chars: r.chars.start + at..r.chars.end + at, reading: r.reading });
        }
    }
    out
}

/// A word's reading over its own kanji runs: the kana it's written with are found in the
/// reading and left without one. When they can't be lined up, the whole word from its
/// first kanji to its last gets the reading that's left after its kana at either end.
fn split(surface: &str, reading: &str) -> Vec<Ruby> {
    let chars: Vec<char> = surface.chars().collect();
    let read: Vec<char> = reading.chars().collect();
    // Runs of kanji and of everything else.
    let mut runs: Vec<(Range<usize>, bool)> = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        let k = is_kanji(c);
        match runs.last_mut() {
            Some((r, kk)) if *kk == k => r.end = i + 1,
            _ => runs.push((i..i + 1, k)),
        }
    }
    let mut spans = Vec::new();
    if fit(&chars, &read, &runs, 0, 0, &mut spans) {
        return runs
            .iter()
            .zip(spans)
            .filter(|((_, k), _)| *k)
            .map(|((r, _), s)| Ruby { chars: r.clone(), reading: read[s].iter().collect() })
            .filter(|r| r.reading != chars[r.chars.clone()].iter().collect::<String>())
            .collect();
    }
    let first = chars.iter().position(|&c| is_kanji(c)).unwrap_or(0);
    let last = chars.iter().rposition(|&c| is_kanji(c)).map_or(chars.len(), |i| i + 1);
    let (head, tail) = (first, chars.len() - last);
    if read.len() <= head + tail {
        return Vec::new();
    }
    vec![Ruby { chars: first..last, reading: read[head..read.len() - tail].iter().collect() }]
}

/// Lines up `runs` (from `run` on) with `read` (from `at` on): kana runs must be there as
/// written, each kanji run takes one reading character or more. `spans` gets each run's
/// part of the reading.
fn fit(chars: &[char], read: &[char], runs: &[(Range<usize>, bool)], run: usize, at: usize, spans: &mut Vec<Range<usize>>) -> bool {
    let Some((r, kanji)) = runs.get(run) else { return at == read.len() };
    if !kanji {
        let want: Vec<char> = hiragana(&chars[r.clone()].iter().collect::<String>()).chars().collect();
        if read.len() >= at + want.len() && read[at..at + want.len()] == want[..] {
            spans.push(at..at + want.len());
            if fit(chars, read, runs, run + 1, at + want.len(), spans) {
                return true;
            }
            spans.pop();
        }
        return false;
    }
    // At most what leaves the runs after it one character each.
    let rest = runs.len() - run - 1;
    for end in (at + 1)..=read.len().saturating_sub(rest) {
        spans.push(at..end);
        if fit(chars, read, runs, run + 1, end, spans) {
            return true;
        }
        spans.pop();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{Ruby, annotate, japanese, split};

    fn shown(text: &str, rubies: &[Ruby]) -> String {
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        for r in rubies {
            out.extend(&chars[i..r.chars.start]);
            out.extend(&chars[r.chars.clone()]);
            out.push_str(&format!("({})", r.reading));
            i = r.chars.end;
        }
        out.extend(&chars[i..]);
        out
    }

    #[test]
    fn kana_in_a_word_keep_no_reading() {
        assert_eq!(shown("夜明け", &split("夜明け", "よあけ")), "夜明(よあ)け");
        assert_eq!(shown("取り扱い", &split("取り扱い", "とりあつかい")), "取(と)り扱(あつか)い");
        assert_eq!(shown("お祭り", &split("お祭り", "おまつり")), "お祭(まつ)り");
    }

    #[test]
    fn readings_that_cant_be_lined_up_go_over_the_whole_word() {
        // The kana written don't appear in the reading.
        assert_eq!(shown("嘘つき", &split("嘘つき", "うそツキ")), "嘘(うそ)つき");
        assert_eq!(shown("一ヶ月", &split("一ヶ月", "いっかげつ")), "一ヶ月(いっかげつ)");
    }

    #[test]
    fn lines_get_readings_over_their_kanji_only() {
        let text = "今日は雨が降っている";
        assert_eq!(shown(text, &annotate(text)), "今日(きょう)は雨(あめ)が降(ふ)っている");
        assert!(annotate("ひらがなだけ").is_empty());
        assert!(annotate("Latin only").is_empty());
    }

    #[test]
    fn positions_count_characters_after_other_scripts() {
        let text = "Hey 空へ";
        assert_eq!(annotate(text), vec![Ruby { chars: 4..5, reading: "そら".into() }]);
    }

    #[test]
    fn only_lyrics_with_kana_count_as_japanese() {
        assert!(japanese(["我爱你", "空を見た"].into_iter()));
        assert!(!japanese(["我爱你", "月亮代表我的心"].into_iter()));
    }
}
