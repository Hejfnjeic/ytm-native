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

/// Older forms of kanji (and variants) as the dictionary has them, one for one, so
/// positions in the text stay as they are: lyrics often write 遙 for 遥, 櫻 for 桜.
const VARIANTS: &[(char, char)] = &[
    ('遙', '遥'), ('櫻', '桜'), ('戀', '恋'), ('國', '国'), ('學', '学'), ('氣', '気'), ('聲', '声'), ('體', '体'),
    ('與', '与'), ('來', '来'), ('圓', '円'), ('實', '実'), ('壽', '寿'), ('澤', '沢'), ('廣', '広'), ('龍', '竜'),
    ('眞', '真'), ('黑', '黒'), ('會', '会'), ('繪', '絵'), ('變', '変'), ('爲', '為'), ('傳', '伝'), ('戰', '戦'),
    ('歸', '帰'), ('鐵', '鉄'), ('驛', '駅'), ('樂', '楽'), ('燈', '灯'), ('舊', '旧'), ('發', '発'), ('萬', '万'),
    ('獨', '独'), ('讀', '読'), ('靈', '霊'), ('嶋', '島'), ('曉', '暁'), ('惠', '恵'), ('盡', '尽'), ('螢', '蛍'),
    ('鬪', '闘'), ('劍', '剣'), ('步', '歩'), ('淚', '涙'), ('團', '団'), ('邊', '辺'), ('邉', '辺'), ('髙', '高'),
    ('﨑', '崎'), ('德', '徳'), ('稻', '稲'), ('卷', '巻'), ('觸', '触'), ('雙', '双'), ('滿', '満'), ('聽', '聴'),
];

/// Words songs read more than one way, and words the dictionary splits apart (一人 as
/// いち + にん). Which one a line sings is told by its romanization when the lyrics have
/// one; without, the first is shown: the one songs use most.
const SUNG: &[(&str, &[&str])] = &[
    ("身体", &["からだ", "しんたい"]),
    ("一人", &["ひとり"]),
    ("二人", &["ふたり"]),
    ("運命", &["うんめい", "さだめ"]),
    ("宿命", &["しゅくめい", "さだめ"]),
    ("宇宙", &["うちゅう", "そら"]),
    ("天空", &["てんくう", "そら"]),
    ("未来", &["みらい", "あした", "あす"]),
    ("明日", &["あした", "あす"]),
    ("本気", &["ほんき", "まじ"]),
    ("本当", &["ほんとう", "ほんと"]),
    ("真実", &["しんじつ", "ほんとう", "ほんと"]),
    ("現実", &["げんじつ", "りある"]),
    ("永遠", &["えいえん", "とわ"]),
    ("永久", &["えいきゅう", "とわ", "とこしえ"]),
    ("地球", &["ちきゅう", "ほし"]),
    ("惑星", &["わくせい", "ほし"]),
    ("理由", &["りゆう", "わけ"]),
    ("意味", &["いみ", "わけ"]),
    ("瞬間", &["しゅんかん", "とき"]),
    ("時間", &["じかん", "とき"]),
    ("時代", &["じだい", "とき"]),
    ("季節", &["きせつ", "とき"]),
    ("刹那", &["せつな", "とき"]),
    ("故郷", &["こきょう", "ふるさと"]),
    ("他人", &["たにん", "ひと"]),
    ("恋人", &["こいびと", "ひと"]),
    ("強敵", &["きょうてき", "とも"]),
    ("仲間", &["なかま", "とも"]),
    ("親友", &["しんゆう", "とも"]),
    ("今日", &["きょう", "こんにち"]),
];

