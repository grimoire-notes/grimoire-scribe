//! Grimacs's dates and agenda (Rust only, Grimacs, issue #554; docs/GRIMACS.md, section 2): Org's timestamps put in
//! or changed (C-c ., C-c !, the shifted arrows on one), a heading scheduled or given a deadline (C-c C-s, C-c C-d),
//! and the agenda (C-c a, then `a`: the week; `t`: every open TODO).
//!
//! - A date is asked as org-read-date reads one, without its calendar: nothing or `.` today; `+3`, `-2`, `+2w`,
//!   `+1m`, `+1y`; `2026-12-24`; `12-24` and `24` (in the future, as org-read-date-prefer-future); a weekday's name
//!   (`fri`: the nearest Friday, today too); and a time (`14:30`) with any of them.
//! - A timestamp is written as Org writes one: `<2026-12-16 Wed>`, `<2026-12-16 Wed 14:30>`, `[...]` when inactive;
//!   the weekday in English.
//! - The week's agenda reads the `.org` notes the index holds (an open buffer's text in place of its file): the
//!   headings scheduled, due or with an active timestamp on each day; today also shows what was scheduled before and
//!   is not done, and the deadlines of the next 14 days (org-deadline-warning-days).

use crate::calendar::*;
use crate::grimacs::{self as g, cur, echo, st, Ask, Kind};
use crate::grimacskeys::Cmd;
use crate::prelude::*;
use crate::textview::*;

/// The deadlines shown before their day (org-deadline-warning-days).
const WARNING_DAYS: i64 = 14;
/// The bytes of notes the week's agenda reads at most (the rest left out).
const AGENDA_BYTES_MAX: usize = 8 << 20;
const DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const DAY_NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// A timestamp: its date, its time (hours, minutes), and whether it is active (`<...>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    pub date: CivilDate,
    pub time: Option<(u8, u8)>,
    pub active: bool,
}

/// A timestamp as Org writes it.
pub(crate) fn stamp_text(s: &Stamp) -> String {
    let (o, c) = if s.active { ('<', '>') } else { ('[', ']') };
    let day = DAYS[civil_weekday(s.date) as usize];
    let time = s.time.map_or(String::new(), |(h, m)| format!(" {h:02}:{m:02}"));
    format!("{o}{:04}-{:02}-{:02} {day}{time}{c}", s.date.y, s.date.m, s.date.d)
}

/// The timestamp at the start of `t`: its stamp and its length (what follows the date and time to the closing
/// bracket, a repeater or a range's end, is kept as it is).
pub(crate) fn stamp_at(t: &str) -> Option<(Stamp, usize)> {
    let b = t.as_bytes();
    let active = match b.first()? {
        b'<' => true,
        b'[' => false,
        _ => return None,
    };
    let close = if active { '>' } else { ']' };
    let date = civil_parse(t.get(1..11)?)?;
    let end = t[11..].find(|c| c == close || c == '\n').map(|k| 11 + k).filter(|&k| b[k] == close as u8)?;
    let inner = &t[11..end];
    let time = inner.split_whitespace().find_map(|w| {
        let (h, m) = w.split('-').next()?.split_once(':')?;
        let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
        (h < 24 && m < 60).then_some((h, m))
    });
    Some((Stamp { date, time, active }, end + 1))
}

/// The timestamp the caret at `at` is in on its line: where it starts, its length, its stamp.
fn stamp_here(t: &str, at: usize) -> Option<(usize, usize, Stamp)> {
    let ls = t[..at].rfind('\n').map_or(0, |k| k + 1);
    let le = t[at..].find('\n').map_or(t.len(), |k| at + k);
    let line = &t[ls..le];
    line.match_indices(['<', '[']).find_map(|(i, _)| {
        let (s, n) = stamp_at(&line[i..])?;
        (ls + i <= at && at <= ls + i + n).then_some((ls + i, n, s))
    })
}

