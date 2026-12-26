//! Numbering systems from CSS Counter Styles Level 3, sections 6 and 7.
use super::{Algorithm, Definition, chars};

pub(super) fn builtin(name: &str) -> Option<Definition> {
    let name = match name {
        "japanese" => "japanese-informal",
        "korean-hangul" => "korean-hangul-formal",
        "korean-hanja" => "korean-hanja-informal",
        "simp-chinese" => "simp-chinese-informal",
        "trad-chinese" => "trad-chinese-informal",
        other => other,
    };
    let zero = match name {
        "arabic-indic" => '٠',
        "bengali" => '০',
        "cambodian" | "khmer" => '០',
        "devanagari" => '०',
        "gujarati" => '૦',
        "gurmukhi" => '੦',
        "kannada" => '೦',
        "lao" => '໐',
        "malayalam" => '൦',
        "mongolian" => '᠐',
        "myanmar" => '၀',
        "oriya" => '୦',
        "persian" => '۰',
        "tamil" => '௦',
        "telugu" => '౦',
        "thai" => '๐',
        "tibetan" => '༠',
        _ => '0',
    };
    let mut rule = Definition::new(Algorithm::Numeric);
    if zero != '0' {
        rule.digits = (0..10)
            .map(|i| char::from_u32(zero as u32 + i).unwrap().to_string())
            .collect();
        return Some(rule);
    }
    let letters = match name {
        "lower-latin" | "lower-alpha" => "abcdefghijklmnopqrstuvwxyz",
        "upper-latin" | "upper-alpha" => "ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "lower-greek" => "αβγδεζηθικλμνξοπρστυφχψω",
        "hiragana" | "katakana" => {
            "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわゐゑをん"
        }
        "hiragana-iroha" | "katakana-iroha" => {
            "いろはにほへとちりぬるをわかよたれそつねならむうゐのおくやまけふこえてあさきゆめみしゑひもせす"
        }
        _ => "",
    };
    if !letters.is_empty() {
        rule.algorithm = Algorithm::Alphabetic;
        rule.digits = if name.starts_with("katakana") {
            letters
                .chars()
                .map(|c| char::from_u32(c as u32 + 0x60).unwrap().to_string())
                .collect()
        } else {
            chars(letters)
        };
        if name.starts_with("katakana") || name.starts_with("hiragana") {
            rule.suffix = "、".into();
        }
        return Some(rule);
    }
    match name {
        "disc" | "square" | "circle" | "disclosure-open" | "disclosure-closed" => {
            rule.algorithm = Algorithm::Cyclic;
            rule.suffix = " ".into();
            rule.digits = chars(match name {
                "disc" => "•",
                "square" => "▪",
                "circle" => "◦",
                "disclosure-open" => "▾",
                _ => "▸",
            });
        }
        "lower-roman" | "upper-roman" => {
            rule.algorithm = Algorithm::Additive;
            rule.ranges.push((1, 3999));
            rule.terms = [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ]
            .into_iter()
            .map(|(w, d)| {
                (
                    w,
                    if name == "lower-roman" {
                        d.to_ascii_lowercase()
                    } else {
                        d.to_owned()
                    },
                )
            })
            .collect();
        }
        "georgian" | "armenian" | "upper-armenian" | "lower-armenian" => {
            rule.algorithm = Algorithm::Additive;
            let georgian = name == "georgian";
            let symbols = if georgian {
                "აბგდევზჱთიკლმნჲოპჟრსტჳფქღყშჩცძწჭხჴჯჰჵ"
            } else {
                "ԱԲԳԴԵԶԷԸԹԺԻԼԽԾԿՀՁՂՃՄՅՆՇՈՉՊՋՌՍՎՏՐՑՒՓՔ"
            };
            rule.ranges.push((1, if georgian { 19999 } else { 9999 }));
            for (i, ch) in symbols.chars().enumerate() {
                let i = i as u32;
                let weight = (1 + i % 9) * 10u32.pow(i / 9);
                let digit = if name == "lower-armenian" {
                    ch.to_lowercase().to_string()
                } else {
                    ch.to_string()
                };
                rule.terms.push((weight, digit));
            }
            rule.terms.reverse();
        }
        "hebrew" => {
            rule.algorithm = Algorithm::Additive;
            rule.ranges.push((1, 10999));
            for (i, ch) in "אבגדהוזחטי".chars().enumerate() {
                rule.terms.push((1000 * (i as u32 + 1), format!("{ch}׳")));
            }
            for (i, ch) in "אבגדהוזחטיכלמנסעפצקרשת".chars().enumerate() {
                let i = i as u32;
                rule.terms
                    .push(((1 + i % 9) * 10u32.pow(i / 9), ch.to_string()));
            }
            for (i, s) in ["טו", "טז", "יז", "יח", "יט"].into_iter().enumerate() {
                rule.terms.push((15 + i as u32, s.to_owned()));
            }
            rule.terms.sort_by_key(|(w, _)| std::cmp::Reverse(*w));
        }
        "nko-ordinal" => {
            rule.algorithm = Algorithm::NkoOrdinal;
            rule.suffix = " - ".into();
        }
        "ethiopic-numeric" => {
            rule.algorithm = Algorithm::Ethiopic;
            rule.suffix = "/ ".into();
        }
        "cjk-decimal" => {
            rule.digits = chars("〇一二三四五六七八九");
            rule.ranges.push((0, i32::MAX));
            rule.suffix = "、".into();
        }
        "cjk-heavenly-stem" | "cjk-earthly-branch" => {
            rule.algorithm = Algorithm::Fixed(1);
            rule.suffix = "、".into();
            rule.digits = chars(if name == "cjk-heavenly-stem" {
                "甲乙丙丁戊己庚辛壬癸"
            } else {
                "子丑寅卯辰巳午未申酉戌亥"
            });
        }
        "japanese-informal"
        | "japanese-formal"
        | "korean-hangul-formal"
        | "korean-hanja-formal"
        | "korean-hanja-informal"
        | "simp-chinese-informal"
        | "simp-chinese-formal"
        | "trad-chinese-formal"
        | "trad-chinese-informal"
        | "cjk-ideographic" => {
            // The first ten scalars are the digit forms. The remaining
            // three are the factors for tens, hundreds and thousands.
            let code = match name {
                "japanese-informal" => "〇一二三四五六七八九十百千",
                "japanese-formal" => "零壱弐参四伍六七八九拾百阡",
                "korean-hangul-formal" => "영일이삼사오육칠팔구십백천",
                "korean-hanja-informal" => "零一二三四五六七八九十百千",
                "korean-hanja-formal" => "零壹貳參四五六七八九拾百仟",
                "trad-chinese-formal" => "零壹貳參肆伍陸柒捌玖拾佰仟",
                "simp-chinese-formal" => "零壹贰叁肆伍陆柒捌玖拾佰仟",
                _ => "零一二三四五六七八九十百千",
            };
            rule.algorithm = Algorithm::EastAsian(
                code,
                name.contains("chinese") || name == "cjk-ideographic",
                name.ends_with("informal") || name == "cjk-ideographic",
            );
            rule.ranges.push((-9999, 9999));
            rule.suffix = if name.starts_with("korean") {
                ", "
            } else {
                "、"
            }
            .into();
            rule.negative.0 = if name.starts_with("korean") {
                "마이너스 "
            } else if name.starts_with("japanese") {
                "マイナス"
            } else if name.starts_with("simp") {
                "负"
            } else {
                "負"
            }
            .into();
            rule.fallback = "cjk-decimal".into();
        }
        "decimal-leading-zero" => {
            rule.pad = (2, "0".into());
            rule.digits = chars("0123456789");
        }
        "decimal" => rule.digits = chars("0123456789"),
        _ => return None,
    }
    Some(rule)
}

