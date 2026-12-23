//! What a rewrite must not change, however freely it may reword: the value of every
//! number, how often something is denied, and names. Shared by every check of a model's
//! answer. A doubtful case counts as changed: the user then gets the light tidy-up.

use crate::rewrite::{is_number_like, Rejected, FILLERS};

/// Lower-case words without punctuation or hesitations.
pub(crate) fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace('’', "'")
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\''))
        .filter(|w| !w.is_empty() && !FILLERS.contains(w))
        .map(str::to_owned)
        .collect()
}

/// The first fact of `original` that `answer` changed, if any.
pub(crate) fn changed(original: &str, answer: &str) -> Option<Rejected> {
    changed_value(original, answer)
        .or_else(|| {
            (negations(&words(original)) != negations(&words(answer)))
                .then_some(Rejected::ChangedWords)
        })
        .or_else(|| changed_name(original, answer).map(Rejected::ChangedProtected))
}

/// A number, amount or time whose value differs, whether spoken or in digits.
pub(crate) fn changed_value(original: &str, answer: &str) -> Option<Rejected> {
    let (before, after) = (values(original), values(answer));
    if let Some(v) = before.iter().find(|v| !after.contains(v)) {
        return Some(Rejected::ChangedProtected(v.clone()));
    }
    let added = after.iter().find(|v| !before.contains(v))?;
    Some(Rejected::AddedProtected(added.clone()))
}

fn small_number(w: &str) -> Option<u64> {
    const SMALL: &[&str] = &[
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
    // "First" and "second" alone are ordinary words; see `Spoken::word`.
    const ORDINAL: &[&str] = &[
        "",
        "",
        "",
        "third",
        "fourth",
        "fifth",
        "sixth",
        "seventh",
        "eighth",
        "ninth",
        "tenth",
        "eleventh",
        "twelfth",
        "thirteenth",
        "fourteenth",
        "fifteenth",
        "sixteenth",
        "seventeenth",
        "eighteenth",
        "nineteenth",
    ];
    const TENS: &[(&str, &str)] = &[
        ("twenty", "twentieth"),
        ("thirty", "thirtieth"),
        ("forty", "fortieth"),
        ("fifty", "fiftieth"),
        ("sixty", "sixtieth"),
        ("seventy", "seventieth"),
        ("eighty", "eightieth"),
        ("ninety", "ninetieth"),
    ];
    let at = |list: &[&str]| list.iter().position(|x| *x == w).map(|i| i as u64);
    at(SMALL).or_else(|| at(ORDINAL)).or_else(|| {
        let i = TENS.iter().position(|(a, b)| *a == w || *b == w)?;
        Some((i as u64 + 2) * 10)
    })
}

fn scale(w: &str) -> Option<u64> {
    match w {
        "thousand" => Some(1_000),
        "million" => Some(1_000_000),
        "billion" => Some(1_000_000_000),
        _ => None,
    }
}

/// Number words said one after another, collected into the digits they are written as:
/// "one hundred and eighty" is 180, "three thirty" 330 (as in 3:30), "nineteen ninety
/// nine" 1999, "three point five" 3.5.
#[derive(Default)]
struct Spoken {
    done: String,
    total: u64,
    group: Option<u64>,
    any: bool,
}

impl Spoken {
    fn close(&mut self) {
        if self.group.is_some() || self.total > 0 {
            let n = self.total + self.group.unwrap_or(0);
            self.done.push_str(&n.to_string());
        }
        self.total = 0;
        self.group = None;
    }

    /// Add one word; false when it isn't part of a number here.
    fn word(&mut self, w: &str) -> bool {
        let tens = self.group.is_some_and(|g| g % 10 == 0 && g % 100 >= 20);
        let hundreds = self.group.is_some_and(|g| g > 0 && g % 100 == 0);
        let n = match w {
            "oh" if self.any => Some(0),
            "first" if tens => Some(1),
            "second" if tens => Some(2),
            _ => small_number(w),
        };
        if let Some(n) = n {
            match self.group {
                Some(g) if n > 0 && ((tens && n < 10) || hundreds) => self.group = Some(g + n),
                None => self.group = Some(n),
                Some(_) => {
                    self.close();
                    self.group = Some(n);
                }
            }
        } else if w == "hundred" {
            self.group = Some(self.group.unwrap_or(1) * 100);
        } else if let Some(by) = scale(w) {
            if self.done.contains('.') {
                self.close();
                self.done.push_str(&format!("x{by}"));
            } else {
                self.total += self.group.take().unwrap_or(1) * by;
            }
        } else if w == "point" && self.any {
            self.close();
            self.done.push('.');
        } else {
            return false;
        }
        self.any = true;
        true
    }

    fn take(&mut self) -> Option<String> {
        self.close();
        let s = std::mem::take(&mut self.done);
        self.any = false;
        let s = s.trim_end_matches('.').to_owned();
        (!s.is_empty()).then_some(s)
    }
}

/// Digits as they compare: "$1,299" is 1299, "3:30" 330, "5:00pm" 5pm, "21st" 21.
fn digits(token: &str) -> String {
    let t = token.to_lowercase().replace(":00", "");
    let mut t: String = t
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '.')
        .collect();
    for end in ["st", "nd", "rd", "th"] {
        if let Some(n) = t.strip_suffix(end) {
            if n.chars().all(|c| c.is_ascii_digit()) {
                t = n.to_owned();
                break;
            }
        }
    }
    let t = t.trim_matches('.');
    t.strip_suffix(".00").unwrap_or(t).to_owned()
}