/// A weekday's number (0 Monday) from its name or its first three letters, in English.
fn weekday_of(w: &str) -> Option<u8> {
    let w = w.to_ascii_lowercase();
    (w.len() >= 3).then(|| DAY_NAMES.iter().position(|d| d.to_ascii_lowercase().starts_with(&w)).map(|i| i as u8)).flatten()
}

/// A date as org-read-date reads one (the module's doc), from `today`, with a time when one is given; `base` is the
/// date `+3` counts from (the timestamp being changed, else today). None when it is no date.
pub(crate) fn read_date(input: &str, today: CivilDate, base: CivilDate) -> Option<(CivilDate, Option<(u8, u8)>)> {
    let mut date: Option<CivilDate> = None;
    let mut time = None;
    for w in input.split_whitespace() {
        if let Some((h, m)) = w.split_once(':') {
            let (h, m) = (h.parse::<u8>().ok()?, m.parse::<u8>().ok()?);
            if h >= 24 || m >= 60 {
                return None;
            }
            time = Some((h, m));
            continue;
        }
        if date.is_some() {
            return None;
        }
        date = Some(if w == "." {
            today
        } else if let Some(rest) = w.strip_prefix('+').or_else(|| w.strip_prefix('-')) {
            let neg = w.starts_with('-');
            let (n, unit) = match rest.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
                Some((k, _)) => (&rest[..k], &rest[k..]),
                None => (rest, "d"),
            };
            let n: i64 = if n.is_empty() { 1 } else { n.parse().ok()? };
            let n = if neg { -n } else { n };
            match unit {
                "d" => civil_add_days(base, n),
                "w" => civil_add_days(base, 7 * n),
                "m" | "y" => {
                    let (y, m) = civil_add_months(base.y, base.m, (if unit == "y" { 12 } else { 1 }) * n as i32);
                    CivilDate { y, m, d: base.d.min(civil_days_in_month(y, m)) }
                }
                _ => return None,
            }
        } else if let Some(d) = civil_parse(w) {
            d
        } else if let Some(wd) = weekday_of(w) {
            civil_add_days(today, ((wd as i64 - civil_weekday(today) as i64) + 7) % 7)
        } else {
            let parts: Vec<&str> = w.split('-').collect();
            let num = |s: &str| s.parse::<u32>().ok();
            match parts[..] {
                [m, d] => {
                    let (m, d) = (num(m)?, num(d)?);
                    let this = civil_valid(today.y, m, d).then(|| CivilDate { y: today.y, m: m as u8, d: d as u8 })?;
                    if this < today { CivilDate { y: today.y + 1, m: m as u8, d: d.min(civil_days_in_month(today.y + 1, m as u8) as u32) as u8 } } else { this }
                }
                [d] => {
                    let d = num(d)?;
                    if !(1..=31).contains(&d) {
                        return None;
                    }
                    let fit = |y: i32, m: u8| CivilDate { y, m, d: (d as u8).min(civil_days_in_month(y, m)) };
                    let this = fit(today.y, today.m);
                    if this < today {
                        let (y, m) = civil_add_months(today.y, today.m, 1);
                        fit(y, m)
                    } else {
                        this
                    }
                }
                _ => return None,
            }
        });
    }
    Some((date.unwrap_or(today), time))
}

// ---- the commands ----

/// What a date is asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum DateAsk {
    #[default]
    None,
    /// C-c . (active) or C-c !: put in at the caret, or in place of the timestamp start..end
    Stamp(bool, Option<(usize, usize)>),
    /// C-c C-s or C-c C-d: the planning keyword, for the heading whose line starts there
    Plan(&'static str, usize),
}

fn here(a: &mut App) -> (String, Dialect, usize) {
    let d = &cur(a).doc;
    (d.buf.text().to_string(), d.dialect, d.buf.caret())
}

