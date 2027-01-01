//! Spells out digits. Kokoro's lexicon has no digits and silently drops them.

const ZH_DIGITS: [char; 10] = ['零', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
/// Words that turn a lone 2 into 两 instead of 二.
const MEASURES: &str = "个杯本只点位次天件张家块瓶碗口种条岁周支双辆台份";

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    Zh,
    En,
}

pub fn is_han(c: char) -> bool {
    matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' | '\u{3007}' | '\u{20000}'..='\u{323af}')
}

/// Replace every number in `text` with words in the language around it.
pub fn spell_out(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let currency = match chars[i] {
            '$' | '¥' | '￥' | '€' if chars.get(i + 1).is_some_and(char::is_ascii_digit) => {
                i += 1;
                Some(chars[i - 1])
            }
            _ => None,
        };
        if !chars[i].is_ascii_digit() {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        let lang = language_at(&chars, start);
        let mut whole = String::new();
        while i < chars.len() {
            if chars[i].is_ascii_digit() {
                whole.push(chars[i]);
            } else if !(chars[i] == ',' && groups_thousands(&chars, start, i)) {
                break;
            }
            i += 1;
        }
        let mut words = None;
        if chars.get(i) == Some(&':') && whole.len() <= 2 {
            let minutes: String = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
            if minutes.len() == 2 {
                i += 3;
                words = Some(clock(&whole, &minutes, lang));
            }
        }
        let mut words = words.unwrap_or_else(|| {
            let mut fraction = String::new();
            if chars.get(i) == Some(&'.') {
                fraction = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).collect();
                if !fraction.is_empty() {
                    i += 1 + fraction.len();
                }
            }
            number(&whole, &fraction, chars.get(i).copied(), lang)
        });
        if chars.get(i) == Some(&'%') {
            i += 1;
            words = match lang {
                Lang::Zh => format!("百分之{words}"),
                Lang::En => format!("{words} percent"),
            };
        }
        if let Some(symbol) = currency {
            let unit = match (symbol, lang) {
                ('$', Lang::Zh) => "美元",
                ('€', Lang::Zh) => "欧元",
                (_, Lang::Zh) => "块",
                ('$', Lang::En) => " dollars",
                ('€', Lang::En) => " euros",
                (_, Lang::En) => " yuan",
            };
            words.push_str(unit);
        }
        if lang == Lang::En {
            if out.ends_with(|c: char| c.is_alphanumeric()) {
                out.push(' ');
            }
            out.push_str(&words);
            if chars.get(i).is_some_and(|c| c.is_alphanumeric()) {
                out.push(' ');
            }
        } else {
            out.push_str(&words);
        }
    }
    out
}