/// Hiragana in Hepburn romaji, long vowels and doubled letters folded as `fold` does.
fn romaji(kana: &str) -> String {
    const PAIRS: &[(&str, &str)] = &[
        ("きゃ", "kya"), ("きゅ", "kyu"), ("きょ", "kyo"), ("しゃ", "sha"), ("しゅ", "shu"), ("しょ", "sho"), ("ちゃ", "cha"), ("ちゅ", "chu"),
        ("ちょ", "cho"), ("にゃ", "nya"), ("にゅ", "nyu"), ("にょ", "nyo"), ("ひゃ", "hya"), ("ひゅ", "hyu"), ("ひょ", "hyo"), ("みゃ", "mya"),
        ("みゅ", "myu"), ("みょ", "myo"), ("りゃ", "rya"), ("りゅ", "ryu"), ("りょ", "ryo"), ("ぎゃ", "gya"), ("ぎゅ", "gyu"), ("ぎょ", "gyo"),
        ("じゃ", "ja"), ("じゅ", "ju"), ("じょ", "jo"), ("びゃ", "bya"), ("びゅ", "byu"), ("びょ", "byo"), ("ぴゃ", "pya"), ("ぴゅ", "pyu"), ("ぴょ", "pyo"),
    ];
    const ONE: &[(char, &str)] = &[
        ('あ', "a"), ('い', "i"), ('う', "u"), ('え', "e"), ('お', "o"), ('か', "ka"), ('き', "ki"), ('く', "ku"), ('け', "ke"), ('こ', "ko"),
        ('さ', "sa"), ('し', "shi"), ('す', "su"), ('せ', "se"), ('そ', "so"), ('た', "ta"), ('ち', "chi"), ('つ', "tsu"), ('て', "te"), ('と', "to"),
        ('な', "na"), ('に', "ni"), ('ぬ', "nu"), ('ね', "ne"), ('の', "no"), ('は', "ha"), ('ひ', "hi"), ('ふ', "fu"), ('へ', "he"), ('ほ', "ho"),
        ('ま', "ma"), ('み', "mi"), ('む', "mu"), ('め', "me"), ('も', "mo"), ('や', "ya"), ('ゆ', "yu"), ('よ', "yo"), ('ら', "ra"), ('り', "ri"),
        ('る', "ru"), ('れ', "re"), ('ろ', "ro"), ('わ', "wa"), ('を', "o"), ('ん', "n"), ('が', "ga"), ('ぎ', "gi"), ('ぐ', "gu"), ('げ', "ge"),
        ('ご', "go"), ('ざ', "za"), ('じ', "ji"), ('ず', "zu"), ('ぜ', "ze"), ('ぞ', "zo"), ('だ', "da"), ('ぢ', "ji"), ('づ', "zu"), ('で', "de"),
        ('ど', "do"), ('ば', "ba"), ('び', "bi"), ('ぶ', "bu"), ('べ', "be"), ('ぼ', "bo"), ('ぱ', "pa"), ('ぴ', "pi"), ('ぷ', "pu"), ('ぺ', "pe"), ('ぽ', "po"),
    ];
    let chars: Vec<char> = kana.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let two: String = chars[i..(i + 2).min(chars.len())].iter().collect();
        if let Some((_, r)) = PAIRS.iter().find(|(k, _)| *k == two) {
            out.push_str(r);
            i += 2;
        } else if let Some((_, r)) = ONE.iter().find(|(k, _)| *k == chars[i]) {
            out.push_str(r);
            i += 1;
        } else {
            // っ and ー: doubled letters and long vowels are folded away anyway.
            i += 1;
        }
    }
    fold(&out)
}

/// Romaji compared loosely: letters only, long vowels (ō, ou, oo) and doubled letters as one.
fn fold(roman: &str) -> String {
    let plain: String = roman
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'ā' | 'â' => 'a',
            'ī' | 'î' => 'i',
            'ū' | 'û' => 'u',
            'ē' | 'ê' => 'e',
            'ō' | 'ô' => 'o',
            c => c,
        })
        .filter(char::is_ascii_lowercase)
        .collect();
    let plain = plain.replace("ou", "o").replace("ei", "e");
    let mut out = String::new();
    for c in plain.chars() {
        if !out.ends_with(c) {
            out.push(c);
        }
    }
    out
}

/// The readings over `text`'s kanji, in order. None for text without kanji. `roman`: the
/// line's romanization, when the lyrics have one, to pick between readings in `SUNG`.
pub fn annotate(text: &str, roman: Option<&str>) -> Vec<Ruby> {
    if !text.chars().any(is_kanji) {
        return Vec::new();
    }
    let text: String = text.chars().map(|c| VARIANTS.iter().find(|(old, _)| *old == c).map_or(c, |v| v.1)).collect();
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<Ruby> = Vec::new();
    // The romanization's words, folded; a reading counts when a word, or a word with the
    // next one (particles can be written apart or not), starts with it.
    let words: Vec<String> = roman.map(|r| r.split(|c: char| c.is_whitespace() || c == '-' || c == '\'').map(fold).filter(|w| !w.is_empty()).collect()).unwrap_or_default();
    let sung = |k: &str| {
        let k = romaji(k);
        (0..words.len()).any(|i| words[i].starts_with(&k) || words.get(i + 1).is_some_and(|n| format!("{}{n}", words[i]).starts_with(&k) && k.len() > words[i].len()))
    };
    let roman = (!words.is_empty()).then_some(());
    for (word, readings) in SUNG {
        // Longest first: あした before あす.
        let mut by_length: Vec<&&str> = readings.iter().collect();
        by_length.sort_by_key(|k| std::cmp::Reverse(k.chars().count()));
        let reading = roman.and_then(|_| by_length.into_iter().find(|k| sung(k))).unwrap_or(&readings[0]);
        let w: Vec<char> = word.chars().collect();
        let mut i = 0;
        while i + w.len() <= chars.len() {
            if chars[i..i + w.len()] == w[..] && !out.iter().any(|o| o.chars.start < i + w.len() && i < o.chars.end) {
                out.push(Ruby { chars: i..i + w.len(), reading: (*reading).to_owned() });
                log::debug!("furigana: {word} read {reading} (romanization: {})", roman.is_some());
                i += w.len();
            } else {
                i += 1;
            }
        }
    }
    let Some(seg) = segmenter() else { return Vec::new() };
    let Ok(mut tokens) = seg.segment(Cow::Borrowed(text.as_str())) else { return Vec::new() };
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
            let chars = r.chars.start + at..r.chars.end + at;
            if !out.iter().any(|o| o.chars.start < chars.end && chars.start < o.chars.end) {
                out.push(Ruby { chars, reading: r.reading });
            }
        }
    }
    out.sort_by_key(|r| r.chars.start);
    out
}