/// The question for a date: `Date+time [YYYY-MM-DD]: `, the date shown the one an empty answer takes.
fn ask_date(a: &mut App, q: DateAsk, shown: CivilDate) {
    let d = format!("{:04}-{:02}-{:02}", shown.y, shown.m, shown.d);
    // TRANSLATORS: Grimacs's prompt for a date (org-read-date's words): %s the date taken when nothing is typed
    // (YYYY-MM-DD). About 600 px at 44 px.
    let p = cformat!(tr("Date+time [%s]: "), d.as_str());
    crate::grimacscmd::open_mini(a, Ask::Date(q), &p, "", Vec::new(), false);
}

/// C-c . and C-c !: a timestamp asked for and put in at the caret; on one, it is changed (its date the default).
fn stamp_cmd(a: &mut App, active: bool) {
    if cur(a).doc.dialect != Dialect::Org || !g::may_edit(a) {
        return;
    }
    let (t, _, at) = here(a);
    match stamp_here(&t, at) {
        Some((s, n, old)) => ask_date(a, DateAsk::Stamp(active, Some((s, s + n))), old.date),
        None => ask_date(a, DateAsk::Stamp(active, None), calendar_today()),
    }
}

/// C-c C-s and C-c C-d: the heading at or above the caret's SCHEDULED or DEADLINE asked for (its date the default).
fn plan_cmd(a: &mut App, kw: &'static str) {
    if cur(a).doc.dialect != Dialect::Org || !g::may_edit(a) {
        return;
    }
    let (t, _, at) = here(a);
    let ls = t[..at].rfind('\n').map_or(0, |k| k + 1);
    let head = std::iter::once(ls).chain(t[..ls].match_indices('\n').rev().map(|(k, _)| t[..k].rfind('\n').map_or(0, |j| j + 1))).find(|&s| is_heading(&t[s..]));
    let Some(h) = head else {
        echo(a, tr("Before first headline"));
        return;
    };
    let shown = planning(&t, h).iter().find(|p| p.0 == kw).map_or(calendar_today(), |p| p.1.date);
    ask_date(a, DateAsk::Plan(kw, h), shown);
}

fn is_heading(line: &str) -> bool {
    let n = line.bytes().take_while(|&c| c == b'*').count();
    n > 0 && line.as_bytes().get(n) == Some(&b' ')
}

/// The planning line after the heading whose line starts at `h`: each keyword with its stamp and where it is (the
/// stamp's start and end).
fn planning(t: &str, h: usize) -> Vec<(&'static str, Stamp, usize, usize)> {
    let Some(ps) = t[h..].find('\n').map(|k| h + k + 1) else { return Vec::new() };
    let pe = t[ps..].find('\n').map_or(t.len(), |k| ps + k);
    let line = &t[ps..pe];
    let mut out = Vec::new();
    for kw in ["SCHEDULED", "DEADLINE", "CLOSED"] {
        let Some(k) = line.find(&format!("{kw}:")) else { continue };
        let rest = &line[k + kw.len() + 1..];
        let lead = rest.len() - rest.trim_start().len();
        let s = ps + k + kw.len() + 1 + lead;
        if let Some((st, n)) = stamp_at(&t[s..]) {
            out.push((kw, st, s, s + n));
        }
    }
    out
}

/// Whether the line at `ps` is a planning line (SCHEDULED:, DEADLINE:, CLOSED:).
fn is_planning(line: &str) -> bool {
    let l = line.trim_start();
    ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|k| l.starts_with(k))
}