fn groups_thousands(chars: &[char], start: usize, comma: usize) -> bool {
    let after = chars[comma + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
    let before = chars[start..comma].iter().rev().take_while(|c| c.is_ascii_digit()).count();
    after == 3 && (1..=3).contains(&before)
}

/// The closest letter before the number decides, then the closest one after it.
fn language_at(chars: &[char], at: usize) -> Lang {
    let letter = |c: &&char| c.is_alphabetic();
    let near = chars[..at].iter().rev().find(letter).or_else(|| chars[at..].iter().find(letter));
    match near {
        Some(&c) if !is_han(c) => Lang::En,
        _ => Lang::Zh,
    }
}

fn clock(hours: &str, minutes: &str, lang: Lang) -> String {
    let (h, m): (u64, u64) = (hours.parse().unwrap_or(0), minutes.parse().unwrap_or(0));
    match lang {
        Lang::Zh => {
            let h = if h == 2 { "两".into() } else { zh_int(h) };
            match m {
                0 => format!("{h}点"),
                30 => format!("{h}点半"),
                1..=9 => format!("{h}点零{}分", zh_int(m)),
                _ => format!("{h}点{}分", zh_int(m)),
            }
        }
        Lang::En => match m {
            0 => format!("{} o'clock", en_int(h)),
            1..=9 => format!("{} oh {}", en_int(h), en_int(m)),
            _ => format!("{} {}", en_int(h), en_int(m)),
        },
    }
}

fn number(whole: &str, fraction: &str, next: Option<char>, lang: Lang) -> String {
    let value: Option<u64> = whole.parse().ok();
    // Phone numbers, codes and anything starting with 0 are read digit by digit.
    let as_code = fraction.is_empty() && (whole.len() > 9 || (whole.len() > 1 && whole.starts_with('0')));
    let value = match value {
        Some(v) if !as_code => v,
        _ => return digits(whole, lang),
    };
    let mut words = match lang {
        Lang::Zh if fraction.is_empty() && whole.len() == 4 && next == Some('年') => digits(whole, lang),
        Lang::Zh if fraction.is_empty() && value == 2 && next.is_some_and(|c| MEASURES.contains(c)) => "两".into(),
        Lang::Zh => zh_int(value),
        Lang::En if fraction.is_empty() && whole.len() == 4 && (1900..2100).contains(&value) => en_year(value),
        Lang::En => en_int(value),
    };
    if !fraction.is_empty() {
        words.push_str(if lang == Lang::Zh { "点" } else { " point " });
        words.push_str(&digits(fraction, lang));
    }
    words
}

fn digits(s: &str, lang: Lang) -> String {
    let values = s.bytes().map(|b| usize::from(b - b'0'));
    match lang {
        Lang::Zh => values.map(|d| ZH_DIGITS[d]).collect(),
        Lang::En => values.map(|d| en_int(d as u64)).collect::<Vec<_>>().join(" "),
    }
}

fn zh_int(n: u64) -> String {
    if n == 0 {
        return "零".into();
    }
    let mut out = String::new();
    let mut gap = false;
    for (unit, name) in [(100_000_000, "亿"), (10_000, "万"), (1, "")] {
        let part = n / unit % if unit == 100_000_000 { u64::MAX } else { 10_000 };
        if part == 0 {
            gap = !out.is_empty();
            continue;
        }
        if !out.is_empty() && (gap || part < 1000) {
            out.push('零');
        }
        gap = false;
        out.push_str(&zh_below_10k(part, out.is_empty()));
        out.push_str(name);
    }
    out
}

fn zh_below_10k(n: u64, leading: bool) -> String {
    if n >= 10_000 {
        return zh_int(n);
    }
    let mut out = String::new();
    let mut zero = false;
    for (unit, name) in [(1000, "千"), (100, "百"), (10, "十"), (1, "")] {
        let d = (n / unit % 10) as usize;
        if d == 0 {
            zero = !out.is_empty();
            continue;
        }
        if zero {
            out.push('零');
            zero = false;
        }
        // 10-19 read 十, not 一十, at the start of a number.
        if !(d == 1 && unit == 10 && out.is_empty() && leading) {
            out.push(ZH_DIGITS[d]);
        }
        out.push_str(name);
    }
    out
}

fn en_int(n: u64) -> String {
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    match n {
        0..=19 => SMALL[n as usize].into(),
        20..=99 if n.is_multiple_of(10) => TENS[(n / 10) as usize].into(),
        20..=99 => format!("{} {}", TENS[(n / 10) as usize], SMALL[(n % 10) as usize]),
        _ => {
            let (unit, name) = match n {
                100..=999 => (100, "hundred"),
                1_000..=999_999 => (1_000, "thousand"),
                1_000_000..=999_999_999 => (1_000_000, "million"),
                _ => (1_000_000_000, "billion"),
            };
            let head = format!("{} {name}", en_int(n / unit));
            if n.is_multiple_of(unit) { head } else { format!("{head} {}", en_int(n % unit)) }
        }
    }
}

fn en_year(n: u64) -> String {
    match (n / 100, n % 100) {
        (20, rest @ 0..=9) => en_int(2000 + rest),
        (century, 0) => format!("{} hundred", en_int(century)),
        (century, rest @ 1..=9) => format!("{} oh {}", en_int(century), en_int(rest)),
        (century, rest) => format!("{} {}", en_int(century), en_int(rest)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chinese() {
        for (input, want) in [
            ("我有2个苹果", "我有两个苹果"),
            ("一共12块", "一共十二块"),
            ("2024年5月1日", "二零二四年五月一日"),
            ("下午3:30见", "下午三点半见"),
            ("2:05", "两点零五分"),
            ("打八折是80.5%", "打八折是百分之八十点五"),
            ("10086000", "一千零八万六千"),
            ("100203", "十万零二百零三"),
            ("110个", "一百一十个"),
            ("1,000个", "一千个"),
            ("电话13800138000", "电话一三八零零一三八零零零"),
            ("要¥25", "要二十五块"),
        ] {
            assert_eq!(spell_out(input), want, "{input}");
        }
    }

    #[test]
    fn english() {
        for (input, want) in [
            ("I have 21 cats", "I have twenty one cats"),
            ("Born in 1998.", "Born in nineteen ninety eight."),
            ("It costs $1,250.", "It costs one thousand two hundred fifty dollars."),
            ("Up 3.5% today", "Up three point five percent today"),
            ("Meet at 7:30", "Meet at seven thirty"),
            ("iPhone15 很贵", "iPhone fifteen 很贵"),
            ("Room 007", "Room zero zero seven"),
        ] {
            assert_eq!(spell_out(input), want, "{input}");
        }
    }
}
