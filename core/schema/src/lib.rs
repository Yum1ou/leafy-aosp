//! `settings.txt`, read once. The file explains itself.

pub mod rules;

use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, PartialEq)]
pub enum Kind {
    Switch,
    Slide { from: f32, to: f32, step: f32, unit: &'static str },
    /// Value, English, Polish.
    Pick(Vec<(&'static str, &'static str, &'static str)>),
    Color,
    /// Eight numbers: where a movement is at each of its moments.
    Curve,
    /// Ten numbers: decibels of an equaliser, from the lowest tones up.
    Bands,
    Text,
    Apps,
    Do,
}

/// English and Polish.
pub type Both = (&'static str, &'static str);

#[derive(Debug)]
pub struct Setting {
    pub key: &'static str,
    pub kind: Kind,
    pub default: &'static str,
    pub name: Both,
    pub hint: Both,
    who: &'static str,
}

impl Setting {
    /// Works only after a restart (of the phone or its interface).
    pub fn later(&self) -> bool {
        self.who.contains('l')
    }

    /// What can be picked; nothing for the other kinds.
    pub fn kind_values(&self) -> Vec<&'static str> {
        match &self.kind {
            Kind::Pick(o) => o.iter().map(|o| o.0).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug)]
pub enum Item {
    Heading(Both),
    Setting(Setting),
}

#[derive(Debug)]
pub struct Page {
    pub id: &'static str,
    pub icon: &'static str,
    pub name: Both,
    pub about: Both,
    pub items: Vec<Item>,
}

impl Page {
    pub fn settings(&self) -> impl Iterator<Item = &Setting> {
        self.items.iter().filter_map(|i| match i {
            Item::Setting(s) => Some(s),
            Item::Heading(_) => None,
        })
    }
}

fn kind(s: &'static str) -> Option<Kind> {
    let inside = |name: &str| s.strip_prefix(name)?.strip_prefix('(')?.strip_suffix(')');
    Some(match s {
        "switch" => Kind::Switch,
        "color" => Kind::Color,
        "curve" => Kind::Curve,
        "bands" => Kind::Bands,
        "text" => Kind::Text,
        "apps" => Kind::Apps,
        "do" => Kind::Do,
        _ => {
            if let Some(p) = inside("slide") {
                let mut p = p.split(',');
                let mut n = || p.next()?.trim().parse::<f32>().ok();
                let (from, to, step) = (n()?, n()?, n()?);
                Kind::Slide { from, to, step, unit: p.next().unwrap_or("") }
            } else {
                Kind::Pick(inside("pick")?.split(',').map(|o| {
                    let mut o = o.split(':');
                    Some((o.next()?, o.next()?, o.next()?))
                }).collect::<Option<_>>()?)
            }
        }
    })
}

fn parse(text: &'static str) -> Result<Vec<Page>, String> {
    let mut pages: Vec<Page> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let bad = || format!("settings.txt:{}: {line}", n + 1);
        let line = line.trim();
        // The explanation at the top is over at the first page.
        if line.is_empty() || line.starts_with('#') && pages.is_empty() {
            continue;
        }
        let (mark, rest) = match line.as_bytes()[0] {
            b'=' => ('=', &line[1..]),
            b'#' => ('#', &line[1..]),
            _ => (' ', line),
        };
        let p: Vec<&str> = rest.split('|').map(str::trim).collect();
        match (mark, p.as_slice()) {
            ('=', &[id, icon, en, pl, about, about_pl]) => pages.push(Page { id, icon, name: (en, pl), about: (about, about_pl), items: Vec::new() }),
            ('#', &[en, pl]) => pages.last_mut().ok_or_else(bad)?.items.push(Item::Heading((en, pl))),
            (' ', &[key, k, default, en, pl, hint, hint_pl, who]) => {
                let kind = kind(k).ok_or_else(bad)?;
                pages.last_mut().ok_or_else(bad)?.items.push(Item::Setting(Setting { key, kind, default, name: (en, pl), hint: (hint, hint_pl), who }));
            }
            _ => return Err(bad()),
        }
    }
    Ok(pages)
}

pub fn pages() -> &'static [Page] {
    static PAGES: OnceLock<Vec<Page>> = OnceLock::new();
    PAGES.get_or_init(|| parse(include_str!("../settings.txt")).expect("checked by a test"))
}

pub fn find(key: &str) -> Option<&'static Setting> {
    pages().iter().flat_map(Page::settings).find(|s| s.key == key)
}