/// A date question answered.
pub(crate) fn answer(a: &mut App, q: DateAsk, text: &str) {
    let today = calendar_today();
    let (t, _, at) = here(a);
    let old = match &q {
        DateAsk::Stamp(_, Some((s, _))) => stamp_at(&t[*s..]).map(|x| x.0),
        DateAsk::Plan(kw, h) => planning(&t, *h).into_iter().find(|p| p.0 == *kw).map(|p| p.1),
        _ => None,
    };
    let base = old.map_or(today, |s| s.date);
    let Some((date, time)) = read_date(text.trim(), today, base) else {
        // TRANSLATORS: Grimacs's echo area when a date typed cannot be read: %s what was typed. About 700 px at 44 px.
        echo(a, &cformat!(tr("Not a date: %s"), text.trim()));
        return;
    };
    // (no time typed: the one it had)
    let time = time.or(old.and_then(|s| s.time).filter(|_| text.trim().is_empty() || !text.contains(':')));
    match q {
        DateAsk::None => {}
        DateAsk::Stamp(active, place) => {
            let s = stamp_text(&Stamp { date, time, active });
            let (from, to) = place.unwrap_or((at, at));
            crate::grimacsedit::replace(a, from, to, &s, from + s.len());
        }
        DateAsk::Plan(kw, h) => {
            let s = stamp_text(&Stamp { date, time, active: true });
            let plan = planning(&t, h);
            let he = t[h..].find('\n').map_or(t.len(), |k| h + k);
            let next = (he < t.len()).then(|| &t[he + 1..t[he + 1..].find('\n').map_or(t.len(), |k| he + 1 + k)]);
            let (from, to, ins) = match plan.iter().find(|p| p.0 == kw) {
                Some(p) => (p.2, p.3, s),
                None if next.is_some_and(is_planning) => {
                    let pe = t[he + 1..].find('\n').map_or(t.len(), |k| he + 1 + k);
                    (pe, pe, format!(" {kw}: {s}"))
                }
                None => (he, he, format!("\n{kw}: {s}")),
            };
            let caret = if at > from { at + ins.len() - (to - from) } else { at };
            crate::grimacsedit::replace(a, from, to, &ins, caret);
        }
    }
}

/// The shifted arrows on a timestamp: S-Up and S-Down change the part the caret is on (the year, the month, the
/// day, the hour, the minutes by 5) later or earlier; S-Right and S-Left its day. False off one.
pub(crate) fn stamp_shift(a: &mut App, ch: &str) -> bool {
    let (t, d, at) = here(a);
    if d != Dialect::Org {
        return false;
    }
    let Some((s, n, old)) = stamp_here(&t, at) else { return false };
    let up = match ch {
        "S-<up>" | "S-<right>" => 1i64,
        "S-<down>" | "S-<left>" => -1,
        _ => return false,
    };
    let off = at - s;
    let by_field = ch == "S-<up>" || ch == "S-<down>";
    let mut st = old;
    // (where the caret is: 1..5 the year, 6..8 the month, the time's hours and minutes after the weekday)
    let time_at = t[s..s + n].find(':').map(|k| k - 2);
    match (by_field, off, time_at) {
        (true, 0..=4, _) => {
            let (y, m) = civil_add_months(old.date.y, old.date.m, 12 * up as i32);
            st.date = CivilDate { y, m, d: old.date.d.min(civil_days_in_month(y, m)) };
        }
        (true, 5..=7, _) => {
            let (y, m) = civil_add_months(old.date.y, old.date.m, up as i32);
            st.date = CivilDate { y, m, d: old.date.d.min(civil_days_in_month(y, m)) };
        }
        (true, o, Some(ta)) if o >= ta && old.time.is_some() => {
            let (h, m) = old.time.unwrap();
            let mins = h as i64 * 60 + m as i64 + if o >= ta + 3 { 5 * up } else { 60 * up };
            let days = mins.div_euclid(24 * 60);
            let mins = mins.rem_euclid(24 * 60);
            st.date = civil_add_days(old.date, days);
            st.time = Some(((mins / 60) as u8, (mins % 60) as u8));
        }
        _ => st.date = civil_add_days(old.date, up),
    }
    // (what follows the date and time in the old stamp, a repeater or a range, kept)
    let new_head = stamp_text(&st);
    let keep = tail_of(&t[s..s + n]);
    let new = format!("{}{keep}{}", &new_head[..new_head.len() - 1], &t[s + n - 1..s + n]);
    crate::grimacsedit::replace(a, s, s + n, &new, at.min(s + new.len() - 1));
    true
}