/// Every number in `text` by value, with its am or pm. A lone "one" is left out: it is
/// mostly a pronoun, and "a week" may become "one week".
fn values(text: &str) -> Vec<String> {
    fn finish(out: &mut Vec<String>, open: &mut Option<String>) {
        out.extend(open.take().filter(|v| v != "1"));
    }
    let mut out = Vec::new();
    let mut spoken = Spoken::default();
    // A finished number that an "am", "pm" or "million" may still follow.
    let mut open: Option<String> = None;
    for raw in text.split_whitespace() {
        let ends = raw.ends_with([',', '.', ';', ':', '!', '?', ')']);
        for piece in raw.split(['-', '–', '—']) {
            let w: String = piece
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            if w.is_empty() {
                continue;
            }
            if w.chars().any(|c| c.is_ascii_digit()) {
                finish(&mut out, &mut open);
                out.extend(spoken.take().filter(|v| v != "1"));
                if is_number_like(&w) {
                    open = Some(digits(&w));
                }
                continue;
            }
            if let (Some(n), Some(by)) = (&open, scale(&w)) {
                open = Some(match n.parse::<u64>() {
                    Ok(n) => n.saturating_mul(by).to_string(),
                    Err(_) => format!("{n}x{by}"),
                });
                continue;
            }
            if open.is_none() && spoken.word(&w) {
                continue;
            }
            // "One hundred and eighty".
            let joins = spoken.total > 0 || spoken.group.is_some_and(|g| g >= 100);
            if w == "and" && joins {
                continue;
            }
            if let Some(n) = spoken.take() {
                open = Some(n);
            }
            if let ("am" | "pm" | "a.m" | "p.m", Some(n)) = (w.as_str(), open.as_mut()) {
                n.push_str(&w.replace('.', ""));
            }
            finish(&mut out, &mut open);
            // The word after a digit number may itself start a spoken one.
            spoken.word(&w);
        }
        if ends {
            finish(&mut out, &mut open);
            out.extend(spoken.take().filter(|v| v != "1"));
        }
    }
    finish(&mut out, &mut open);
    out.extend(spoken.take().filter(|v| v != "1"));
    out
}

/// "Don't forget to" says the same as "remember to": it is not a "not" that can be lost.
fn without_dont_forget(words: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in words {
        if w == "forget" {
            match out.as_slice() {
                [.., last] if last == "don't" || last == "dont" => {
                    out.pop();
                    continue;
                }
                [.., a, b] if a == "do" && b == "not" => {
                    out.truncate(out.len() - 2);
                    continue;
                }
                _ => {}
            }
        }
        out.push(w.clone());
    }
    out
}

