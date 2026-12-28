//! Japanese script helpers, Katakana-to-Hiragana conversion, and Hepburn / Kunrei Romaji.

use lyrics_types::RomajiStyle;

/// Returns `true` if `c` is a CJK Kanji character or Japanese iteration mark (`々`/`〆`/`ヶ`).
pub fn is_kanji_char(c: char) -> bool {
    matches!(
        c,
        '\u{4E00}'..='\u{9FFF}'
            | '\u{3400}'..='\u{4DBF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{3005}'
            | '\u{3006}'
            | '\u{30F6}'
    )
}

/// Returns `true` if `c` is Hiragana, Katakana, or the prolonged sound mark `ー`.
pub fn is_kana_char(c: char) -> bool {
    matches!(
        c,
        '\u{3041}'..='\u{3096}' | '\u{30A1}'..='\u{30FA}' | '\u{30FC}'
    )
}

/// Returns `true` if `text` contains at least one Kanji character.
pub fn contains_kanji(text: &str) -> bool {
    text.chars().any(is_kanji_char)
}

/// Converts standard Katakana characters (`ァ`..`ヶ`) into Hiragana, leaving other characters intact.
pub fn katakana_to_hiragana(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ('\u{30A1}'..='\u{30F6}').contains(&ch) {
            if let Some(hira) = char::from_u32(ch as u32 - 0x60) {
                out.push(hira);
                continue;
            }
        }
        out.push(ch);
    }
    out
}

/// Returns the spoken Hiragana reading and Romaji for Japanese grammatical particles (`助詞`)
/// whose pronunciation diverges from their literal kana spelling (`は`, `へ`, `を`).
pub fn particle_pronunciation(surface: &str) -> Option<(&'static str, &'static str)> {
    match surface {
        "は" => Some(("わ", "wa")),
        "へ" => Some(("え", "e")),
        "を" => Some(("お", "o")),
        _ => None,
    }
}

/// Converts Hiragana or Katakana text into Modified Hepburn or Kunrei-shiki Romaji.
///
/// Handles digraphs (`きゃ`, `しゃ`, `ちゃ`, `ふぁ`, etc.), geminate consonants via sokuon
/// (`っ`/`ッ`, including `c` before `ch` in Hepburn), syllabic nasal `ん` (`n'` before vowels/`y`),
/// and Katakana prolonged sound mark `ー`.
pub fn kana_to_romaji(input: &str, style: RomajiStyle) -> String {
    let hira = katakana_to_hiragana(input);
    let chars: Vec<char> = hira.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(len * 2);
    let mut i = 0usize;

    while i < len {
        let ch = chars[i];

        // Geminate consonant (sokuon `っ`).
        if ch == 'っ' {
            if let Some(next_romaji) = peek_next_kana_romaji(&chars, i + 1, style) {
                if style == RomajiStyle::Hepburn && next_romaji.starts_with("ch") {
                    out.push('t');
                } else if let Some(first) = next_romaji.chars().next() {
                    if first.is_ascii_alphabetic() && !is_vowel(first) {
                        out.push(first);
                    }
                }
            }
            i += 1;
            continue;
        }

        // Prolonged sound mark (`ー`): repeat preceding vowel for clear singing guidance.
        if ch == 'ー' {
            if let Some(last_vowel) = out.chars().last().filter(|&c| is_vowel(c)) {
                out.push(last_vowel);
            }
            i += 1;
            continue;
        }

        // Syllabic nasal (`ん`): insert apostrophe before vowels or `y` to avoid ambiguity (e.g. shin'ya).
        if ch == 'ん' {
            out.push('n');
            if let Some(next_romaji) = peek_next_kana_romaji(&chars, i + 1, style) {
                if next_romaji
                    .chars()
                    .next()
                    .is_some_and(|c| is_vowel(c) || c == 'y')
                {
                    out.push('\'');
                }
            }
            i += 1;
            continue;
        }

        // Try 2-character digraph first.
        if i + 1 < len {
            if let Some(di) = lookup_digraph(ch, chars[i + 1], style) {
                out.push_str(di);
                i += 2;
                continue;
            }
        }

        // Single kana lookup; non-kana characters pass through unchanged.
        if let Some(mono) = lookup_monograph(ch, style) {
            out.push_str(mono);
        } else {
            out.push(ch);
        }
        i += 1;
    }

    out
}

