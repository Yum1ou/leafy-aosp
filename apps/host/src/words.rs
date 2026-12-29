//! Words the keyboard offers: from lists of frequent ones, and those that
//! were typed here before. All of it stays on the phone.

use std::borrow::Cow;
use std::collections::HashMap;

/// English is always here; the phone's own languages come through Settings.
const EN: &str = include_str!("../words/en.txt");

struct Word {
    text: Cow<'static, str>,
    bare: Cow<'static, str>,
    /// Place among the frequent ones of its language.
    rank: f32,
}

/// Without the marks: "zolw" finds "żółw".
fn bare(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(leafy_shell::tongues::base)
        .collect()
}

/// One slip: a letter wrong, missing, too many, or two that changed places.
fn slip(a: &[char], b: &[char]) -> bool {
    let same = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[same..], &b[same..]);
    match (a.len(), b.len()) {
        (n, m) if n == m => x.len() > 0 && (x[1..] == y[1..] || (x.len() > 1 && x[0] == y[1] && x[1] == y[0] && x[2..] == y[2..])),
        (n, m) if n == m + 1 => x[1..] == *y,
        (n, m) if n + 1 == m => *x == y[1..],
        _ => false,
    }
}

#[derive(Default)]
pub struct Words {
    all: Vec<Word>,
    /// Typed here: how often, and what came after what.
    own: HashMap<String, u32>,
    after: HashMap<String, HashMap<String, u32>>,
    pub learned: bool,
}

/// The word being typed now and the finished one before it.
pub fn parts(before: &str) -> (&str, &str) {
    // (Signs that join or silence letters in Indic scripts and Persian too.)
    let letter = |c: char| c.is_alphabetic() || matches!(c, '\'' | '’' | '\u{200c}' | '\u{200d}' | '\u{300}'..='\u{36f}' | '\u{93c}' | '\u{94d}' | '\u{9cd}' | '\u{bcd}' | '\u{c4d}' | '\u{dca}' | '\u{d4d}');
    let start = before.char_indices().rev().take_while(|(_, c)| letter(*c)).last().map_or(before.len(), |(i, _)| i);
    let rest = before[..start].trim_end_matches(' ');
    if rest.len() == start && start > 0 {
        // Something else stands right before it: a new thought.
        return (&before[start..], "");
    }
    let from = rest.char_indices().rev().take_while(|(_, c)| letter(*c)).last().map_or(rest.len(), |(i, _)| i);
    (&before[start..], &rest[from..])
}

impl Words {
    /// `lists`: the phone's languages, the first one before all.
    pub fn load(lists: &[String]) -> Words {
        let mut w = Words::default();
        let mut add = |t: Cow<'static, str>, k: f32| {
            let word = |(i, text): (usize, Cow<'static, str>)| Word { bare: if text.is_ascii() { text.clone() } else { bare(&text).into() }, text, rank: (i as f32 + 4.0) * k };
            match t {
                Cow::Borrowed(t) => w.all.extend(t.lines().map(Cow::Borrowed).enumerate().map(word)),
                Cow::Owned(t) => w.all.extend(t.lines().map(|l| Cow::Owned(l.to_string())).enumerate().map(word)),
            }
        };
        let mut at = 0;
        let mut english = false;
        for l in lists {
            // Each next language is meant less often.
            let k = 1.0 + 4.0 * at as f32;
            if l == "en" {
                add(Cow::Borrowed(EN), k);
                english = true;
            } else {
                let Ok(t) = std::fs::read_to_string(crate::keyboard::list(l)) else { continue };
                add(Cow::Owned(t), k);
            }
            at += 1;
        }
        if !english {
            add(Cow::Borrowed(EN), 1.0 + 4.0 * at as f32);
        }
        w
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// Lines `word count` and `word next count`.
    pub fn restore(&mut self, text: &str) {
        for l in text.lines() {
            let f: Vec<&str> = l.split(' ').collect();
            match f[..] {
                [w, n] => drop(self.own.insert(w.into(), n.parse().unwrap_or(1))),
                [w, x, n] => drop(self.after.entry(w.into()).or_default().insert(x.into(), n.parse().unwrap_or(1))),
                _ => {}
            }
        }
    }

    pub fn save(&self) -> String {
        let mut own: Vec<_> = self.own.iter().collect();
        own.sort_by(|a, b| b.1.cmp(a.1));
        let mut pairs: Vec<_> = self.after.iter().flat_map(|(w, m)| m.iter().map(move |(x, n)| (w, x, n))).collect();
        pairs.sort_by(|a, b| b.2.cmp(a.2));
        let mut out = String::new();
        for (w, n) in own.iter().take(4000) {
            out += &format!("{w} {n}\n");
        }
        for (w, x, n) in pairs.iter().take(8000) {
            out += &format!("{w} {x} {n}\n");
        }
        out
    }

    pub fn learn(&mut self, last: &str, word: &str) {
        if word.chars().count() < 2 || word.chars().count() > 24 {
            return;
        }
        let w = word.to_lowercase();
        // Names keep their capital, starts of sentences do not make one.
        let w = if last.is_empty() || word == w { w } else { word.to_string() };
        *self.own.entry(w.clone()).or_default() += 1;
        if !last.is_empty() {
            *self.after.entry(last.to_lowercase()).or_default().entry(w).or_default() += 1;
        }
        self.learned = true;
    }

    /// Up to three, the best first. Empty when what is typed needs nothing.
    pub fn offer(&self, word: &str, last: &str) -> Vec<String> {
        let next = self.after.get(&last.to_lowercase());
        if word.is_empty() {
            let mut n: Vec<_> = next.into_iter().flatten().collect();
            n.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
            return n.into_iter().take(3).map(|(w, _)| w.clone()).collect();
        }
        let typed = word.to_lowercase();
        let key = bare(word);
        let chars: Vec<char> = key.chars().collect();
        let mut best: Vec<(f32, String)> = Vec::new();
        let mut put = |score: f32, w: &str| {
            if let Some(b) = best.iter_mut().find(|b| b.1.eq_ignore_ascii_case(w)) {
                b.0 = b.0.min(score);
            } else if best.len() < 6 {
                best.push((score, w.to_string()));
            } else {
                best.sort_by(|a, b| a.0.total_cmp(&b.0));
                if best[5].0 > score {
                    best[5] = (score, w.to_string());
                }
            }
        };
        let score = |text: &str, bare: &str, rank: f32| -> Option<f32> {
            if text == typed {
                return Some(rank * 0.02);
            }
            if let Some(rest) = bare.strip_prefix(key.as_str()) {
                let marks = if text.to_lowercase().starts_with(&typed) { 1.0 } else { 1.6 };
                return Some(rank * marks * if rest.is_empty() { 0.1 } else { 1.0 + rest.len() as f32 * 0.25 });
            }
            if chars.len() < 3 || bare.len().abs_diff(key.len()) > 1 || bare.chars().next() != chars.first().copied() {
                return None;
            }
            slip(&chars, &bare.chars().collect::<Vec<_>>()).then_some(rank * 3.0 + 200.0)
        };
        for w in &self.all {
            if let Some(s) = score(&w.text, &w.bare, w.rank) {
                put(s, &w.text);
            }
        }
        for (w, n) in &self.own {
            if *n > 1 || next.is_some_and(|m| m.contains_key(w)) {
                let more = next.and_then(|m| m.get(w)).copied().unwrap_or(0);
                if let Some(s) = score(w, &bare(w), 60.0 / (*n as f32 + 4.0 * more as f32)) {
                    put(s, w);
                }
            }
        }
        best.sort_by(|a, b| a.0.total_cmp(&b.0));
        // What is typed is there already.
        best.retain(|b| b.1 != word);
        let upper = word.chars().count() > 1 && word.chars().all(|c| !c.is_lowercase());
        let first = word.chars().next().is_some_and(char::is_uppercase);
        best.truncate(3);
        best.into_iter()
            .map(|(_, w)| {
                if upper {
                    w.to_uppercase()
                } else if first {
                    let mut c = w.chars();
                    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
                } else {
                    w
                }
            })
            .collect()
    }
}

impl Words {
    /// The word is right as it is: in a list, or typed here more than once.
    fn known(&self, word: &str) -> bool {
        let w = word.to_lowercase();
        self.own.get(&w).or_else(|| self.own.get(word)).is_some_and(|n| *n > 1) || self.all.iter().any(|a| a.text == w || a.text == word || a.text.to_lowercase() == w)
    }

