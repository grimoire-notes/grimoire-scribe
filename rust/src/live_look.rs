//! What Live view's browsers show the picture with, as the device keeps it (issues #604, #642): every choice of View
//! settings, the picture's size and Monitor mode, in one table. settings.ini has a line for each, GET /live/look
//! answers them and POST /live/look takes a paired browser's choice of any (httpd.rs), which app.rs saves at its next
//! tick. Each is a word that only the page reads (web/live.js, KEPT): nothing here acts on them, and which of them a
//! browser may hold another choice of than the rest (its own picture size, say) is the page's rule.
use crate::prelude::*;

/// A choice's word; the longest have six bytes ("follow", "medium", a color, "133.33").
type Word = FixedStr<8>;

pub struct LiveSetting {
    /// its line in settings.ini: `live_` and its name in X-Grimoire-Look and in GET /live/look's answer
    pub key: &'static str,
    /// what the page shows while none is kept. Never written: a line is a choice away from it
    pub default: &'static str,
    good: fn(&[u8]) -> bool,
}

const COUNT: usize = 13;
const fn setting(key: &'static str, default: &'static str, good: fn(&[u8]) -> bool) -> LiveSetting {
    LiveSetting { key, default, good }
}

/// In the order settings.ini and the answer have them. Warmth halfway and 90% brightness: the owner's (2026-12-18, #604).
pub static LIVE_SETTINGS: [LiveSetting; COUNT] = [
    setting("live_warmth", "12", |v| v == b"follow" || number(v).is_some_and(|w| w <= crate::light::LIGHT_MAX)),
    setting("live_brightness", "90", |v| number(v).is_some_and(|b| (10..=100).contains(&b) && b % 5 == 0)),
    setting("live_invert", "follow", |v| v == b"follow" || flag(v)),
    setting("live_mark_color", "f03c28", |v| v.len() == 6 && v.iter().all(u8::is_ascii_hexdigit)),
    setting("live_mark_size", "small", |v| matches!(v, b"small" | b"medium" | b"large")),
    setting("live_pen", "1", flag),
    setting("live_toolbar", "1", flag),
    setting("live_status", "1", flag),
    setting("live_ahead", "8", |v| matches!(v, b"0" | b"6" | b"8" | b"10")),
    setting("live_size", "fit", |v| matches!(v, b"fit" | b"width") || percent(v).is_some_and(|p| (2500..=20000).contains(&p))),
    setting("live_monitor", "0", flag),
    setting("live_clear", "0", flag),
    setting("live_latency", "0", flag),
];

/// X-Grimoire-Look's bound (header_get's: a value this long is none): all of them at their longest, and the commas.
pub const LIVE_LOOK_MAX: usize = 152;

fn flag(v: &[u8]) -> bool {
    matches!(v, b"0" | b"1")
}
/// A whole number in plain decimal digits as it is always written (no sign, no leading zero, three digits at most).
fn number(v: &[u8]) -> Option<i32> {
    if v.is_empty() || v.len() > 3 || !v.iter().all(u8::is_ascii_digit) || (v.len() > 1 && v[0] == b'0') {
        return None;
    }
    std::str::from_utf8(v).ok()?.parse().ok()
}
/// A percent in hundredths, as it is always written: `75`, `33.33`, `66.5` (two decimals at most, never a last 0).
fn percent(v: &[u8]) -> Option<i32> {
    let Some(dot) = v.iter().position(|&b| b == b'.') else { return Some(number(v)? * 100) };
    let part = &v[dot + 1..];
    let digit = |i: usize| part.get(i).map_or(0, |&b| i32::from(b - b'0'));
    if part.is_empty() || part.len() > 2 || !part.iter().all(u8::is_ascii_digit) || part.ends_with(b"0") {
        return None;
    }
    Some(number(&v[..dot])? * 100 + digit(0) * 10 + digit(1))
}

impl LiveSetting {
    /// Its name in X-Grimoire-Look and in GET /live/look's answer.
    pub fn name(&self) -> &'static str {
        &self.key["live_".len()..]
    }
    /// `v` as this setting's word, read exactly as it is written (a color's letters small), or None.
    fn read(&self, v: &[u8]) -> Option<Word> {
        (self.good)(v).then(|| {
            let mut w = Word::new();
            w.set_bytes(&v.to_ascii_lowercase());
            w
        })
    }
}

/// The choices kept, by LIVE_SETTINGS' order; an empty word where no browser has made one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LiveLook([Word; COUNT]);

impl LiveLook {
    /// The choice kept for LIVE_SETTINGS[i], None where no browser has made one.
    pub fn kept(&self, i: usize) -> Option<&str> {
        Some(self.0[i].as_str()).filter(|w| !w.is_empty())
    }
    /// settings.ini's line `key`=`v`, for its last to count: whether `v` is a word this build has, None kept where it
    /// is not. None: no key of these.
    pub fn line(&mut self, key: &[u8], v: &[u8]) -> Option<(&'static LiveSetting, bool)> {
        let i = LIVE_SETTINGS.iter().position(|l| l.key.as_bytes() == key)?;
        let read = LIVE_SETTINGS[i].read(v);
        self.0[i] = read.unwrap_or_default();
        Some((&LIVE_SETTINGS[i], read.is_some()))
    }
    /// These with what X-Grimoire-Look's `text` chooses: `warmth=follow`, or several (`mark_color=2f6fe4,mark_size=large`),
    /// each once, what a browser changed and no more, so one viewer's Brightness never undoes another's Warmth. None for
    /// anything else, whole: one bad word and none of it counts.
    pub fn choose(&self, text: &[u8]) -> Option<LiveLook> {
        let (mut look, mut seen) = (*self, [false; COUNT]);
        for part in text.split(|&b| b == b',') {
            let eq = part.iter().position(|&b| b == b'=')?;
            let i = LIVE_SETTINGS.iter().position(|l| l.name().as_bytes() == &part[..eq])?;
            if std::mem::replace(&mut seen[i], true) {
                return None;
            }
            look.0[i] = LIVE_SETTINGS[i].read(&part[eq + 1..])?;
        }
        Some(look)
    }
    /// GET /live/look's answer: `{"warmth":12,"brightness":90,"invert":null,"mark_color":"2f6fe4",...}`, every name
    /// always there, null where no browser has chosen (a browser that kept its own before the device did gives it then).
    /// Warmth and brightness as #604's page reads them: numbers, at their defaults while none is kept. (No word needs an
    /// escape: they are letters, digits and a point.)
    pub fn json(&self) -> String {
        let of = |i: usize| match (self.kept(i), i < 2) {
            (None, false) => "null".to_string(),
            (w, older) => {
                let w = w.unwrap_or(LIVE_SETTINGS[i].default);
                if older && w != "follow" { w.to_string() } else { format!("\"{w}\"") }
            }
        };
        let all: Vec<String> = LIVE_SETTINGS.iter().enumerate().map(|(i, l)| format!("\"{}\":{}", l.name(), of(i))).collect();
        format!("{{{}}}", all.join(","))
    }
    /// What is chosen here and was not in `was`, for the log: `mark_color=2f6fe4, toolbar=0`.
    pub fn since(&self, was: &LiveLook) -> String {
        let new = |(i, l): (usize, &LiveSetting)| self.kept(i).filter(|_| self.0[i] != was.0[i]).map(|w| format!("{}={w}", l.name()));
        LIVE_SETTINGS.iter().enumerate().filter_map(new).collect::<Vec<_>>().join(", ")
    }
}