/// How many words deny something. Speech models often leave the apostrophe out ("dont",
/// "isnt"). Languages that join "not" to the verb (Czech, Latvian, Lithuanian) are only
/// partly covered.
fn negations(words: &[String]) -> usize {
    const NOT: &[&str] = &[
        "not", "no", "never", "nothing", "none", "nobody", "nowhere", "neither", "nor", "without",
        "cannot", "unable", "dont", "doesnt", "didnt", "isnt", "arent", "wasnt", "werent", "cant",
        "couldnt", "wont", "wouldnt", "shouldnt", "havent", "hasnt", "hadnt", "aint",
    ];
    const FRENCH: &[&str] = &["pas", "jamais", "rien", "aucun", "aucune", "sans"];
    const OTHER: &[&str] = &[
        // German, Dutch
        "nicht",
        "kein",
        "keine",
        "keinen",
        "keinem",
        "keiner",
        "keines",
        "nie",
        "niemals",
        "nichts",
        "niemand",
        "ohne",
        "niet",
        "geen",
        "nooit",
        "niets",
        "zonder",
        // Spanish, Portuguese, Italian, Romanian
        "nunca",
        "nada",
        "nadie",
        "ningún",
        "ninguno",
        "ninguna",
        "sin",
        "tampoco",
        "não",
        "ninguém",
        "nenhum",
        "nenhuma",
        "sem",
        "non",
        "mai",
        "niente",
        "nulla",
        "nessun",
        "nessuno",
        "nessuna",
        "senza",
        "nu",
        "niciodată",
        "nimic",
        "fără",
        // Danish, Swedish
        "ikke",
        "aldrig",
        "ingen",
        "intet",
        "uden",
        "inte",
        "inget",
        "inga",
        "utan",
        // Polish, Czech, Slovak, Croatian, Slovenian, Latvian, Lithuanian
        "nigdy",
        "nic",
        "nikt",
        "bez",
        "není",
        "nikdy",
        "nije",
        "nisam",
        "nikada",
        "nikoli",
        "brez",
        "nav",
        "nėra",
        // Finnish, Estonian, Hungarian
        "ei",
        "eivät",
        "eikä",
        "emme",
        "älä",
        "mitte",
        "nem",
        "nincs",
        "soha",
        // Russian, Ukrainian, Bulgarian, Greek
        "не",
        "нет",
        "нет",
        "никогда",
        "ничего",
        "никто",
        "без",
        "ні",
        "немає",
        "ніколи",
        "няма",
        "никога",
        "δεν",
        "μην",
        "όχι",
        "ποτέ",
        "χωρίς",
    ];
    let words = without_dont_forget(words);
    let is = |list: &[&str], w: &String| list.contains(&w.as_str());
    // French "ne" may come and go with "pas"; elsewhere it is the "not" itself.
    let french = words.iter().any(|w| is(FRENCH, w));
    words
        .iter()
        .filter(|w| {
            w.ends_with("n't")
                || is(NOT, w)
                || is(FRENCH, w)
                || is(OTHER, w)
                || (w.as_str() == "ne" && !french)
        })
        .count()
}

/// Capitalised words: those inside a sentence (names, days, places) and those that
/// start one, where the capital says nothing.
fn capitalised(text: &str) -> (Vec<String>, Vec<String>) {
    let (mut inside, mut first) = (Vec::new(), Vec::new());
    let mut start = true;
    for raw in text.split_whitespace() {
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric());
        let pronoun = w == "I" || w.starts_with("I'") || w.starts_with("I’");
        if !pronoun && w.chars().next().is_some_and(char::is_uppercase) {
            if start {
                first.push(w.to_lowercase().replace('’', "'"));
            } else {
                inside.push(w.to_owned());
            }
        }
        start = raw.ends_with(['.', '!', '?', ':']);
    }
    (inside, first)
}