fn peek_next_kana_romaji(chars: &[char], idx: usize, style: RomajiStyle) -> Option<&'static str> {
    if idx >= chars.len() {
        return None;
    }
    if idx + 1 < chars.len() {
        if let Some(di) = lookup_digraph(chars[idx], chars[idx + 1], style) {
            return Some(di);
        }
    }
    lookup_monograph(chars[idx], style)
}

fn is_vowel(c: char) -> bool {
    matches!(c, 'a' | 'i' | 'u' | 'e' | 'o')
}

fn lookup_digraph(first: char, second: char, style: RomajiStyle) -> Option<&'static str> {
    let hepburn = style == RomajiStyle::Hepburn;
    match (first, second) {
        ('き', 'ゃ') => Some("kya"),
        ('き', 'ゅ') => Some("kyu"),
        ('き', 'ょ') => Some("kyo"),
        ('ぎ', 'ゃ') => Some("gya"),
        ('ぎ', 'ゅ') => Some("gyu"),
        ('ぎ', 'ょ') => Some("gyo"),
        ('し', 'ゃ') => Some(if hepburn { "sha" } else { "sya" }),
        ('し', 'ゅ') => Some(if hepburn { "shu" } else { "syu" }),
        ('し', 'ぇ') => Some(if hepburn { "she" } else { "sye" }),
        ('し', 'ょ') => Some(if hepburn { "sho" } else { "syo" }),
        ('じ', 'ゃ') => Some(if hepburn { "ja" } else { "zya" }),
        ('じ', 'ゅ') => Some(if hepburn { "ju" } else { "zyu" }),
        ('じ', 'ぇ') => Some(if hepburn { "je" } else { "zye" }),
        ('じ', 'ょ') => Some(if hepburn { "jo" } else { "zyo" }),
        ('ち', 'ゃ') => Some(if hepburn { "cha" } else { "tya" }),
        ('ち', 'ゅ') => Some(if hepburn { "chu" } else { "tyu" }),
        ('ち', 'ぇ') => Some(if hepburn { "che" } else { "tye" }),
        ('ち', 'ょ') => Some(if hepburn { "cho" } else { "tyo" }),
        ('ぢ', 'ゃ') => Some(if hepburn { "ja" } else { "dya" }),
        ('ぢ', 'ゅ') => Some(if hepburn { "ju" } else { "dyu" }),
        ('ぢ', 'ょ') => Some(if hepburn { "jo" } else { "dyo" }),
        ('に', 'ゃ') => Some("nya"),
        ('に', 'ゅ') => Some("nyu"),
        ('に', 'ょ') => Some("nyo"),
        ('ひ', 'ゃ') => Some("hya"),
        ('ひ', 'ゅ') => Some("hyu"),
        ('ひ', 'ょ') => Some("hyo"),
        ('び', 'ゃ') => Some("bya"),
        ('び', 'ゅ') => Some("byu"),
        ('び', 'ょ') => Some("byo"),
        ('ぴ', 'ゃ') => Some("pya"),
        ('ぴ', 'ゅ') => Some("pyu"),
        ('ぴ', 'ょ') => Some("pyo"),
        ('み', 'ゃ') => Some("mya"),
        ('み', 'ゅ') => Some("myu"),
        ('み', 'ょ') => Some("myo"),
        ('り', 'ゃ') => Some("rya"),
        ('り', 'ゅ') => Some("ryu"),
        ('り', 'ょ') => Some("ryo"),
        // Loanword / extended kana combinations common in J-Pop lyrics.
        ('ふ', 'ぁ') => Some("fa"),
        ('ふ', 'ぃ') => Some("fi"),
        ('ふ', 'ぇ') => Some("fe"),
        ('ふ', 'ぉ') => Some("fo"),
        ('て', 'ぃ') => Some("ti"),
        ('で', 'ぃ') => Some("di"),
        ('と', 'ぅ') => Some("tu"),
        ('ど', 'ぅ') => Some("du"),
        ('う', 'ぃ') => Some("wi"),
        ('う', 'ぇ') => Some("we"),
        ('う', 'ぉ') => Some("wo"),
        ('ゔ', 'ぁ') => Some("va"),
        ('ゔ', 'ぃ') => Some("vi"),
        ('ゔ', 'ぇ') => Some("ve"),
        ('ゔ', 'ぉ') => Some("vo"),
        ('つ', 'ぁ') => Some("tsa"),
        ('つ', 'ぃ') => Some("tsi"),
        ('つ', 'ぇ') => Some("tse"),
        ('つ', 'ぉ') => Some("tso"),
        _ => None,
    }
}