/// What a timestamp holds after its date, weekday and time (a repeater, a range's end), with its space.
fn tail_of(stamp: &str) -> String {
    let inner = &stamp[11..stamp.len() - 1];
    inner.split_whitespace().filter(|w| !(w.contains(':') && w.split('-').next().is_some_and(|x| x.contains(':'))) && weekday_of(w).is_none()).map(|w| format!(" {w}")).collect()
}

// ---- the agenda ----

/// One line of an agenda: what RET goes to (the note's path in Notes and the heading's offset).
#[derive(Clone, Debug, Default)]
pub(crate) struct AgendaState {
    /// C-c a pressed: the next key picks the view
    pending: bool,
    /// the week shown (its Monday), or None for the TODO list
    week: Option<CivilDate>,
    rows: Vec<Option<(String, usize)>>,
}

fn ag(a: &mut App) -> &mut AgendaState {
    &mut st(a).agenda
}

/// An entry of the week: its date, the heading's line, its time, and what it is (a planning keyword or none).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Item {
    date: CivilDate,
    time: Option<(u8, u8)>,
    kind: &'static str,
    head: String,
    done: bool,
    at: usize,
}

/// A note's dated entries: each heading's planning (SCHEDULED, DEADLINE) and the active timestamps in its heading
/// line and its own text.
fn items_of(t: &str) -> Vec<Item> {
    let todo: std::collections::HashMap<usize, Option<bool>> = crate::roamfile::heads_todo(t).into_iter().collect();
    let mut out = Vec::new();
    let mut head: Option<(usize, String, bool)> = None;
    let mut at = 0;
    for line in t.split('\n') {
        let ls = at;
        at += line.len() + 1;
        if is_heading(line) {
            let done = todo.get(&ls).copied().flatten().unwrap_or(false);
            let title = line.trim_start_matches('*').trim().to_string();
            head = Some((ls, title, done));
            for (kw, s, _, _) in planning(t, ls) {
                if kw != "CLOSED" {
                    out.push(Item { date: s.date, time: s.time, kind: kw, head: head.as_ref().unwrap().1.clone(), done, at: ls });
                }
            }
        } else if is_planning(line) {
            continue;
        }
        let Some((hs, title, done)) = head.clone() else { continue };
        for (i, _) in line.match_indices('<') {
            if let Some((s, _)) = stamp_at(&line[i..]).filter(|x| x.0.active) {
                out.push(Item { date: s.date, time: s.time, kind: "", head: title.clone(), done, at: hs });
            }
        }
    }
    out
}

/// A note's category: its `#+CATEGORY:`, else its title, else its file's name; as the agenda shows it, cut to 11.
fn category(t: &str, rel: &str) -> String {
    let key = |k: &str| t.lines().take(64).find_map(|l| l.strip_prefix(k).map(|v| v.trim().to_string())).filter(|v| !v.is_empty());
    let c = key("#+CATEGORY:").or_else(|| key("#+category:")).or_else(|| key("#+title:")).or_else(|| key("#+TITLE:")).unwrap_or_else(|| {
        let f = rel.rsplit('/').next().unwrap_or(rel);
        f.rsplit_once('.').map_or(f, |x| x.0).to_string()
    });
    c.chars().take(11).collect()
}