fn changed_name(original: &str, answer: &str) -> Option<String> {
    let bare = |w: &String| w.strip_suffix("'s").unwrap_or(w).to_owned();
    let said: Vec<String> = words(original).iter().map(bare).collect();
    let got: Vec<String> = words(answer).iter().map(bare).collect();
    let (inside, first) = capitalised(original);
    if let Some(n) = inside
        .into_iter()
        .find(|n| words(n).iter().map(bare).any(|w| !got.contains(&w)))
    {
        return Some(n);
    }
    // "Maria sent it" → "Marie sent it": a first word swapped for a lookalike.
    let new_first = capitalised(answer).1;
    first.into_iter().find(|n| {
        let n = bare(n);
        !got.contains(&n)
            && new_first
                .iter()
                .map(bare)
                .any(|x| !said.contains(&x) && lookalike(&n, &x))
    })
}

/// Two different words that could be two spellings of a name, rather than one word
/// corrected ("Thanks" → "Thank", "Their" → "They're").
fn lookalike(a: &str, b: &str) -> bool {
    const ORDINARY: &[&str] = &[
        "their", "there", "they're", "theirs", "these", "those", "then", "than", "that", "this",
        "they", "them", "where", "were", "we're", "when", "what", "whose", "who's", "which",
        "does", "done", "don't", "have", "having", "want", "went", "will", "would", "with",
    ];
    let short = a.chars().count().min(b.chars().count()) < 4;
    if short || ORDINARY.contains(&a) || ORDINARY.contains(&b) {
        return false;
    }
    let plain = |s: &str| s.replace('\'', "");
    let (a, b) = (plain(a), plain(b));
    a.chars().next() == b.chars().next()
        && !a.starts_with(&b)
        && !b.starts_with(&a)
        && distance(&a, &b) <= 2
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (diagonal + usize::from(ca != *cb))
                .min(above + 1)
                .min(row[j] + 1);
            diagonal = above;
        }
    }
    row[b.len()]
}

/// The words with their contractions written out, for comparing how two texts open.
fn plain_opening(s: &str) -> String {
    let mut out = String::from(" ");
    for w in words(s).iter().take(8) {
        out.push_str(match w.as_str() {
            "here's" | "heres" => "here is",
            "i'm" | "im" => "i am",
            "i'll" => "i will",
            "can't" | "cant" => "cannot",
            "yeah" | "yep" | "yup" => "yes",
            w => w,
        });
        out.push(' ');
    }
    out
}

/// The answer opens like a chat reply and the dictation didn't.
pub(crate) fn opens_like_a_reply(original: &str, answer: &str, openers: &[&str]) -> bool {
    let (said, got) = (plain_opening(original), plain_opening(answer));
    openers.iter().any(|o| {
        let o = plain_opening(o);
        got.starts_with(&o)
            && !said.starts_with(&o)
            && !(o.contains(" sorry ") && said.contains(" sorry "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spoken_numbers_and_digits_have_the_same_value() {
        for (a, b) in [
            ("one hundred and eighty dollars", "$180"),
            ("three thirty pm", "3:30 PM"),
            ("five o'clock", "5:00"),
            ("nineteen ninety nine", "1999"),
            ("two thousand twenty six", "2,026"),
            ("three point five", "3.5"),
            ("three million people", "3 million people"),
            ("one point five million", "1.5 million"),
            ("twenty-first of May", "21st of May"),
            ("five five five oh one oh oh", "5550100"),
            ("from five to six", "5-6"),
            ("a week", "one week"),
            ("three, four", "3, 4"),
        ] {
            assert_eq!(values(a), values(b), "{a} / {b}");
        }
    }

    #[test]
    fn different_values_differ() {
        for (a, b) in [
            ("nine hundred", "eight hundred"),
            ("three point five", "35"),
            ("5 am", "5 pm"),
            ("one pm", "two pm"),
            ("three million", "three thousand"),
        ] {
            assert_ne!(values(a), values(b), "{a} / {b}");
        }
        assert!(values("I am here and oh well, the first one").is_empty());
    }

    #[test]
    fn corrected_first_words_are_not_changed_names() {
        for (a, b) in [
            ("Their going home.", "They're going home."),
            ("Thanks for the help.", "Thank you for the help."),
            ("Lets go now.", "Let's go now."),
            ("Hi Sam.", "Hello, Sam."),
        ] {
            assert_eq!(changed_name(a, b), None, "{a}");
        }
    }
}