fn lookup_monograph(ch: char, style: RomajiStyle) -> Option<&'static str> {
    let hepburn = style == RomajiStyle::Hepburn;
    match ch {
        'あ' | 'ぁ' => Some("a"),
        'い' | 'ぃ' => Some("i"),
        'う' | 'ぅ' => Some("u"),
        'え' | 'ぇ' => Some("e"),
        'お' | 'ぉ' => Some("o"),
        'か' => Some("ka"),
        'き' => Some("ki"),
        'く' => Some("ku"),
        'け' => Some("ke"),
        'こ' => Some("ko"),
        'が' => Some("ga"),
        'ぎ' => Some("gi"),
        'ぐ' => Some("gu"),
        'げ' => Some("ge"),
        'ご' => Some("go"),
        'さ' => Some("sa"),
        'し' => Some(if hepburn { "shi" } else { "si" }),
        'す' => Some("su"),
        'せ' => Some("se"),
        'そ' => Some("so"),
        'ざ' => Some("za"),
        'じ' => Some(if hepburn { "ji" } else { "zi" }),
        'ず' => Some("zu"),
        'ぜ' => Some("ze"),
        'ぞ' => Some("zo"),
        'た' => Some("ta"),
        'ち' => Some(if hepburn { "chi" } else { "ti" }),
        'つ' => Some(if hepburn { "tsu" } else { "tu" }),
        'て' => Some("te"),
        'と' => Some("to"),
        'だ' => Some("da"),
        'ぢ' => Some(if hepburn { "ji" } else { "zi" }),
        'づ' => Some("zu"),
        'で' => Some("de"),
        'ど' => Some("do"),
        'な' => Some("na"),
        'に' => Some("ni"),
        'ぬ' => Some("nu"),
        'ね' => Some("ne"),
        'の' => Some("no"),
        'は' => Some("ha"),
        'ひ' => Some("hi"),
        'ふ' => Some(if hepburn { "fu" } else { "hu" }),
        'へ' => Some("he"),
        'ほ' => Some("ho"),
        'ば' => Some("ba"),
        'び' => Some("bi"),
        'ぶ' => Some("bu"),
        'べ' => Some("be"),
        'ぼ' => Some("bo"),
        'ぱ' => Some("pa"),
        'ぴ' => Some("pi"),
        'ぷ' => Some("pu"),
        'ぺ' => Some("pe"),
        'ぽ' => Some("po"),
        'ま' => Some("ma"),
        'み' => Some("mi"),
        'む' => Some("mu"),
        'め' => Some("me"),
        'も' => Some("mo"),
        'や' | 'ゃ' => Some("ya"),
        'ゆ' | 'ゅ' => Some("yu"),
        'よ' | 'ょ' => Some("yo"),
        'ら' => Some("ra"),
        'り' => Some("ri"),
        'る' => Some("ru"),
        'れ' => Some("re"),
        'ろ' => Some("ro"),
        'わ' | 'ゎ' => Some("wa"),
        'ゐ' => Some("i"),
        'ゑ' => Some("e"),
        'を' => Some("o"),
        'ゔ' => Some("vu"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_katakana_sokuon_digraphs_nasals_and_long_vowels() {
        assert_eq!(kana_to_romaji("しゃしん", RomajiStyle::Hepburn), "shashin");
        assert_eq!(kana_to_romaji("しゃしん", RomajiStyle::Kunrei), "syasin");
        assert_eq!(kana_to_romaji("きって", RomajiStyle::Hepburn), "kitte");
        assert_eq!(kana_to_romaji("まっちゃ", RomajiStyle::Hepburn), "matcha");
        assert_eq!(kana_to_romaji("しんや", RomajiStyle::Hepburn), "shin'ya");
        assert_eq!(
            kana_to_romaji("ストーリー", RomajiStyle::Hepburn),
            "sutoorii"
        );
        assert_eq!(kana_to_romaji("パーティー", RomajiStyle::Hepburn), "paatii");
    }
}