pub(super) fn east_asian(code: &str, n: u32, chinese: bool, informal: bool) -> Option<String> {
    if n > 9999 {
        return None;
    }
    let alphabet: Vec<_> = code.chars().collect();
    if n == 0 {
        return Some(alphabet[0].to_string());
    }
    let mut result = String::new();
    let mut zero = false;
    for power in (0..=3).rev() {
        let value = (n / 10u32.pow(power) % 10) as usize;
        if value == 0 {
            if !result.is_empty() {
                zero = true;
            }
            continue;
        }
        if chinese && zero {
            result.push(alphabet[0]);
        }
        zero = false;
        let implicit_one =
            informal && value == 1 && power > 0 && (!chinese || (power == 1 && n < 20));
        if !implicit_one {
            result.push(alphabet[value]);
        }
        if power > 0 {
            result.push(alphabet[9 + power as usize]);
        }
    }
    Some(result)
}

pub(super) fn ethiopic(n: u32) -> Option<String> {
    if n == 0 {
        return None;
    }
    if n == 1 {
        return Some("፩".into());
    }
    let last = n.ilog10() / 2;
    let mut result = String::new();
    for i in (0..=last).rev() {
        let v = n / 100u32.pow(i) % 100;
        if v != 1 || (i != last && i % 2 == 0) {
            if v >= 10 {
                result.push(char::from_u32(0x1371 + v / 10)?);
            }
            if v % 10 != 0 {
                result.push(char::from_u32(0x1368 + v % 10)?);
            }
        }
        if i % 2 == 1 && v != 0 {
            result.push('፻');
        }
        if i % 2 == 0 && i != 0 {
            result.push('፼');
        }
    }
    Some(result)
}
