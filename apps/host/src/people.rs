//! Contacts as Android keeps them.

use crate::pocket::plain;
use crate::sys;
use leafy_render::png::Image;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// Android's kind of number (mobile, home…).
    pub kind: i32,
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub id: String,
    pub key: String,
    pub name: String,
    pub starred: bool,
    pub photo: bool,
    pub numbers: Vec<Entry>,
    pub mails: Vec<Entry>,
    /// The name without marks, in small letters.
    pub plain: String,
}

pub fn parse(text: &str) -> Vec<Person> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (id, key, name) = (f.next()?.to_string(), f.next()?.to_string(), f.next()?.to_string());
            let (starred, photo) = (f.next()? == "1", f.next()? == "1");
            let mut p = Person { id, key, plain: plain(&name), name, starred, photo, ..Default::default() };
            for e in f {
                let (mail, e) = e.strip_prefix('@').map_or((false, e), |e| (true, e));
                let mut e = e.splitn(3, ';');
                let entry = Entry { kind: e.next()?.parse().unwrap_or(2), label: e.next()?.into(), value: e.next()?.into() };
                let list = if mail { &mut p.mails } else { &mut p.numbers };
                // The same number of two accounts, once.
                if !list.iter().any(|o| digits(&o.value) == digits(&entry.value) && (!mail || o.value == entry.value)) {
                    list.push(entry);
                }
            }
            Some(p)
        })
        .collect()
}

pub fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect()
}

/// "600 100 200", "+48 600 100 200".
pub fn pretty(number: &str) -> String {
    let d = digits(number);
    let (code, rest) = match d.strip_prefix("+48") {
        Some(r) => ("+48 ", r.to_string()),
        None if !d.starts_with('+') => ("", d.clone()),
        None => return number.to_string(),
    };
    if rest.len() != 9 || number.contains(['*', '#', ';', ',']) {
        return number.to_string();
    }
    format!("{code}{} {} {}", &rest[..3], &rest[3..6], &rest[6..])
}

/// Digits typed on the keypad found in a name (2 = abc…) or a number.
pub fn on_keys(p: &Person, typed: &str) -> bool {
    let key = |c: char| match c {
        'a'..='c' => '2',
        'd'..='f' => '3',
        'g'..='i' => '4',
        'j'..='l' => '5',
        'm'..='o' => '6',
        'p'..='s' => '7',
        't'..='v' => '8',
        'w'..='z' => '9',
        c => c,
    };
    p.numbers.iter().any(|n| digits(&n.value).contains(typed)) || p.plain.split(' ').any(|w| w.chars().map(key).collect::<String>().starts_with(typed))
}

/// Photos, fetched once.
#[derive(Default)]
pub struct Faces(HashMap<String, Option<Arc<Image>>>);

impl Faces {
    pub fn get(&mut self, id: &str) -> Option<Arc<Image>> {
        if id.is_empty() {
            return None;
        }
        self.0.entry(id.to_string()).or_insert_with(|| sys::part_image("photo_small", id).map(Arc::new)).clone()
    }
    pub fn big(&mut self, id: &str) -> Option<Arc<Image>> {
        if id.is_empty() {
            return None;
        }
        self.0.entry(format!("big {id}")).or_insert_with(|| sys::part_image("photo_big", id).map(Arc::new)).clone()
    }
    pub fn forget(&mut self) {
        self.0.clear();
    }
}