/// The text of each `.org` note the index holds: an open buffer's in place of its file's.
fn notes(a: &mut App) -> Vec<(String, String)> {
    if !crate::roam::roam_complete() {
        crate::roam::roam_sync_now(300);
    }
    let open: Vec<(String, String)> = st(a).bufs.iter().filter(|b| b.kind == Kind::File && !b.rel().is_empty()).map(|b| (b.rel().to_string(), b.doc.buf.text().to_string())).collect();
    let mut out = Vec::new();
    let mut bytes = 0;
    let mut files = crate::roam::roam_files();
    files.sort();
    for (rel, _) in files {
        if !rel.ends_with(".org") {
            continue;
        }
        let text = match open.iter().find(|o| o.0 == rel) {
            Some(o) => o.1.clone(),
            None => match crate::roam::roam_abs_of(&rel).and_then(|p| std::fs::read_to_string(p).ok()) {
                Some(t) => t,
                None => continue,
            },
        };
        bytes += text.len();
        if bytes > AGENDA_BYTES_MAX {
            break;
        }
        out.push((rel, text));
    }
    out
}

/// The week's agenda from its Monday: its text and each line's place.
pub(crate) fn week_text(notes: &[(String, String)], monday: CivilDate, today: CivilDate) -> (String, Vec<Option<(String, usize)>>) {
    let (_, wk) = civil_iso_week(monday);
    let mut text = format!("Week-agenda (W{wk:02}):\n");
    let mut rows = vec![None];
    let all: Vec<(String, String, Item)> = notes.iter().flat_map(|(rel, t)| {
        let c = category(t, rel);
        items_of(t).into_iter().map(move |i| (rel.clone(), c.clone(), i))
    }).collect();
    for k in 0..7 {
        let day = civil_add_days(monday, k);
        let w = civil_weekday(day) as usize;
        let mark = if k == 0 { format!(" W{wk:02}") } else { String::new() };
        text.push_str(&format!("{:<10} {} {} {}{mark}\n", DAY_NAMES[w], day.d, MONTHS[day.m as usize - 1], day.y));
        rows.push(None);
        let mut lines: Vec<(u16, String, String, usize)> = Vec::new();
        for (rel, c, i) in &all {
            let gap = civil_days(day) - civil_days(i.date);
            let what = match i.kind {
                _ if gap == 0 => match (i.kind, i.time) {
                    (_, Some((h, m))) => format!("{h:2}:{m:02}...... "),
                    ("SCHEDULED", None) => "Scheduled:  ".into(),
                    ("DEADLINE", None) => "Deadline:   ".into(),
                    _ => String::new(),
                },
                // (today only: what was scheduled before and is not done, and the deadlines to come or missed)
                "SCHEDULED" if day == today && gap > 0 && !i.done => format!("Sched.{gap:>3}x: "),
                "DEADLINE" if day == today && !i.done && (-WARNING_DAYS..0).contains(&gap) => format!("In {:>3} d.: ", -gap),
                "DEADLINE" if day == today && !i.done && gap > 0 => format!("{gap:>2} d. ago: "),
                _ => continue,
            };
            let order = i.time.map_or(24 * 60, |(h, m)| h as u16 * 60 + m as u16);
            lines.push((order, format!("  {:<12}{what}{}", format!("{c}:"), i.head), rel.clone(), i.at));
        }
        lines.sort_by(|x, y| x.0.cmp(&y.0).then(x.1.cmp(&y.1)));
        for (_, l, rel, at) in lines {
            text.push_str(&l);
            text.push('\n');
            rows.push(Some((rel, at)));
        }
    }
    (text, rows)
}

/// The TODO list: every heading of the notes with a TODO keyword not done.
fn todo_text() -> (String, Vec<Option<(String, usize)>>) {
    let mut text = String::from("Global list of TODO items of type: ALL\n");
    let mut rows = vec![None];
    if !crate::roam::roam_complete() {
        crate::roam::roam_sync_now(300);
    }
    for t in crate::roam::roam_todos().into_iter().filter(|t| !t.done) {
        let c: String = if t.file_title.is_empty() { t.file.rsplit('/').next().unwrap_or("").to_string() } else { t.file_title.clone() };
        let c: String = c.chars().take(11).collect();
        text.push_str(&format!("  {:<12}{} {}\n", format!("{c}:"), t.keyword, t.title));
        rows.push(Some((t.file.clone(), t.pos)));
    }
    (text, rows)
}