    /// What was surely meant instead of `word`; nothing for a known one, a name in capitals or a doubt.
    pub fn fix(&self, word: &str, last: &str) -> Option<String> {
        let n = word.chars().count();
        if n < 2 || self.is_empty() || word.chars().skip(1).any(char::is_uppercase) || self.known(word) {
            return None;
        }
        let key = bare(word);
        let chars: Vec<char> = key.chars().collect();
        self.offer(word, last).into_iter().find(|o| {
            let b = bare(o);
            // Only marks are missing; or one slip in a word long enough to tell.
            let there: Vec<char> = b.chars().collect();
            let swapped = || chars.len() == there.len() && chars.iter().all(|c| there.contains(c));
            b == key || slip(&chars, &there) && (n > 3 || n == 3 && swapped())
        })
    }

    /// How likely each letter is after what is typed of a word; empty when nothing goes on from here.
    pub fn next(&self, word: &str) -> Vec<(char, f32)> {
        let key = bare(word);
        if key.is_empty() {
            return Vec::new();
        }
        let mut sum: Vec<(char, f32)> = Vec::new();
        for w in &self.all {
            let Some(c) = w.bare.strip_prefix(key.as_str()).and_then(|r| r.chars().next()) else { continue };
            match sum.iter_mut().find(|s| s.0 == c) {
                Some(s) => s.1 += 1.0 / w.rank,
                None => sum.push((c, 1.0 / w.rank)),
            }
        }
        let all: f32 = sum.iter().map(|s| s.1).sum();
        sum.iter_mut().for_each(|s| s.1 /= all);
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds() {
        assert_eq!(parts("Ala ma ko"), ("ko", "ma"));
        assert_eq!(parts("Ala ma "), ("", "ma"));
        assert_eq!(parts("tak. No"), ("No", ""));
        assert_eq!(parts("a-ż"), ("ż", ""));
        let mut w = Words::load(true);
        for (typed, wants) in [("zolw", "żółw"), ("dziek", "dzięki"), ("Czes", "Cześć"), ("dobzre", "dobrze"), ("prosz", "proszę"), ("jets", "jest")] {
            let got = w.offer(typed, "");
            assert!(got.iter().any(|g| g == wants), "{typed}: {got:?}");
        }
        for _ in 0..2 {
            w.learn("mój", "Leafy");
        }
        assert_eq!(w.offer("", "mój"), ["Leafy"]);
        assert_eq!(w.offer("lea", "mój")[0], "Leafy");
        let mut again = Words::load(true);
        again.restore(&w.save());
        assert_eq!(again.offer("", "mój"), ["Leafy"]);
        let at = std::time::Instant::now();
        w.offer("prz", "");
        eprintln!("{:?} {:?} {:?}", at.elapsed(), w.offer("prz", ""), w.offer("k", ""));
    }
}