/// Readings the lyrics give themselves, in brackets after the kanji: 永久（とわ）. Returns
/// the characters to leave out (the brackets and what's in them) and those readings, at
/// their kanji's places in the text without them.
pub fn given(text: &str) -> (Vec<Range<usize>>, Vec<Ruby>) {
    let chars: Vec<char> = text.chars().collect();
    let (mut cut, mut rubies) = (Vec::new(), Vec::new());
    let mut removed = 0;
    let mut i = 0;
    while i < chars.len() {
        let open = chars[i] == '（' || chars[i] == '(';
        let kanji_before = i > 0 && is_kanji(chars[i - 1]);
        if open && kanji_before {
            let close = chars[i + 1..].iter().position(|&c| c == '）' || c == ')').map(|p| i + 1 + p);
            if let Some(end) = close.filter(|&e| e > i + 1 && chars[i + 1..e].iter().all(|&c| is_kana(c))) {
                let mut start = i;
                while start > 0 && is_kanji(chars[start - 1]) {
                    start -= 1;
                }
                rubies.push(Ruby { chars: start - removed..i - removed, reading: chars[i + 1..end].iter().collect() });
                cut.push(i..end + 1);
                removed += end + 1 - i;
                i = end + 1;
                continue;
            }
        }
        i += 1;
    }
    (cut, rubies)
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
    use super::{Ruby, annotate, given, japanese, split};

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
        assert_eq!(shown(text, &annotate(text, None)), "今日(きょう)は雨(あめ)が降(ふ)っている");
        assert!(annotate("ひらがなだけ", None).is_empty());
        assert!(annotate("Latin only", None).is_empty());
    }

    #[test]
    fn positions_count_characters_after_other_scripts() {
        let text = "Hey 空へ";
        assert_eq!(annotate(text, None), vec![Ruby { chars: 4..5, reading: "そら".into() }]);
    }

    #[test]
    fn only_lyrics_with_kana_count_as_japanese() {
        assert!(japanese(["我爱你", "空を見た"].into_iter()));
        assert!(!japanese(["我爱你", "月亮代表我的心"].into_iter()));
    }

    #[test]
    fn songs_own_readings_and_old_kanji_forms() {
        let text = "私の身体";
        assert_eq!(shown(text, &annotate(text, Some("watashi no karada"))), "私(わたし)の身体(からだ)");
        let text = "一人で";
        assert_eq!(shown(text, &annotate(text, None)), "一人(ひとり)で");
        let text = "遙かな";
        assert_eq!(shown(text, &annotate(text, None)), "遙(はる)かな");
    }

    #[test]
    fn the_lines_romanization_picks_the_reading() {
        let text = "この身体";
        assert_eq!(shown(text, &annotate(text, None)), "この身体(からだ)");
        assert_eq!(shown(text, &annotate(text, Some("kono karada"))), "この身体(からだ)");
        assert_eq!(shown(text, &annotate(text, Some("Kono shintai"))), "この身体(しんたい)");
        let text = "運命の人";
        assert_eq!(shown(text, &annotate(text, Some("sadame no hito"))), "運命(さだめ)の人(ひと)");
        assert_eq!(shown(text, &annotate(text, Some("unmei no hito"))), "運命(うんめい)の人(ひと)");
        // Only whole words count: "asu" in "kasuka" isn't 明日.
        let text = "未来へ";
        assert_eq!(shown(text, &annotate(text, Some("kasuka na ashita e"))), "未来(あした)へ");
        assert_eq!(shown(text, &annotate(text, Some("kasuka e"))), "未来(みらい)へ");
        assert_eq!(shown(text, &annotate(text, Some("asu e"))), "未来(あす)へ");
        let text = "永遠に";
        assert_eq!(shown(text, &annotate(text, Some("towa ni"))), "永遠(とわ)に");
    }

    #[test]
    fn readings_in_brackets_are_taken_and_left_out() {
        let (cut, r) = given("は永久（とわ）へと汚(けが)れる");
        assert_eq!(cut, vec![3..7, 10..14]);
        assert_eq!(r, vec![Ruby { chars: 1..3, reading: "とわ".into() }, Ruby { chars: 5..6, reading: "けが".into() }]);
        // Brackets that aren't a reading stay.
        assert!(given("君（Remix）").0.is_empty());
        assert!(given("（とわ）").0.is_empty());
    }
}