/// The agenda buffer shown: the week from `monday`, or the TODO list.
fn show_agenda(a: &mut App, week: Option<CivilDate>) {
    let (text, rows) = match week {
        Some(m) => {
            let n = notes(a);
            week_text(&n, m, calendar_today())
        }
        None => todo_text(),
    };
    let s = ag(a);
    s.week = week;
    s.rows = rows;
    crate::grimacscmd::special(a, Kind::Agenda, "*Org Agenda*", &text, Dialect::Fixed);
    // (the caret on today's first line in the week)
    if week.is_some() {
        let today = calendar_today();
        let head = format!("{} {} {}", today.d, MONTHS[today.m as usize - 1], today.y);
        if let Some(k) = text.find(&head) {
            let ls = text[..k].rfind('\n').map_or(0, |j| j + 1);
            cur(a).doc.buf.set_caret(ls, false);
            g::after(a, Did::Moved);
        }
    }
}

/// The keys the agenda's buffer takes: RET (or `o`) goes to the entry, `n` and `p` move, `f` and `b` a week on or
/// back, `.` this week, `g` again. False for any other (`q` quits as in every such buffer).
pub(crate) fn agenda_key(a: &mut App, ch: &str) -> bool {
    match ch {
        "RET" | "o" | "SPC" => {
            let (t, _, at) = here(a);
            let line = t[..at].matches('\n').count();
            if let Some((rel, pos)) = ag(a).rows.get(line).cloned().flatten() {
                crate::grimacscmd::visit_entry(a, &rel, crate::grimacscmd::Place::At(pos));
            }
            true
        }
        "n" | "p" => {
            let key = if ch == "n" { EditKey::Down(false) } else { EditKey::Up(false) };
            g::edit(a, key, now_ms());
            true
        }
        "f" | "b" | "." | "g" => {
            let w = ag(a).week;
            let week = match (ch, w) {
                ("f", Some(m)) => Some(civil_add_days(m, 7)),
                ("b", Some(m)) => Some(civil_add_days(m, -7)),
                (".", Some(_)) => Some(civil_week_start(calendar_today(), CAL_MONDAY)),
                _ => w,
            };
            show_agenda(a, week);
            true
        }
        _ => false,
    }
}