/// The values: `key = value` lines, what is not there has its default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values(BTreeMap<String, String>);

impl Values {
    pub fn parse(text: &str) -> Values {
        let pair = |l: &str| {
            let (k, v) = l.split_once('=')?;
            let k = k.trim();
            (!k.is_empty() && !k.starts_with('#')).then(|| (k.to_string(), v.trim().to_string()))
        };
        Values(text.lines().filter_map(pair).collect())
    }

    pub fn write(&self) -> String {
        self.0.iter().map(|(k, v)| format!("{k} = {v}\n")).collect()
    }

    pub fn get<'a>(&'a self, key: &str) -> &'a str {
        self.0.get(key).map(String::as_str).unwrap_or_else(|| find(key).map_or("", |s| s.default))
    }

    pub fn on(&self, key: &str) -> bool {
        self.get(key) == "true"
    }

    pub fn number(&self, key: &str) -> f32 {
        let own = self.get(key).parse::<f32>().ok().filter(|v| v.is_finite());
        own.or_else(|| find(key)?.default.parse().ok()).unwrap_or(0.0)
    }

    /// Names with commas between them.
    pub fn list<'a>(&'a self, key: &str) -> impl Iterator<Item = &'a str> {
        self.get(key).split([',', ' ']).filter(|s| !s.is_empty())
    }

    /// Kept even when it equals the default: what was chosen stays when a
    /// later version has other defaults.
    pub fn set(&mut self, key: &str, value: &str) {
        let value = value.replace(['\n', '\r'], " ");
        self.0.insert(key.to_string(), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_right() {
        let pages = parse(include_str!("../settings.txt")).unwrap();
        let mut seen = std::collections::BTreeSet::new();
        for s in pages.iter().flat_map(Page::settings) {
            assert!(seen.insert(s.key), "{} is there twice", s.key);
            let fits = match &s.kind {
                Kind::Switch => matches!(s.default, "true" | "false"),
                Kind::Slide { from, to, .. } => s.default.parse::<f32>().is_ok_and(|v| (*from..=*to).contains(&v)),
                Kind::Pick(o) => o.iter().any(|o| o.0 == s.default),
                Kind::Color => s.default.len() == 7 && s.default.starts_with('#'),
                Kind::Curve => s.default.split(' ').filter(|n| n.parse::<f32>().is_ok()).count() == 8,
                Kind::Bands => s.default.split(' ').filter(|n| n.parse::<f32>().is_ok()).count() == 10,
                Kind::Apps => s.default.bytes().all(|b| b.is_ascii_alphanumeric() || b"._,".contains(&b)),
                _ => s.default.is_empty(),
            };
            assert!(fits, "{}: a default its kind does not have", s.key);
            assert!(!s.who.is_empty(), "{}: nobody listens", s.key);
        }
    }

    #[test]
    fn a_choice_stays_when_defaults_change() {
        let mut v = Values::parse("anim.speed = 2\n# note\nown.key=x = y");
        assert_eq!((v.number("anim.speed"), v.get("own.key"), v.get("bar.clock")), (2.0, "x = y", "left"));
        v.set("anim.speed", "1");
        assert_eq!(v.write(), "anim.speed = 1\nown.key = x = y\n");
        v.set("bar.notif", "NaN");
        assert_eq!(v.number("bar.notif"), 4.0);
    }
}
