//! Automations: when something happens, do this and that. All of them are one
//! value of the settings: `on~trigger~its word~action=word,action=word;…`.

use crate::Both;

/// What a trigger or an action has to know.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Word {
    None,
    /// Minutes after midnight, `/`, and a bit for each day from Monday.
    Time,
    App,
    /// From, to and the first proposal, in per cent.
    Part(u32, u32, u32),
    /// Anything typed; may be empty.
    Text(Both),
    /// `on` or `off`.
    Switch,
    Speed,
}

pub struct What {
    pub id: &'static str,
    pub name: Both,
    pub word: Word,
}

const fn what(id: &'static str, en: &'static str, pl: &'static str, word: Word) -> What {
    What { id, name: (en, pl), word }
}

pub const WHEN: [What; 14] = [
    what("time", "At an hour", "O godzinie", Word::Time),
    what("open", "App opens", "Otwarcie aplikacji", Word::App),
    what("close", "App closes", "Zamknięcie aplikacji", Word::App),
    what("unlock", "Unlocked", "Odblokowanie", Word::None),
    what("lock", "Locked", "Zablokowanie", Word::None),
    what("plug", "Charger in", "Podłączenie ładowarki", Word::None),
    what("unplug", "Charger out", "Odłączenie ładowarki", Word::None),
    what("low", "Battery falls to", "Bateria spada do", Word::Part(5, 95, 20)),
    what("high", "Battery charges to", "Bateria ładuje się do", Word::Part(10, 100, 80)),
    what("wifi", "Wi-Fi connects", "Połączenie z Wi-Fi", Word::Text(("Name of the network, empty: any", "Nazwa sieci, puste: każda"))),
    what("nowifi", "Wi-Fi is lost", "Rozłączenie Wi-Fi", Word::None),
    what("buds", "Headphones in", "Podłączenie słuchawek", Word::None),
    what("nobuds", "Headphones out", "Odłączenie słuchawek", Word::None),
    what("saver", "Battery saver starts", "Włączenie oszczędzania", Word::None),
];

pub const DO: [What; 14] = [
    what("dnd", "Do not disturb", "Nie przeszkadzać", Word::Switch),
    what("dark", "Dark theme", "Ciemny motyw", Word::Switch),
    what("wifi", "Wi-Fi", "Wi-Fi", Word::Switch),
    what("bt", "Bluetooth", "Bluetooth", Word::Switch),
    what("data", "Mobile data", "Dane mobilne", Word::Switch),
    what("saver", "Battery saver", "Oszczędzanie baterii", Word::Switch),
    what("turn", "Auto-rotate", "Obracanie ekranu", Word::Switch),
    what("bright", "Brightness", "Jasność", Word::Part(0, 100, 50)),
    what("volume", "Media volume", "Głośność multimediów", Word::Part(0, 100, 40)),
    what("speed", "Profile", "Profil", Word::Speed),
    what("open", "Open an app", "Otwórz aplikację", Word::App),
    what("play", "Play music", "Puść muzykę", Word::None),
    what("stop", "Pause music", "Zatrzymaj muzykę", Word::None),
    what("say", "Notify", "Powiadom", Word::Text(("What to say", "Treść powiadomienia"))),
];

#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub on: bool,
    pub when: &'static str,
    pub word: String,
    pub todo: Vec<(&'static str, String)>,
}

pub fn trigger(id: &str) -> Option<&'static What> {
    WHEN.iter().find(|w| w.id == id)
}

pub fn action(id: &str) -> Option<&'static What> {
    DO.iter().find(|w| w.id == id)
}

impl Word {
    pub fn first(self) -> String {
        match self {
            Word::Time => "420/127".into(),
            Word::Part(_, _, v) => v.to_string(),
            Word::Switch => "on".into(),
            Word::Speed => "normal".into(),
            _ => String::new(),
        }
    }
}

/// What somebody typed, without the marks that part the rules.
pub fn clean(text: &str) -> String {
    text.chars().map(|c| if matches!(c, '~' | ';' | ',' | '=' | '\n' | '\r') { ' ' } else { c }).collect()
}

pub fn read(text: &str) -> Vec<Rule> {
    let one = |t: &str| {
        let p: Vec<&str> = t.split('~').collect();
        let &[on, when, word, todo] = p.as_slice() else { return None };
        let todo = todo.split(',').filter_map(|a| a.split_once('=')).filter_map(|(id, w)| Some((action(id)?.id, w.trim().to_string()))).collect();
        Some(Rule { on: on == "1", when: trigger(when)?.id, word: word.trim().to_string(), todo })
    };
    text.split(';').filter_map(|t| one(t.trim())).collect()
}

pub fn write(rules: &[Rule]) -> String {
    let one = |r: &Rule| {
        let todo: Vec<String> = r.todo.iter().map(|(id, w)| format!("{id}={}", clean(w))).collect();
        format!("{}~{}~{}~{}", r.on as u8, r.when, clean(&r.word), todo.join(","))
    };
    rules.iter().map(one).collect::<Vec<_>>().join(";")
}

/// Minutes after midnight and the days of a time.
pub fn time(word: &str) -> (u32, u8) {
    let (m, d) = word.split_once('/').unwrap_or((word, "127"));
    (m.parse().unwrap_or(420).min(1439), d.parse::<u8>().unwrap_or(127) & 127)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_come_back_as_they_were() {
        let r = vec![
            Rule { on: true, when: "time", word: "450/31".into(), todo: vec![("dnd", "off".into()), ("say", "Wstawaj".into())] },
            Rule { on: false, when: "open", word: "org.leafy.music".into(), todo: vec![("volume", "40".into())] },
            Rule { on: true, when: "lock", word: String::new(), todo: vec![] },
        ];
        assert_eq!(read(&write(&r)), r);
        assert_eq!(read("rubbish;1~never~x~dnd=on;1~lock~~evil=1,dnd=on"), vec![Rule { on: true, when: "lock", word: String::new(), todo: vec![("dnd", "on".into())] }]);
        assert_eq!(clean("a~b;c,d=e"), "a b c d e");
        assert_eq!(time("450/31"), (450, 31));
        assert_eq!(time("9999/255"), (1439, 127));
    }
}