/// The key after C-c a: `a` the week, `t` the TODO list; any other quits. False with nothing pending.
pub(crate) fn pending_key(a: &mut App, ch: &str) -> bool {
    if !std::mem::take(&mut ag(a).pending) {
        return false;
    }
    match ch {
        "a" => show_agenda(a, Some(civil_week_start(calendar_today(), CAL_MONDAY))),
        "t" => show_agenda(a, None),
        _ => echo(a, tr("Quit")),
    }
    true
}

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::Agenda => {
            ag(a).pending = true;
            // TRANSLATORS: Grimacs's echo area after C-c a (org-agenda's dispatcher): `a` and `t` are keys (keep
            // them). About 900 px at 44 px.
            echo(a, tr("Agenda: a for the week, t for the TODO list"));
        }
        Cmd::AgendaWeek => show_agenda(a, Some(civil_week_start(calendar_today(), CAL_MONDAY))),
        Cmd::TodoList => show_agenda(a, None),
        Cmd::TimeStamp => stamp_cmd(a, true),
        Cmd::TimeStampInactive => stamp_cmd(a, false),
        Cmd::Schedule => plan_cmd(a, "SCHEDULED"),
        Cmd::Deadline => plan_cmd(a, "DEADLINE"),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u8, dd: u8) -> CivilDate {
        CivilDate { y, m, d: dd }
    }

    #[test]
    fn stamps_are_written_and_read_as_org_does() {
        let s = Stamp { date: d(2026, 12, 16), time: None, active: true };
        assert_eq!(stamp_text(&s), "<2026-12-16 Wed>");
        let s = Stamp { date: d(2026, 12, 16), time: Some((9, 5)), active: false };
        assert_eq!(stamp_text(&s), "[2026-12-16 Wed 09:05]");
        assert_eq!(stamp_at("<2026-12-16 Wed 14:30 +1w> rest"), Some((Stamp { date: d(2026, 12, 16), time: Some((14, 30)), active: true }, 26)));
        assert_eq!(stamp_at("[2026-12-16]"), Some((Stamp { date: d(2026, 12, 16), time: None, active: false }, 12)));
        assert_eq!(stamp_at("<2026-12-16 Wed"), None);
        assert_eq!(stamp_here("x <2026-12-16 Wed> y", 5).map(|s| (s.0, s.1)), Some((2, 16)));
        assert_eq!(tail_of("<2026-12-16 Wed 14:30 +1w>"), " +1w");
    }

    #[test]
    fn dates_are_read_as_org_read_date_reads_them() {
        let today = d(2026, 12, 16);
        let r = |s: &str| read_date(s, today, today);
        assert_eq!(r(""), Some((today, None)));
        assert_eq!(r("."), Some((today, None)));
        assert_eq!(r("+3"), Some((d(2026, 12, 19), None)));
        assert_eq!(r("-1w"), Some((d(2026, 12, 9), None)));
        assert_eq!(r("+1m"), Some((d(2027, 1, 16), None)));
        assert_eq!(r("2027-02-03 9:30"), Some((d(2027, 2, 3), Some((9, 30)))));
        assert_eq!(r("12-24"), Some((d(2026, 12, 24), None)));
        assert_eq!(r("1-2"), Some((d(2027, 1, 2), None)), "past this year: the next");
        assert_eq!(r("20"), Some((d(2026, 12, 20), None)));
        assert_eq!(r("3"), Some((d(2027, 1, 3), None)), "past this month: the next");
        assert_eq!(r("fri"), Some((d(2026, 12, 18), None)));
        assert_eq!(r("wednesday"), Some((today, None)), "today counts");
        assert_eq!(r("14:00"), Some((today, Some((14, 0)))));
        assert_eq!(r("nonsense"), None);
        assert_eq!(r("25:00"), None);
        assert_eq!(read_date("+2", today, d(2026, 1, 30)), Some((d(2026, 2, 1), None)), "+N from the stamp's own date");
    }

    #[test]
    fn the_week_shows_each_days_entries_and_todays_warnings() {
        let t = "#+title: Plans\n* TODO Report\nSCHEDULED: <2026-12-14 Mon>\n* Meeting\n<2026-12-17 Thu 10:00>\n* TODO Taxes\nDEADLINE: <2026-12-22 Tue>\n* DONE Old\nSCHEDULED: <2026-12-01 Tue>\n";
        let notes = vec![("plans.org".to_string(), t.to_string())];
        let (text, rows) = week_text(&notes, d(2026, 12, 14), d(2026, 12, 16));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Week-agenda (W51):");
        assert_eq!(lines[1], "Monday     14 December 2026 W51");
        assert_eq!(lines[2], "  Plans:      Scheduled:  TODO Report");
        assert_eq!(lines[3], "Tuesday    15 December 2026");
        assert_eq!(lines[4], "Wednesday  16 December 2026");
        assert!(lines[5..7].contains(&"  Plans:      Sched.  2x: TODO Report"), "{text}");
        assert!(lines[5..7].contains(&"  Plans:      In   6 d.: TODO Taxes"), "{text}");
        assert_eq!(lines[7], "Thursday   17 December 2026");
        assert_eq!(lines[8], "  Plans:      10:00...... Meeting");
        assert_eq!(rows.len(), lines.len());
        assert_eq!(rows[8], Some(("plans.org".to_string(), t.find("* Meeting").unwrap())));
        assert!(!text.contains("Old"), "a done item scheduled before is not shown today");
    }
}
