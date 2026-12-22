//! grimacscapture.rs: org-roam's capture templates and dailies in Grimacs (#611, docs/GRIMACS.md 4.5 and 4.10).
//!
//! The init file's `org-roam-capture-templates` and `org-roam-dailies-capture-templates` are read into
//! CapTemplate (grimacsinit.rs calls templates_of); a capture expands its template as org-roam 2 does on Org 9.8:
//! `${...}` first (org-roam-capture--fill-template), then Org's own escapes (org-capture-fill-template), the body
//! twice (org-roam's prepare step, then org-capture's), and places it in the target as org-capture-place-plain-text
//! and org-capture-place-entry do, with org-roam's target setup (file, file+head, file+olp, file+head+olp, node) and
//! its ID put where the target starts. The expansion is a pure replay: the answers given so far (the minibuffer's,
//! asked one at a time) and a time and an id fixed when the capture started, so asking again only adds answers.
//!
//! Several templates: Org's org-mks menu ("Select a capture template"), drawn as one card over the body. A date
//! (org-roam-dailies-goto-date, -capture-date, `%^t`): org-read-date's prompt with Emacs's three-month calendar above
//! it, the days with a daily note marked from the index.

use crate::calendar::*;
use crate::grimacs::{self as g, cur, echo, st, Ask, Capture, Kind};
use crate::grimacskeys::Cmd;
use crate::grimacsread::Sexp;
use crate::prelude::*;
use crate::textview::*;

// ---- templates ----

/// A template's type: org-capture's `plain` or `entry` (item, checkitem and table-line are not carried).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapKind {
    Plain,
    Entry,
}

/// Where a template captures to (org-roam's `:target`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapTarget {
    File(String),
    FileHead(String, String),
    FileOlp(String, Vec<String>),
    FileHeadOlp(String, String, Vec<String>),
    /// a node's title, alias or id
    Node(String),
}

/// The properties Grimacs carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CapProps {
    pub unnarrowed: bool,
    pub immediate_finish: bool,
    pub jump_to_captured: bool,
    pub prepend: bool,
    pub empty_lines: Option<usize>,
    pub empty_before: Option<usize>,
    pub empty_after: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapBody {
    pub kind: CapKind,
    pub text: String,
    pub target: CapTarget,
    pub props: CapProps,
}

/// One entry of the templates' list: its keys and description, and its body (None for a group's `("b" "Books")`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapTemplate {
    pub keys: String,
    pub desc: String,
    pub body: Option<CapBody>,
}

/// org-roam's default template (org-roam-capture-templates' value), which Grimacs's own default stands for while
/// the init file sets none.
/// org-roam-capture-templates' default (the base an init file's add-to-list adds to).
pub fn default_capture() -> Vec<CapTemplate> {
    vec![CapTemplate {
        keys: "d".into(),
        desc: "default".into(),
        body: Some(CapBody {
            kind: CapKind::Plain,
            text: "%?".into(),
            target: CapTarget::FileHead("%<%Y%m%d%H%M%S>-${slug}.org".into(), "#+title: ${title}\n".into()),
            props: CapProps { unnarrowed: true, ..Default::default() },
        }),
    }]
}

pub fn default_dailies() -> Vec<CapTemplate> {
    vec![CapTemplate {
        keys: "d".into(),
        desc: "default".into(),
        body: Some(CapBody {
            kind: CapKind::Entry,
            text: "* %?".into(),
            target: CapTarget::FileHead("%<%Y-%m-%d>.org".into(), "#+title: %<%Y-%m-%d>\n".into()),
            props: CapProps::default(),
        }),
    }]
}

/// What a template has that Grimacs does not carry, as `*Warnings*` names it (after `Not in Grimacs: `): the
/// variable, the template's key, and the property or escape.
fn not_carried(var: &str, key: &str, what: &str) -> String {
    format!("{var} \"{key}\" {what}")
}

/// The escapes of a template string Grimacs does not carry: `%(`, `%[`, `%^g`, `%^G`, `%^C`, `%^L`, `%^{..}p`,
/// `%k`, `%K`, `%:keyword`.
fn escapes_not_carried(s: &str) -> Vec<String> {
    let b = s.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut push = |w: String| {
        if !out.contains(&w) {
            out.push(w);
        }
    };
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] != b'%' {
            i += 1;
            continue;
        }
        match b[i + 1] {
            b'(' => push("%(".into()),
            b'[' => push("%[".into()),
            b'k' | b'K' => push(format!("%{}", b[i + 1] as char)),
            b':' if b.get(i + 2).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'-') => push("%:".into()),
            b'^' => {
                let mut k = i + 2;
                if b.get(k) == Some(&b'{') {
                    k = s[k..].find('}').map_or(b.len(), |e| k + e + 1);
                }
                if let Some(&c) = b.get(k) {
                    if b"gGCLp".contains(&c) {
                        push(format!("%^{}", c as char));
                    }
                }
            }
            _ => {}
        }
        i += 2;
    }
    out
}

/// A list of templates read from the init file's value (its quoting taken off): the templates Grimacs carries, and
/// what it does not, each as `*Warnings*` names it (the template left out when what is missing is its type, body
/// or target; otherwise the template kept without it).
pub fn templates_of(var: &str, x: &Sexp) -> (Vec<CapTemplate>, Vec<String>) {
    let mut out = Vec::new();
    let mut notes = Vec::new();
    let Some(items) = x.items() else {
        notes.push(var.to_string());
        return (out, notes);
    };
    for e in items {
        let Some(v) = e.items() else {
            notes.push(format!("{var} {}", e.print(40)));
            continue;
        };
        let (Some(keys), Some(desc)) = (v.first().and_then(Sexp::str), v.get(1).and_then(Sexp::str)) else {
            notes.push(format!("{var} {}", e.print(40)));
            continue;
        };
        if v.len() == 2 {
            out.push(CapTemplate { keys: keys.to_string(), desc: desc.to_string(), body: None });
            continue;
        }
        match body_of(v) {
            Ok((b, mut n)) => {
                for w in &mut n {
                    *w = not_carried(var, keys, w);
                }
                notes.extend(n);
                out.push(CapTemplate { keys: keys.to_string(), desc: desc.to_string(), body: Some(b) });
            }
            Err(w) => notes.push(not_carried(var, keys, &w)),
        }
    }
    (out, notes)
}

/// A template's body from its list `(KEYS DESC TYPE BODY . PROPS)` (org-roam's `ignore` and `(function ignore)`
/// before BODY taken out, as org-roam-capture--convert-template does): it, and what of it is not carried; Err
/// with what is missing when it cannot be used at all.
fn body_of(v: &[Sexp]) -> Result<(CapBody, Vec<String>), String> {
    let kind = match v.get(2).map(|t| t.unquoted()).and_then(Sexp::sym) {
        Some("plain") => CapKind::Plain,
        Some("entry") => CapKind::Entry,
        Some(t) => return Err(t.to_string()),
        None => return Err("type".into()),
    };
    let mut k = 3;
    let ignore = |x: &Sexp| match x.unquoted() {
        Sexp::Sym(_, s) => s == "ignore",
        Sexp::List(_, l) => l.len() == 2 && l[0].sym() == Some("function") && l[1].unquoted().sym() == Some("ignore"),
        _ => false,
    };
    if v.get(k).is_some_and(ignore) {
        k += 1;
    }
    let text = match v.get(k) {
        Some(Sexp::Str(_, s)) => s.clone(),
        Some(x) => return Err(x.head().unwrap_or("body").to_string()),
        None => return Err("body".into()),
    };
    let mut notes = escapes_not_carried(&text);
    let mut props = CapProps::default();
    let mut target = None;
    let rest = &v[k + 1..];
    let mut i = 0;
    while i < rest.len() {
        let key = rest[i].sym().unwrap_or("").to_string();
        let val = rest.get(i + 1);
        i += 2;
        let on = val.is_some_and(|x| !x.is_nil());
        let num = || match val {
            Some(Sexp::Int(_, n)) if *n >= 0 => Some((*n as usize).min(100)),
            _ => None,
        };
        match key.as_str() {
            ":target" => {
                let Some(t) = val else { return Err(":target".into()) };
                target = Some(target_of(t.unquoted())?);
            }
            ":unnarrowed" => props.unnarrowed = on,
            ":immediate-finish" => props.immediate_finish = on,
            ":jump-to-captured" => props.jump_to_captured = on,
            ":prepend" => props.prepend = on,
            ":empty-lines" => props.empty_lines = num(),
            ":empty-lines-before" => props.empty_before = num(),
            ":empty-lines-after" => props.empty_after = num(),
            k => {
                if !notes.iter().any(|n| n == k) {
                    notes.push(k.to_string());
                }
            }
        }
    }
    let target = target.ok_or_else(|| ":target".to_string())?;
    for s in target_strings(&target) {
        for w in escapes_not_carried(s) {
            if !notes.contains(&w) {
                notes.push(w);
            }
        }
    }
    Ok((CapBody { kind, text, target, props }, notes))
}

fn target_strings(t: &CapTarget) -> Vec<&str> {
    match t {
        CapTarget::File(p) | CapTarget::Node(p) => vec![p],
        CapTarget::FileHead(p, h) => vec![p, h],
        CapTarget::FileOlp(p, o) => std::iter::once(p.as_str()).chain(o.iter().map(String::as_str)).collect(),
        CapTarget::FileHeadOlp(p, h, o) => [p.as_str(), h.as_str()].into_iter().chain(o.iter().map(String::as_str)).collect(),
    }
}

/// `:target`'s value: `(file "p")`, `(file+head "p" "head")`, `(file+olp "p" ("a" "b"))`, `(file+head+olp "p"
/// "head" ("a"))`, `(node "title or id")`. Err with what it is when it is none of them (file+datetree too).
fn target_of(x: &Sexp) -> Result<CapTarget, String> {
    let v = x.items().ok_or_else(|| ":target".to_string())?;
    let what = v.first().and_then(Sexp::sym).unwrap_or(":target").to_string();
    let s = |i: usize| v.get(i).and_then(Sexp::str).map(str::to_string).ok_or_else(|| what.clone());
    let olp = |i: usize| -> Result<Vec<String>, String> {
        let l = v.get(i).map(|y| y.unquoted()).and_then(Sexp::items).ok_or_else(|| what.clone())?;
        l.iter().map(|h| h.str().map(str::to_string).ok_or_else(|| what.clone())).collect()
    };
    match what.as_str() {
        "file" => Ok(CapTarget::File(s(1)?)),
        "file+head" => Ok(CapTarget::FileHead(s(1)?, s(2)?)),
        "file+olp" => Ok(CapTarget::FileOlp(s(1)?, olp(2)?)),
        "file+head+olp" => Ok(CapTarget::FileHeadOlp(s(1)?, s(2)?, olp(3)?)),
        "node" => Ok(CapTarget::Node(s(1)?)),
        _ => Err(what),
    }
}

// ---- the expansion: ${...}, then Org's escapes ----

/// What the expansion needs answered before it can go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Need {
    /// `${key}` (or `${key=default}`) for a key that is no node field: org-roam's `KEY: ` question
    Field(String, Option<String>),
    /// `%^{prompt|default|other...}`: the prompt as Org formats it, the default, the completions
    Prompt(String, Option<String>, Vec<String>),
    /// `%^t`, `%^T`, `%^u`, `%^U`: a date (with a time when upper case), inactive for u, and the prompt
    Date(bool, bool, Option<String>),
    /// the capture cannot go on: what to say
    Refused(String),
}

/// What an expansion is made from: fixed when the capture started (its time and id), and the answers so far.
#[derive(Clone, Debug, Default)]
pub struct Ctx {
    /// the capture's time (s): `%<...>`, `%t` and the others
    pub t: i64,
    pub title: String,
    pub id: String,
    pub full_name: String,
    /// `%a`: org-store-link's link to where the capture started (empty for none), or the note and its heading
    /// there it is made from for the target's folder
    pub annotation: String,
    pub src: Option<(String, Option<String>)>,
    /// `%i`: the selection where the capture started
    pub initial: String,
    /// `%c`: the kill ring's head; `%x`: the system's clipboard
    pub kill: String,
    pub clip: String,
    /// `%F`: the file the capture started in, as Emacs names it
    pub file: String,
    pub fields: Vec<(String, String)>,
    pub answers: Vec<String>,
}

struct Fill<'a> {
    c: &'a Ctx,
    /// the next answer to take
    next: usize,
    /// `%a`: the link to where the capture started, as the target's folder sees it
    ann: String,
}

fn ws(c: u8) -> bool {
    c == b' ' || c == b'\t' || c == b'\n'
}

/// org-roam-whitespace-content: the white space at the end.
fn trailing_ws(s: &str) -> &str {
    let k = s.trim_end_matches([' ', '\t', '\n']).len();
    &s[k..]
}

/// `key=default` as org-roam splits it (`\(.+\)=\(.+\)`: the last `=` with something after it).
fn split_default(var: &str) -> (&str, Option<&str>) {
    let b = var.as_bytes();
    match (1..b.len().saturating_sub(1)).rev().find(|&i| b[i] == b'=') {
        Some(i) => (&var[..i], Some(&var[i + 1..])),
        None => (var, None),
    }
}

/// format-prompt: `PROMPT (default D): `.
fn format_prompt(p: &str, default: Option<&str>) -> String {
    match default.filter(|d| !d.is_empty()) {
        Some(d) => format!("{p} (default {d}): "),
        None => format!("{p}: "),
    }
}

/// org-time-stamp-format's stamps.
fn stamp_of(t: i64, time: bool, inactive: bool) -> String {
    let f = if time { "%Y-%m-%d %a %H:%M" } else { "%Y-%m-%d %a" };
    let s = crate::grimacsinit::format_time(f, t);
    if inactive {
        format!("[{s}]")
    } else {
        format!("<{s}>")
    }
}

/// org-capture-escaped-%: for `%` at `i`, the backslashes right before it, half of them (rounded up) taken out;
/// whether it was escaped (an odd number), and how many went.
fn unescape(s: &mut String, i: usize) -> (bool, usize) {
    let n = s.as_bytes()[..i].iter().rev().take_while(|&&c| c == b'\\').count();
    let del = n.div_ceil(2);
    s.replace_range(i - n..i - n + del, "");
    (n % 2 == 1, del)
}

/// org-roam-node's fields but its title and id: `${file}` and the others are the node's, never asked.
const NODE_FIELDS: [&str; 16] = ["file", "file-title", "file-hash", "file-atime", "file-mtime", "level", "point", "todo", "priority", "scheduled", "deadline", "properties", "olp", "tags", "aliases", "refs"];

/// The fields `${...}` takes from a node that is there (org-roam-node's, printed as `%s` prints them; an empty list
/// is nil, left out).
pub(crate) fn node_fields(n: &crate::roam::RoamNode) -> Vec<(String, String)> {
    let list = |v: &[String]| (!v.is_empty()).then(|| format!("({})", v.join(" ")));
    let mut f = vec![("level".to_string(), n.level.to_string()), ("point".to_string(), (n.pos + 1).to_string())];
    if let Some(abs) = crate::roam::roam_abs_of(&n.file) {
        f.push(("file".into(), abs));
    }
    for (k, v) in [("olp", &n.olp), ("tags", &n.tags), ("aliases", &n.aliases), ("refs", &n.refs)] {
        if let Some(x) = list(v) {
            f.push((k.into(), x));
        }
    }
    f
}

impl Fill<'_> {
    fn answer(&mut self) -> Option<String> {
        let a = self.c.answers.get(self.next).cloned();
        if a.is_some() {
            self.next += 1;
        }
        a
    }

    /// `${key}`'s value: a node's field (title, slug, id), else an answer given, else asked.
    fn field(&self, key: &str, default: Option<&str>) -> Result<String, Need> {
        match key {
            "title" => return Ok(self.c.title.clone()),
            "slug" => return Ok(crate::roamid::slug(&self.c.title)),
            "id" => return Ok(self.c.id.clone()),
            _ => {}
        }
        if let Some((_, v)) = self.c.fields.iter().find(|(k, _)| k == key) {
            return Ok(v.clone());
        }
        if NODE_FIELDS.contains(&key) {
            // (org-roam-node-KEY is nil for this node: org-roam's capture stops on it)
            // TRANSLATORS: Grimacs's echo area when a capture template's ${field} names a node's field the node has
            // no value for (a new node has a title only): %s the field. About 1000 px at 44 px.
            return Err(Need::Refused(cformat!(tr("No value for ${%s} in this node"), key)));
        }
        Err(Need::Field(key.to_string(), default.map(str::to_string)))
    }

    /// org-roam-capture--fill-template: `${...}` replaced, then Org's escapes, the white space the template ended
    /// with put back (a newline at least with `ensure`).
    fn roam(&mut self, s: &str, ensure: bool) -> Result<String, Need> {
        let mut tail = trailing_ws(s).to_string();
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(k) = rest.find("${") {
            let Some(e) = rest[k + 2..].find('}').filter(|&e| e > 0) else {
                out.push_str(&rest[..k + 2]);
                rest = &rest[k + 2..];
                continue;
            };
            out.push_str(&rest[..k]);
            let (key, default) = split_default(&rest[k + 2..k + 2 + e]);
            out.push_str(&self.field(key, default)?);
            rest = &rest[k + 2 + e + 1..];
        }
        out.push_str(rest);
        let mut t = self.org(&out)?.trim_end_matches('\n').to_string();
        if ensure && tail.is_empty() {
            tail = "\n".into();
        }
        t.push_str(&tail);
        Ok(t)
    }

    /// org-capture-fill-template: its escapes expanded (the ones Grimacs does not carry taken out), no blank lines
    /// before the text, one newline after it (none when it is empty), tabs made spaces.
    fn org(&mut self, s: &str) -> Result<String, Need> {
        let c = self.c;
        let mut s = s.to_string();
        // %[file] and %(sexp): not carried (*Warnings* said so), taken out
        let mut i = 0;
        while let Some(k) = s[i..].find("%[").map(|k| i + k) {
            let le = s[k..].find('\n').map_or(s.len(), |e| k + e);
            match s[k + 2..le].rfind(']').map(|e| k + 2 + e).filter(|&e| e > k + 2) {
                Some(e) => {
                    let (esc, del) = unescape(&mut s, k);
                    let (k, e) = (k - del, e - del);
                    if esc {
                        i = e + 1;
                    } else {
                        s.replace_range(k..e + 1, "");
                        i = k;
                    }
                }
                None => i = k + 2,
            }
        }
        let mut i = 0;
        while let Some(k) = s[i..].find("%(").map(|k| i + k) {
            let (esc, del) = unescape(&mut s, k);
            let k = k - del;
            if esc {
                i = k + 2;
                continue;
            }
            let e = sexp_end(&s, k + 1).unwrap_or(k + 2);
            if e == k + 2 {
                i = k + 2;
                continue;
            }
            s.replace_range(k..e, "");
            i = k;
        }
        // the escapes that ask nothing
        let mut i = 0;
        while let Some(k) = s[i..].find('%').map(|k| i + k) {
            let b = s.as_bytes();
            let end = match b.get(k + 1) {
                Some(b':') => {
                    let n = b[k + 2..].iter().take_while(|c| c.is_ascii_alphabetic() || **c == b'-').count();
                    (n > 0).then_some(k + 2 + n)
                }
                Some(b'<') => {
                    let n = b[k + 2..].iter().take_while(|&&c| c != b'>' && c != b'\n').count();
                    (n > 0 && b.get(k + 2 + n) == Some(&b'>')).then_some(k + 3 + n)
                }
                Some(c) if b"aAcfFikKlLntTuUx".contains(c) => Some(k + 2),
                _ => None,
            };
            let Some(end) = end else {
                i = k + 1;
                continue;
            };
            let (esc, del) = unescape(&mut s, k);
            let (k, end) = (k - del, end - del);
            if esc {
                i = end;
                continue;
            }
            let what = s[k + 1..end].to_string();
            let v = match what.as_bytes()[0] {
                b'<' => crate::grimacsinit::format_time(&what[1..what.len() - 1], c.t),
                b':' | b'k' | b'K' => String::new(),
                b'i' => {
                    let ls = s[..k].rfind('\n').map_or(0, |j| j + 1);
                    let lead = format!("\n{}", &s[ls..k]);
                    c.initial.replace('\n', &lead)
                }
                b'a' => self.ann.clone(),
                b'A' => link_parts(&self.ann).map_or(self.ann.clone(), |(l, _)| format!("[[{l}][%^{{Link description}}]]")),
                b'l' => link_parts(&self.ann).map_or(self.ann.clone(), |(l, _)| format!("[[{l}]]")),
                b'L' => link_parts(&self.ann).map_or(self.ann.clone(), |(l, _)| l),
                b'c' => c.kill.clone(),
                b'x' => c.clip.clone(),
                b'f' => c.file.rsplit('/').next().unwrap_or("").to_string(),
                b'F' => c.file.clone(),
                b'n' => c.full_name.clone(),
                b't' => stamp_of(c.t, false, false),
                b'T' => stamp_of(c.t, true, false),
                b'u' => stamp_of(c.t, false, true),
                b'U' => stamp_of(c.t, true, true),
                _ => String::new(),
            };
            s.replace_range(k..end, &v);
            i = k + v.len();
        }
        // the escapes that ask, in order
        let (mut strings, mut all): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
        let mut i = 0;
        while let Some(k) = s[i..].find("%^").map(|k| i + k) {
            let b = s.as_bytes();
            let mut e = k + 2;
            let mut items: Option<Vec<String>> = None;
            if b.get(e) == Some(&b'{') {
                if let Some(c) = s[e + 1..].find('}') {
                    items = Some(s[e + 1..e + 1 + c].split('|').map(str::to_string).collect());
                    e = e + 1 + c + 1;
                }
            }
            let key = s.as_bytes().get(e).copied().filter(|c| b"CgGLptTuU".contains(c));
            if key.is_some() {
                e += 1;
            }
            let (esc, del) = unescape(&mut s, k);
            let (k, e) = (k - del, e - del);
            if esc {
                i = e;
                continue;
            }
            s.replace_range(k..e, "");
            let prompt = items.as_ref().and_then(|v| v.first().cloned());
            let v = match key {
                None => {
                    let default = items.as_ref().and_then(|v| v.get(1).cloned());
                    let v = match self.answer() {
                        Some(v) if v.is_empty() => default.clone().unwrap_or_default(),
                        Some(v) => v,
                        None => {
                            let comps = items.as_ref().map_or(Vec::new(), |v| v.iter().skip(2).cloned().collect());
                            let p = format_prompt(prompt.as_deref().unwrap_or("Enter string"), default.as_deref());
                            return Err(Need::Prompt(p, default, comps));
                        }
                    };
                    strings.push(v.clone());
                    all.push(v.clone());
                    v
                }
                Some(k @ (b't' | b'T' | b'u' | b'U')) => {
                    let Some(v) = self.answer() else {
                        return Err(Need::Date(k.is_ascii_uppercase(), k.eq_ignore_ascii_case(&b'u'), prompt));
                    };
                    all.push(v.clone());
                    v
                }
                // (tags, a property, a clipboard choice: not carried, said in *Warnings*)
                _ => String::new(),
            };
            s.insert_str(k, &v);
            i = k + v.len();
        }
        // %\N and %\*N: the Nth answer again
        for star in [false, true] {
            let pat = if star { "%\\*" } else { "%\\" };
            let mut i = 0;
            while let Some(k) = s[i..].find(pat).map(|k| i + k) {
                let d0 = k + pat.len();
                let n = s.as_bytes()[d0..].iter().take_while(|c| c.is_ascii_digit()).count();
                if n == 0 || s.as_bytes()[d0] == b'0' || (!star && s.as_bytes().get(d0) == Some(&b'*')) {
                    i = k + 1;
                    continue;
                }
                let e = d0 + n;
                let (esc, del) = unescape(&mut s, k);
                let (k, e) = (k - del, e - del);
                if esc {
                    i = e;
                    continue;
                }
                let idx: usize = s[e - n..e].parse().unwrap_or(0);
                let list = if star { &all } else { &strings };
                let v = list.get(idx.wrapping_sub(1)).cloned().unwrap_or_default();
                s.replace_range(k..e, &v);
                i = k + v.len();
            }
        }
        // no blank lines before, one newline after (nothing when it is all white space); tabs made spaces
        let first = s.bytes().position(|c| !ws(c)).unwrap_or(s.len());
        let ls = s[..first].rfind('\n').map_or(0, |j| j + 1);
        s.replace_range(..ls, "");
        let last = s.trim_end_matches([' ', '\t', '\n']).len();
        if last == 0 {
            s.clear();
        } else {
            let le = s[last..].find('\n').map_or(s.len(), |j| last + j);
            s.truncate(le);
            s.push('\n');
        }
        Ok(untabify(&s))
    }
}

/// The end of the sexp that starts at `at` (a `(`): its `)` matched, strings skipped. None when it does not close.
fn sexp_end(s: &str, at: usize) -> Option<usize> {
    let b = s.as_bytes();
    let (mut depth, mut i, mut instr) = (0i32, at, false);
    while i < b.len() {
        match b[i] {
            b'\\' => i += 1,
            b'"' => instr = !instr,
            b'(' if !instr => depth += 1,
            b')' if !instr => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// `[[link][desc]]`'s link and description.
fn link_parts(a: &str) -> Option<(String, Option<String>)> {
    let k = a.find("[[")?;
    let rest = &a[k + 2..];
    let e = rest.find(']')?;
    let link = rest[..e].to_string();
    let after = &rest[e + 1..];
    let desc = after.strip_prefix('[').and_then(|d| d.find(']').map(|j| d[..j].to_string()));
    Some((link, desc))
}

/// untabify with tab-width 8.
fn untabify(s: &str) -> String {
    if !s.contains('\t') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 8);
    let mut col = 0;
    for ch in s.chars() {
        match ch {
            '\t' => {
                let n = 8 - col % 8;
                out.extend(std::iter::repeat_n(' ', n));
                col += n;
            }
            '\n' => {
                out.push(ch);
                col = 0;
            }
            _ => {
                out.push(ch);
                col += 1;
            }
        }
    }
    out
}

// ---- the target text as Org sees it ----

/// A target's text with the edits made to it, in order (each on the text as the ones before left it), and the
/// places that move with them.
struct Doc {
    t: String,
    edits: Vec<TextEdit>,
}

impl Doc {
    /// Text put in at `at`; marks after it moved (one at `at` stays before it, as an Emacs marker does).
    fn ins(&mut self, at: usize, s: &str, marks: &mut [&mut usize]) {
        if s.is_empty() {
            return;
        }
        self.t.insert_str(at, s);
        for m in marks.iter_mut() {
            if **m > at {
                **m += s.len();
            }
        }
        self.edits.push(TextEdit { at, del: 0, ins: s.to_string() });
    }

    fn del(&mut self, a: usize, b: usize, marks: &mut [&mut usize]) {
        if b <= a {
            return;
        }
        self.t.replace_range(a..b, "");
        for m in marks.iter_mut() {
            if **m >= b {
                **m -= b - a;
            } else if **m > a {
                **m = a;
            }
        }
        self.edits.push(TextEdit { at: a, del: b - a, ins: String::new() });
    }

    fn bol(&self, p: usize) -> bool {
        p == 0 || self.t.as_bytes()[p - 1] == b'\n'
    }

    fn line_start(&self, p: usize) -> usize {
        self.t[..p].rfind('\n').map_or(0, |k| k + 1)
    }

    fn line_end(&self, p: usize) -> usize {
        self.t[p..].find('\n').map_or(self.t.len(), |k| p + k)
    }

    /// The next line's start (point-max on the last line).
    fn next_line(&self, p: usize) -> usize {
        self.t[p..].find('\n').map_or(self.t.len(), |k| p + k + 1)
    }

    /// The level of the heading whose line starts at `ls` (0: not a heading, `^\*+ `).
    fn level_at(&self, ls: usize) -> usize {
        let b = &self.t.as_bytes()[ls..];
        let n = b.iter().take_while(|&&c| c == b'*').count();
        if n > 0 && b.get(n) == Some(&b' ') {
            n
        } else {
            0
        }
    }

    fn at_heading(&self, p: usize) -> bool {
        self.level_at(self.line_start(p)) > 0
    }

    /// outline-next-heading: the next heading's line start after `p`'s (point-max when there is none).
    fn next_heading(&self, p: usize) -> usize {
        let mut q = if self.bol(p) && p < self.t.len() { p + 1 } else { p };
        while q < self.t.len() {
            let ls = if self.bol(q) { q } else { self.next_line(q) };
            if ls >= self.t.len() {
                break;
            }
            if self.level_at(ls) > 0 {
                return ls;
            }
            q = self.next_line(ls);
        }
        self.t.len()
    }

    /// The heading at or before `p` (its line start), if any.
    fn back_to_heading(&self, p: usize) -> Option<usize> {
        let mut ls = self.line_start(p);
        loop {
            if self.level_at(ls) > 0 {
                return Some(ls);
            }
            if ls == 0 {
                return None;
            }
            ls = self.line_start(ls - 1);
        }
    }

    /// org-end-of-subtree t t: the next heading of the same or a higher level after the heading at `h` (its line
    /// start), or point-max.
    fn end_of_subtree(&self, h: usize) -> usize {
        let lv = self.level_at(h);
        let mut q = self.next_line(h);
        while q < self.t.len() {
            let l = self.level_at(q);
            if l > 0 && l <= lv {
                return q;
            }
            q = self.next_line(q);
        }
        self.t.len()
    }

    /// org-previous-line-empty-p.
    fn prev_line_empty(&self, p: usize) -> bool {
        let ls = self.line_start(p);
        if ls == 0 {
            return false;
        }
        let pl = self.line_start(ls - 1);
        self.t[pl..ls - 1].bytes().all(|c| c == b' ' || c == b'\t')
    }

    /// org--blank-before-heading-p at `p` for org-blank-before-new-entry's heading setting.
    fn blank_before_heading(&self, p: usize, how: crate::orgline::BlankBefore) -> bool {
        use crate::orgline::BlankBefore;
        match how {
            BlankBefore::Always => true,
            BlankBefore::Never => false,
            BlankBefore::Auto => {
                let mut p = p;
                if self.back_to_heading(p).is_none() {
                    let n = self.next_heading(p);
                    if n >= self.t.len() {
                        return false;
                    }
                    p = n;
                }
                let h = self.back_to_heading(p).unwrap_or(0);
                if h != 0 {
                    return self.prev_line_empty(h);
                }
                let n = self.next_heading(h);
                if n < self.t.len() {
                    return self.prev_line_empty(n);
                }
                let e = self.t.trim_end_matches([' ', '\t']).len();
                self.bol(e) && self.prev_line_empty(e)
            }
        }
    }

    /// org-back-over-empty-lines from `pos`: where the empty lines before it start.
    fn back_over_empty(&self, pos: usize, how: crate::orgline::BlankBefore) -> usize {
        let p = if how != crate::orgline::BlankBefore::Never {
            self.t[..pos].trim_end_matches([' ', '\t', '\n', '\r']).len()
        } else if pos < self.t.len() {
            let ls = self.line_start(pos);
            if ls == 0 { 0 } else { self.line_start(ls - 1) }
        } else {
            pos
        };
        self.next_line(p).min(pos)
    }

    /// org-end-of-meta-data t from the heading at `h`: after its planning line, its drawers, clock lines and blank
    /// lines.
    fn end_of_meta(&self, h: usize) -> usize {
        let mut p = self.next_line(h);
        let line = |p: usize| self.t[p..self.line_end(p)].trim();
        if p < self.t.len() && ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|k| line(p).starts_with(k)) {
            p = self.next_line(p);
        }
        while p < self.t.len() && self.level_at(p) == 0 {
            let l = line(p);
            if l.is_empty() || l.starts_with("CLOCK:") {
                p = self.next_line(p);
            } else if l.len() > 2 && l.starts_with(':') && l.ends_with(':') && !l.eq_ignore_ascii_case(":END:") {
                // (a drawer: to the line after its :END:, unless it never ends before the next heading)
                let mut q = self.next_line(p);
                while q < self.t.len() && self.level_at(q) == 0 && !line(q).eq_ignore_ascii_case(":END:") {
                    q = self.next_line(q);
                }
                if q >= self.t.len() || self.level_at(q) > 0 {
                    break;
                }
                p = self.next_line(q);
            } else {
                break;
            }
        }
        p
    }

    /// What a `:prepend` plain capture at the file's start skips: drawers, keywords, comments and comment blocks,
    /// rules, each with the blank lines after it.
    fn skip_front_matter(&self) -> usize {
        let mut p = 0;
        let line = |p: usize| self.t[p..self.line_end(p)].trim().to_string();
        while p < self.t.len() {
            let l = line(p);
            let lower = l.to_ascii_lowercase();
            if lower.starts_with("#+begin_comment") {
                let mut q = self.next_line(p);
                while q < self.t.len() && !line(q).to_ascii_lowercase().starts_with("#+end_comment") {
                    q = self.next_line(q);
                }
                p = self.next_line(q);
            } else if l.len() > 2 && l.starts_with(':') && l.ends_with(':') {
                let mut q = self.next_line(p);
                while q < self.t.len() && !line(q).eq_ignore_ascii_case(":END:") {
                    q = self.next_line(q);
                }
                p = self.next_line(q);
            } else if (l.starts_with("#+") && !lower.starts_with("#+begin")) || l == "#" || l.starts_with("# ") || (l.len() >= 5 && l.bytes().all(|c| c == b'-')) {
                p = self.next_line(p);
            } else {
                break;
            }
            while p < self.t.len() && line(p).is_empty() {
                p = self.next_line(p);
            }
        }
        p
    }

    /// org-N-empty-lines-before-current: exactly `n` empty lines before the line at `p`; where that line starts.
    fn n_empty_before(&mut self, p: usize, n: usize, marks: &mut [&mut usize]) -> usize {
        let mut ls = self.line_start(p);
        if ls > 0 {
            let start = self.line_end(self.t[..ls].trim_end_matches([' ', '\r', '\t', '\n']).len());
            let pe = ls - 1;
            if start < pe {
                self.del(start, pe, marks);
                ls = start + 1;
            }
        }
        let nl = "\n".repeat(n);
        self.ins(ls, &nl, marks);
        ls + n
    }

    /// org-roam-capture-find-or-create-olp: the heading at the end of `olp` found or made (each a level below the
    /// one before); its line start. Err when one is not unique on its level.
    fn olp(&mut self, olp: &[String], how: crate::orgline::BlankBefore, marks: &mut [&mut usize]) -> Result<usize, Need> {
        let (mut lmin, mut lmax) = (1usize, 1usize);
        let (mut start, mut end) = (0usize, self.t.len());
        let mut found = 0;
        for h in olp {
            let hits = |d: &Doc, s: usize, e: usize| -> Vec<(usize, usize)> {
                let mut v = Vec::new();
                let mut q = d.line_start(s);
                while q < e.min(d.t.len()) {
                    let lv = d.level_at(q);
                    if lv > 0 && heading_title(&d.t[q..d.line_end(q)]) == h.as_str() && d.line_end(q) <= e.max(q) {
                        v.push((q, lv));
                    }
                    q = d.next_line(q);
                }
                v
            };
            let mut m: Vec<(usize, usize)> = hits(self, start, end).into_iter().filter(|&(_, l)| l >= lmin && l <= lmax).collect();
            if m.len() > 1 {
                // TRANSLATORS: Grimacs's echo area when a capture template's outline path names a heading twice
                // (org-roam's words): %d the level, %s the heading. One line of about 1500 px at 44 px.
                return Err(Need::Refused(cformat!(tr("Heading not unique on level %d: %s"), lmax as i32, h.as_str())));
            }
            if m.is_empty() {
                let mut p = end;
                if !self.bol(p) {
                    self.ins(p, "\n", marks);
                    p += 1;
                }
                let stars = "*".repeat(if lmax == 1 { 1 } else { lmin });
                let blank = self.blank_before_heading(p, how);
                let line_end;
                if self.level_at(p) > 0 && p < self.t.len() {
                    if blank {
                        self.ins(p, "\n", marks);
                    }
                    self.ins(p, &format!("{stars} {h}\n"), marks);
                    let mut q = p;
                    if !(blank && self.prev_line_empty(q)) {
                        q = self.n_empty_before(q, blank as usize, marks);
                    }
                    line_end = self.line_end(q);
                } else {
                    self.ins(p, &format!("{stars} "), marks);
                    let mut q = p;
                    if !(blank && self.prev_line_empty(q)) {
                        q = self.n_empty_before(q, blank as usize, marks);
                    }
                    let at = q + stars.len() + 1;
                    self.ins(at, h, marks);
                    line_end = at + h.len();
                    let le = self.line_end(line_end);
                    if blank && le < self.t.len() && self.level_at(le + 1) > 0 {
                        self.ins(le + 1, "\n", marks);
                    }
                }
                end = line_end;
                m = hits(self, start, end).into_iter().filter(|&(_, l)| l >= lmin && l <= lmax).collect();
            }
            let Some(&(f, lv)) = m.last() else { return Err(Need::Refused(String::new())) };
            found = f;
            lmin = lv + 1;
            lmax = lmin;
            start = found;
            end = self.end_of_subtree(found);
        }
        Ok(found)
    }
}

/// A heading line's title as org-complex-heading-regexp matches it: after its stars, a TODO keyword, a priority
/// and statistics cookies; before its cookies and tags.
fn heading_title(line: &str) -> &str {
    let mut t = line.trim_start_matches('*').trim_start();
    for kw in ["TODO ", "DONE "] {
        if let Some(r) = t.strip_prefix(kw) {
            t = r.trim_start();
        }
    }
    if t.len() >= 4 && t.starts_with("[#") && t.as_bytes()[3] == b']' {
        t = t[4..].trim_start();
    }
    let t = t.trim_end();
    let t = match t.rfind(|c: char| c == ' ' || c == '\t') {
        Some(k) if t[k + 1..].len() > 2 && t[k + 1..].starts_with(':') && t[k + 1..].ends_with(':') => t[..k].trim_end(),
        _ => t,
    };
    t
}

// ---- the capture planned: the target set up, the template placed ----

/// A capture's place in its target.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// the target note (relative to Notes), and whether it is new
    pub rel: String,
    pub new_file: bool,
    /// the edits from the target's text before to `text`, in order
    pub edits: Vec<TextEdit>,
    pub text: String,
    /// where typing starts (`%?`, else the template's start)
    pub caret: usize,
    /// the capture's part of the text (narrowed to unless `:unnarrowed`), and what an abort takes out
    pub narrow: (usize, usize),
    pub kill: (usize, usize),
    /// where a goto (C-c n d d) puts the caret: the target's place, nothing put in
    pub pos: usize,
    /// the node's id at the target
    pub id: String,
}

/// What a plan reads: the target's text (a buffer's, else the file's; None for a file that is not there).
pub trait Target {
    fn text(&self, rel: &str) -> Option<String>;
    /// a node by title, alias or id: its file and place
    fn node(&self, name: &str) -> Option<(String, usize)>;
}

/// How a plan is asked for.
#[derive(Clone, Debug, Default)]
pub struct PlanIn {
    /// org-roam-dailies' folder the template's paths are inside ("" for Notes)
    pub dir: String,
    /// an existing node captured to (M-x org-roam-capture on one): its file and place
    pub node: Option<(String, usize)>,
    /// org-roam-dailies' goto: the target set up, nothing put in
    pub goto: bool,
    pub blank: crate::orgline::NewEntryBlank,
}

/// The capture of `b` planned (org-roam-capture--prepare-buffer, then org-capture-place-*). Err with what must be
/// asked (or why it cannot be done).
pub fn plan(b: &CapBody, c: &Ctx, how: &PlanIn, tg: &dyn Target) -> Result<Plan, Need> {
    let mut f = Fill { c, next: 0, ann: c.annotation.clone() };
    let blank = how.blank.heading;
    // the target's file: the node's when capturing to one, else the template's path filled
    let mut node_at = None;
    let path = match (&how.node, &b.target) {
        (Some((file, _)), _) => file.clone(),
        (None, CapTarget::Node(name)) => {
            let name = f.roam(name, false)?;
            // TRANSLATORS: Grimacs's echo area when a capture template's target names no node (org-roam's words):
            // %s the title or id. One line of about 1500 px at 44 px.
            let (file, at) = tg.node(name.trim()).ok_or_else(|| Need::Refused(cformat!(tr("No node with title or id \"%s\""), name.trim())))?;
            node_at = Some(at);
            file
        }
        (None, t) => {
            let p = match t {
                CapTarget::File(p) | CapTarget::FileHead(p, _) | CapTarget::FileOlp(p, _) | CapTarget::FileHeadOlp(p, _, _) => p,
                CapTarget::Node(_) => unreachable!(),
            };
            let p = f.roam(p, false)?;
            let p = p.trim().trim_start_matches("./");
            let rel = if how.dir.is_empty() { p.to_string() } else { format!("{}/{p}", how.dir) };
            if !crate::roam::roam_rel_ok(&rel, true) || !rel.to_ascii_lowercase().ends_with(".org") {
                return Err(Need::Refused(crate::grimacscmd::note_refusal(&rel).to_string()));
            }
            rel
        }
    };
    if let Some(src) = &c.src {
        f.ann = annotation_for(src, &path);
    }
    let old = tg.text(&path);
    let new_file = old.is_none() && how.node.is_none();
    let mut d = Doc { t: old.unwrap_or_default(), edits: Vec::new() };
    let mut pt = 0usize;
    let mut p = 0usize;
    if let Some(at) = node_at {
        pt = at.min(d.t.len());
        p = pt;
    } else if let (true, CapTarget::FileHead(_, head) | CapTarget::FileHeadOlp(_, head, _)) = (new_file, &b.target) {
        let h = f.roam(head, true)?;
        d.ins(0, &h, &mut []);
    }
    if let CapTarget::FileOlp(_, olp) | CapTarget::FileHeadOlp(_, _, olp) = &b.target {
        let mut filled = Vec::new();
        for h in olp {
            filled.push(f.roam(h, false)?);
        }
        pt = d.olp(&filled, blank, &mut [])?;
    }
    // the node's ID where the target starts: the one there, else this capture's (not for a node that has its own
    // elsewhere, which org-roam would give a second place)
    let (ide, there) = crate::roamfile::ensure_id(&d.t, Dialect::Org, p);
    let id = if ide.is_empty() {
        there
    } else if how.node.is_some() {
        c.id.clone()
    } else {
        for e in &ide {
            let ins = e.ins.replace(&there, &c.id);
            if e.del > 0 {
                d.del(e.at, e.at + e.del, &mut [&mut pt]);
            }
            d.ins(e.at, &ins, &mut [&mut pt]);
        }
        c.id.clone()
    };
    // org-roam-capture--adjust-point-for-capture-type
    if b.kind == CapKind::Plain {
        pt = if pt == 0 {
            if b.props.prepend {
                d.skip_front_matter()
            } else {
                d.next_heading(0)
            }
        } else if b.props.prepend {
            d.end_of_meta(d.line_start(pt))
        } else {
            d.next_heading(pt)
        };
    }
    let body = f.roam(&b.text, false)?;
    if how.goto {
        return Ok(Plan { rel: path, new_file, edits: d.edits, text: d.t, caret: pt, narrow: (0, 0), kill: (0, 0), pos: pt, id });
    }
    let body = f.org(&body)?;
    let target_entry = d.at_heading(pt);
    let props = &b.props;
    let (beg, end, kill0, mut kill1);
    match b.kind {
        CapKind::Plain => {
            let mut p = if target_entry {
                if props.prepend {
                    d.end_of_meta(d.line_start(pt))
                } else {
                    d.next_heading(pt)
                }
            } else {
                pt
            };
            let mut origin = p;
            if !d.bol(p) {
                d.ins(p, "\n", &mut [&mut origin]);
                p += 1;
            }
            let n = props.empty_before.or(props.empty_lines).unwrap_or(0);
            let q = d.back_over_empty(p, blank);
            d.del(q, p, &mut [&mut origin]);
            p = q;
            d.ins(p, &"\n".repeat(n), &mut []);
            p += n;
            let b0 = p;
            d.ins(p, &body, &mut []);
            p += body.len();
            if !d.bol(p) {
                d.ins(p, "\n", &mut []);
                p += 1;
            }
            let e = (p - 1).max(b0);
            p = empty_after(&mut d, p, props, blank);
            beg = b0;
            end = e;
            kill0 = origin;
            kill1 = p;
        }
        CapKind::Entry => {
            let tpl = if body.split('\n').any(|l| heading_level(l) > 0) { body.clone() } else { format!("* {body}") };
            if heading_level(tpl.split('\n').next().unwrap_or("")) == 0 {
                // TRANSLATORS: Grimacs's echo area when an entry template does not start with a heading (Org's
                // words). One line of about 1500 px at 44 px.
                return Err(Need::Refused(tr("Template is not a valid Org entry or tree").to_string()));
            }
            let (level, mut p) = if target_entry {
                (d.level_at(d.line_start(pt)).max(1) + 1, if props.prepend { d.next_heading(pt) } else { d.end_of_subtree(d.line_start(pt)) })
            } else if props.prepend {
                (1, if d.at_heading(0) { 0 } else { d.next_heading(0) })
            } else {
                (1, d.t.len())
            };
            let mut origin = p;
            if !d.bol(p) {
                d.ins(p, "\n", &mut [&mut origin]);
                p += 1;
            }
            let auto = (d.blank_before_heading(p, blank) && !d.prev_line_empty(p)).then_some(1);
            let n = props.empty_before.or(props.empty_lines).or(auto).unwrap_or(0);
            let q = d.back_over_empty(p, blank);
            d.del(q, p, &mut [&mut origin]);
            p = q;
            d.ins(p, &"\n".repeat(n), &mut []);
            p += n;
            let b0 = p;
            // org-paste-subtree: its headings shifted so the first is at `level`
            let old_level = tpl.split('\n').map(heading_level).find(|&l| l > 0).unwrap_or(1);
            let mut txt = shift_levels(&tpl, level as i64 - old_level as i64);
            if !txt.ends_with('\n') {
                txt.push('\n');
            }
            d.ins(p, &txt, &mut []);
            p += txt.len();
            p = empty_after(&mut d, p, props, blank);
            if !d.at_heading(p) {
                p = d.next_heading(p);
            }
            beg = b0;
            end = if p >= d.t.len() { p } else { p - 1 };
            kill0 = origin;
            kill1 = p;
        }
    }
    // org-capture--position-cursor: the first `%?` taken out, the caret there
    let mut caret = beg;
    let mut end = end;
    if let Some(k) = d.t[beg..end.max(beg)].find("%?") {
        let at = beg + k;
        d.del(at, at + 2, &mut [&mut end, &mut kill1]);
        caret = at;
    }
    let narrow = (beg, end.max(beg));
    Ok(Plan { rel: path, new_file, edits: d.edits, text: d.t, caret, narrow, kill: (kill0, kill1), pos: pt, id })
}

/// org-store-link's link to a note (and its heading) as a note at `to` links to it: `[[file:PATH::*H][H]]`, the
/// path from `to`'s folder.
fn annotation_for(src: &(String, Option<String>), to: &str) -> String {
    let from = to.rsplit_once('/').map_or("", |(d, _)| d);
    let mut up = from.split('/').filter(|x| !x.is_empty()).collect::<Vec<_>>();
    let mut down: Vec<&str> = src.0.split('/').collect();
    while !up.is_empty() && down.len() > 1 && up[0] == down[0] {
        up.remove(0);
        down.remove(0);
    }
    let path = format!("{}{}", "../".repeat(up.len()), down.join("/"));
    match &src.1 {
        Some(h) => format!("[[file:{path}::*{h}][{h}]]"),
        None => format!("[[file:{path}]]"),
    }
}

/// org-capture-empty-lines-after at `p`: the empty lines after it taken out, then `:empty-lines-after` of them; `p`
/// (before them).
fn empty_after(d: &mut Doc, p: usize, props: &CapProps, blank: crate::orgline::BlankBefore) -> usize {
    let n = props.empty_after.or(props.empty_lines).unwrap_or(0);
    let p = d.back_over_empty(p, blank);
    loop {
        let le = d.line_end(p);
        if le < d.t.len() && d.t[p..le].bytes().all(|c| c == b' ' || c == b'\t') {
            d.del(p, le + 1, &mut []);
        } else {
            break;
        }
    }
    d.ins(p, &"\n".repeat(n), &mut []);
    p
}

/// A line's heading level (0 for none).
fn heading_level(l: &str) -> usize {
    let n = l.bytes().take_while(|&c| c == b'*').count();
    if n > 0 && l.as_bytes().get(n) == Some(&b' ') {
        n
    } else {
        0
    }
}

/// Every heading of `t` moved `by` levels (none below 1).
fn shift_levels(t: &str, by: i64) -> String {
    if by == 0 {
        return t.to_string();
    }
    t.split_inclusive('\n')
        .map(|l| {
            let n = heading_level(l);
            if n == 0 {
                l.to_string()
            } else {
                let m = (n as i64 + by).max(1) as usize;
                format!("{}{}", "*".repeat(m), &l[n..])
            }
        })
        .collect()
}

// ---- the capture in Grimacs ----

/// What C-c C-c does after a template's capture (org-roam's `:finalize`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Fin {
    /// M-x org-roam-capture and the dailies: back to the buffer the capture started in
    #[default]
    Back,
    /// C-c n f: the note stays in front
    FindFile,
    /// C-c n i: the link put in that buffer over from..to, with its description
    InsertLink(String, usize, usize, String),
}

/// A template's capture buffer (Capture.tpl): what C-c C-c and C-c C-k do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CapDone {
    pub fin: Fin,
    /// the buffer the capture started in
    pub back: String,
    pub new_file: bool,
    /// what C-c C-k takes out of a note that was there, and the text's length then (what is typed since grows it)
    pub kill: (usize, usize),
    pub len0: usize,
    /// :jump-to-captured: C-c C-c leaves the note in front at what was captured
    pub jump: bool,
}

/// A capture under way: how it was asked for, its templates, the one chosen, and what its expansion has so far.
#[derive(Clone, Debug, Default)]
pub(crate) struct Run {
    pub fin: Fin,
    pub daily: bool,
    pub goto: bool,
    pub tpls: Vec<CapTemplate>,
    pub body: Option<CapBody>,
    /// M-x org-roam-capture on a node that is there: its file and place
    pub node: Option<(String, usize)>,
    pub ctx: Ctx,
    pub origin: String,
}

/// What the minibuffer asks for a capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CapAsk {
    /// M-x org-roam-capture's node
    Node,
    /// the template menu (org-mks)
    Menu,
    /// `${key}`
    Field(String),
    /// `%^{prompt}`: its default
    Prompt(Option<String>),
    /// `%^t` and the others: with a time, inactive
    Stamp(bool, bool),
    /// a daily note's date: goto (else capture)
    Daily(bool),
}

/// The calendar shown over a date question.
#[derive(Clone, Debug, Default)]
pub(crate) struct Cal {
    /// the middle month of the three shown
    pub month: (i32, u8),
    pub sel: CivilDate,
    pub today: CivilDate,
    /// the days with a daily note (sorted)
    pub marked: Vec<CivilDate>,
    /// org-read-date-prefer-future (the dailies': nil)
    pub future: bool,
    /// `.` at the prompt's end goes to today: Org's prompt (in English, as Emacs has it) is `^[^:]+: `, one colon
    /// only (not org-roam's dailies' prompts, nor a date with a time)
    pub dot_today: bool,
    /// the day cells as drawn, for a move's two
    cells: Vec<(CivilDate, Rect)>,
}

/// The template menu's keys typed so far, its message (a key that picks nothing, a scroll past an end), and its
/// first line shown when it is taller than the screen.
#[derive(Clone, Debug, Default)]
pub(crate) struct Menu {
    pub prefix: String,
    pub msg: String,
    pub top: usize,
}

/// A prefix argument being typed (C-u, C-u 3, M-3, M--), and whether a command's keys have started since.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Count {
    pub n: i64,
    pub digits: bool,
    pub neg: bool,
    pub cu: u32,
    pub armed: bool,
}

impl Count {
    /// prefix-numeric-value
    pub fn value(&self) -> i64 {
        match (self.digits, self.neg) {
            (true, false) => self.n,
            (true, true) => -self.n,
            (false, true) => -1,
            (false, false) => 4i64.pow(self.cu.min(8)),
        }
    }
}

/// The capture's state in GrimacsState.
#[derive(Default)]
pub(crate) struct CapState {
    pub(crate) run: Option<Run>,
    pub(crate) menu: Option<Menu>,
    pub(crate) cal: Option<Cal>,
    pub(crate) count: Option<Count>,
    /// the daily notes as last listed: the index's generation and the folder they are of
    days: Option<(u32, String, std::rc::Rc<Vec<String>>)>,
    /// the menu card's rows' keys (a tap's arg is the row)
    keys: Vec<String>,
    /// the menu's lines the card shows when it is taller than the screen (0: it shows them all), and the rows as
    /// drawn
    menu_rows: usize,
    shown: Vec<String>,
}

/// The init file's templates for C-c n f, C-c n i and M-x org-roam-capture (None: Grimacs's own).
fn templates(a: &mut App) -> Option<Vec<CapTemplate>> {
    st(a).config.vars.capture_templates.clone()
}

/// The dailies' templates: the init file's, else org-roam's default.
fn daily_templates(a: &mut App) -> Vec<CapTemplate> {
    st(a).config.vars.dailies_templates.clone().unwrap_or_else(default_dailies)
}

/// A capture's context taken where it starts: the time, a new id, the selection, the clipboards, the note and the
/// heading at the caret (`%a`).
fn ctx_here(a: &mut App, title: &str, t: i64) -> Ctx {
    let full_name = st(a).config.vars.full_name.clone();
    let b = cur(a);
    let (s0, s1) = b.doc.buf.selection();
    let initial = b.doc.buf.text()[s0..s1].to_string();
    let src = (b.kind == Kind::File && b.doc.dialect == Dialect::Org).then(|| b.loc.rel().map(str::to_string)).flatten().map(|rel| {
        let text = b.doc.buf.text();
        let d = Doc { t: text.to_string(), edits: Vec::new() };
        let h = d.back_to_heading(b.doc.buf.caret()).map(|ls| heading_title(&text[ls..d.line_end(ls)]).to_string());
        (rel, h)
    });
    let file = b.loc.rel().and_then(crate::roam::roam_abs_of).unwrap_or_default();
    Ctx {
        t,
        title: title.to_string(),
        id: crate::roamid::new_id(),
        full_name,
        initial,
        kill: crate::keyboard::keyboard_clipboard(),
        clip: crate::light::sys_clipboard_text().unwrap_or_default(),
        file,
        src,
        ..Default::default()
    }
}

/// C-c n f's and C-c n i's new node through the init file's templates: false when it sets none (Grimacs's own
/// template makes it).
pub(crate) fn create(a: &mut App, title: &str, fin: Fin) -> bool {
    let Some(tpls) = templates(a) else { return false };
    let ctx = ctx_here(a, title, crate::light::sys_wall_clock());
    let origin = cur(a).name.clone();
    start(a, Run { fin, tpls, ctx, origin, ..Default::default() });
    true
}

/// One template: used; several: the menu (org-capture-select-template).
fn start(a: &mut App, run: Run) {
    let n = run.tpls.len();
    st(a).cap.run = Some(run);
    if n == 1 {
        choose(a, 0);
    } else {
        st(a).cap.menu = Some(Menu::default());
        menu_open(a);
    }
}

fn choose(a: &mut App, i: usize) {
    let Some(run) = st(a).cap.run.as_mut() else { return };
    run.body = run.tpls.get(i).and_then(|t| t.body.clone());
    if run.body.is_none() {
        st(a).cap.run = None;
        // TRANSLATORS: Grimacs's capture template menu when the key typed names no template (Org's words). About
        // 600 px at 44 px.
        echo(a, tr("No entry available"));
        return;
    }
    step(a);
}

/// The notes as a capture reads them: a buffer's text, else the file's; nodes from the index.
struct Live<'a>(&'a g::GrimacsState);

impl Target for Live<'_> {
    fn text(&self, rel: &str) -> Option<String> {
        if let Some(b) = self.0.bufs.iter().find(|b| b.kind == Kind::File && b.loc.rel() == Some(rel)) {
            return Some(b.doc.buf.text().to_string());
        }
        let abs = crate::roam::roam_abs_of(rel)?;
        let bytes = read_file_max(&abs, crate::textedit::TEXT_MAX)?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn node(&self, name: &str) -> Option<(String, usize)> {
        let n = crate::roam::roam_node(name).or_else(|| crate::roam::roam_resolve_title(name))?;
        Some((n.file, n.pos))
    }
}

/// The capture taken as far as its answers go: the next question asked, or it is made.
fn step(a: &mut App) {
    let Some(run) = st(a).cap.run.clone() else { return };
    let Some(body) = run.body.as_ref() else { return };
    let s = st(a);
    let how = PlanIn { dir: if run.daily { s.config.vars.dailies_dir.clone() } else { String::new() }, node: run.node.clone(), goto: run.goto, blank: s.config.vars.new_entry_blank };
    let r = plan(body, &run.ctx, &how, &Live(s));
    match r {
        Ok(p) => {
            st(a).cap.run = None;
            make(a, run, p);
        }
        Err(Need::Field(k, d)) => {
            let p = format!("{k}: ");
            crate::grimacscmd::open_mini(a, Ask::Cap(CapAsk::Field(k)), &p, d.as_deref().unwrap_or(""), Vec::new(), false);
        }
        Err(Need::Prompt(p, d, comps)) => {
            let mut rows: Vec<String> = d.iter().cloned().collect();
            rows.extend(comps.into_iter().filter(|c| Some(c) != d.as_ref()));
            let cands = rows.into_iter().enumerate().map(|(i, text)| crate::grimacsmini::Cand { text, note: String::new(), arg: i }).collect();
            crate::grimacscmd::open_mini(a, Ask::Cap(CapAsk::Prompt(d)), &p, "", cands, true);
        }
        Err(Need::Date(time, inactive, prompt)) => {
            let t = run.ctx.t;
            date_open(a, CapAsk::Stamp(time, inactive), prompt.as_deref(), t, true, time);
        }
        Err(Need::Refused(msg)) => {
            st(a).cap.run = None;
            echo(a, &msg);
        }
    }
}

/// A new note written (its folders made), the index told.
fn write_note(rel: &str, text: &str) -> bool {
    if crate::roam::roam_dir_ensure().is_err() {
        return false;
    }
    if let Some((dir, _)) = rel.rsplit_once('/') {
        if crate::roam::roam_mkdirs(dir).is_err() {
            return false;
        }
    }
    if crate::roamid::write_new(rel, text).is_err() {
        return false;
    }
    crate::roam::roam_note_saved(rel, text);
    true
}

/// The plan carried out: the note made or changed, then a capture buffer narrowed to what was put in (with
/// :immediate-finish, finished at once; a goto: the note shown at its place).
fn make(a: &mut App, run: Run, p: Plan) {
    use crate::grimacscmd::{visit, Place};
    let props = run.body.as_ref().map(|b| b.props.clone()).unwrap_or_default();
    let at = if run.goto { p.pos } else { p.caret };
    if p.new_file {
        if !write_note(&p.rel, &p.text) {
            echo(a, tr("Couldn't make note."));
            return;
        }
        if !visit(a, &p.rel, Place::At(at)) {
            return;
        }
    } else {
        if !visit(a, &p.rel, Place::Keep) {
            return;
        }
        if let Some(e) = one_edit(cur(a).doc.buf.text(), &p.text) {
            // (the plan's edits, one after another, as the one change they make: one undo step)
            if !g::may_edit(a) || !textdoc_edits(&mut cur(a).doc, &[e], now_ms()) {
                return;
            }
            g::after(a, Did::Edited);
        }
        let n = cur(a).doc.buf.len();
        cur(a).doc.buf.set_caret(at.min(n), false);
    }
    if run.goto {
        g::redraw(a);
        return;
    }
    let i = st(a).cur;
    let insert = match &run.fin {
        Fin::InsertLink(name, s0, s1, desc) => Some((name.clone(), *s0, *s1, desc.clone())),
        _ => None,
    };
    let done = CapDone { fin: run.fin.clone(), back: run.origin.clone(), new_file: p.new_file, kill: p.kill, len0: p.text.len(), jump: props.jump_to_captured };
    let c = Capture { id: p.id.clone(), title: run.ctx.title.clone(), insert, tpl: Some(Box::new(done)) };
    if props.immediate_finish {
        if !p.new_file {
            crate::grimacscmd::save_quiet(a, i);
        }
        finish(a, c);
        return;
    }
    if !props.unnarrowed {
        cur(a).doc.buf.set_narrow(Some(p.narrow));
    }
    st(a).bufs[i].capture = Some(c);
    g::redraw(a);
}

/// The one edit that makes `old` into `new` (what they start and end with kept), None when they are the same.
fn one_edit(old: &str, new: &str) -> Option<TextEdit> {
    if old == new {
        return None;
    }
    let (o, n) = (old.as_bytes(), new.as_bytes());
    let mut pre = o.iter().zip(n).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(pre) || !new.is_char_boundary(pre) {
        pre -= 1;
    }
    let max = (o.len() - pre).min(n.len() - pre);
    let mut suf = o.iter().rev().zip(n.iter().rev()).take(max).take_while(|(x, y)| x == y).count();
    while !old.is_char_boundary(o.len() - suf) || !new.is_char_boundary(n.len() - suf) {
        suf -= 1;
    }
    Some(TextEdit { at: pre, del: o.len() - suf - pre, ins: new[pre..n.len() - suf].to_string() })
}

/// C-c C-c in a template's capture buffer (saved by then), and :immediate-finish: widened, then org-roam's
/// finalize: the note stays (C-c n f), the link put in (C-c n i), or back to where the capture started.
pub(crate) fn finish(a: &mut App, c: Capture) {
    let Some(t) = c.tpl else { return };
    cur(a).doc.buf.set_narrow(None);
    if t.jump {
        let at = t.kill.0.min(cur(a).doc.buf.len());
        cur(a).doc.buf.set_caret(at, false);
        g::redraw(a);
        return;
    }
    match t.fin {
        Fin::FindFile => g::redraw(a),
        Fin::InsertLink(name, s0, s1, desc) => {
            let Some(j) = g::buf_index(a, &name) else { return g::redraw(a) };
            crate::grimacscmd::show(a, j);
            let d = cur(a).doc.dialect;
            let link = crate::notelink::link_text(&crate::notelink::LinkTo::Node(c.id), &desc, d);
            let n = cur(a).doc.buf.len();
            if g::may_edit(a) && textdoc_replace(&mut cur(a).doc, s0.min(n), s1.min(n), &link, now_ms()) {
                g::after(a, Did::Edited);
            }
        }
        Fin::Back => match g::buf_index(a, &t.back) {
            Some(j) => crate::grimacscmd::show(a, j),
            None => g::redraw(a),
        },
    }
}

/// C-c C-k in a template's capture buffer on a note that was there before: what was put in taken out again (and
/// the note saved, as org-capture does), back to where the capture started. False for a new note's capture (its
/// file deleted, as Grimacs's own capture does).
pub(crate) fn abort(a: &mut App, i: usize) -> bool {
    let Some(c) = st(a).bufs[i].capture.clone() else { return false };
    let Some(t) = c.tpl else { return false };
    if t.new_file {
        return false;
    }
    let b = &mut st(a).bufs[i];
    b.capture = None;
    b.doc.buf.set_narrow(None);
    let n = b.doc.buf.len();
    let grown = n.saturating_sub(t.len0);
    let (k0, k1) = (t.kill.0.min(n), (t.kill.1 + grown).min(n));
    if k1 > k0 && !b.doc.readonly && textdoc_replace(&mut b.doc, k0, k1, "", now_ms()) {
        g::after(a, Did::Edited);
    }
    crate::grimacscmd::save_quiet(a, i);
    match g::buf_index(a, &t.back) {
        Some(j) => crate::grimacscmd::show(a, j),
        None => g::redraw(a),
    }
    echo(a, tr("Capture aborted"));
    true
}

// ---- the commands ----

/// The capture's and the dailies' commands (grimacscmd::run asks here first): false for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    let now = crate::light::sys_wall_clock();
    match c {
        Cmd::Capture => {
            if templates(a).is_none() {
                return false;
            }
            crate::grimacscmd::open_mini(a, Ask::Cap(CapAsk::Node), tr("Node: "), "", Vec::new(), true);
            crate::grimacscmd::node_cands(a);
        }
        Cmd::DailyToday => {
            take_count(a);
            daily(a, now, true);
        }
        Cmd::DailyCapture => {
            let goto = take_count(a).is_some();
            daily(a, now, goto);
        }
        Cmd::DailyYesterday | Cmd::DailyTomorrow | Cmd::DailyCaptureYesterday | Cmd::DailyCaptureTomorrow => {
            let k = take_count(a).map_or(1, |c| c.value());
            let back = matches!(c, Cmd::DailyYesterday | Cmd::DailyCaptureYesterday);
            let days = if back { -k } else { k };
            daily(a, now + days * 86400, matches!(c, Cmd::DailyYesterday | Cmd::DailyTomorrow));
        }
        Cmd::DailyGotoDate => {
            take_count(a);
            date_open(a, CapAsk::Daily(true), None, now, false, false);
        }
        Cmd::DailyCaptureDate => {
            let goto = take_count(a).is_some();
            date_open(a, CapAsk::Daily(goto), None, now, false, false);
        }
        Cmd::DailyNext | Cmd::DailyPrev => {
            let k = take_count(a).map_or(1, |c| c.value());
            daily_step(a, if c == Cmd::DailyPrev { -k } else { k });
        }
        Cmd::DailyFindDirectory => {
            take_count(a);
            let dir = st(a).config.vars.dailies_dir.clone();
            let _ = crate::roam::roam_dir_ensure().and_then(|_| crate::roam::roam_mkdirs(&dir));
            crate::dread::dread_open_notes(a, &dir);
        }
        _ => return false,
    }
    true
}

/// A daily note's capture for the day of `t` (org-roam-dailies--capture): its templates, the time `t`.
fn daily(a: &mut App, t: i64, goto: bool) {
    let tpls = daily_templates(a);
    let ctx = ctx_here(a, "", t);
    let origin = cur(a).name.clone();
    start(a, Run { daily: true, goto, tpls, ctx, origin, ..Default::default() });
}

/// org-roam-dailies--list-files: the index's notes inside the dailies' folder, made again only when the index
/// moved.
pub(crate) fn dailies(a: &mut App) -> std::rc::Rc<Vec<String>> {
    if !crate::roam::roam_complete() && !crate::roam::roam_warm() {
        crate::roam::roam_sync_now(300);
    }
    let dir = st(a).config.vars.dailies_dir.clone();
    let gen = crate::roam::roam_generation();
    if let Some((g0, d0, v)) = &st(a).cap.days {
        if *g0 == gen && *d0 == dir {
            return v.clone();
        }
    }
    let v = std::rc::Rc::new(daily_list(&dir, crate::roam::roam_files().into_iter().map(|(r, _)| r)));
    st(a).cap.days = Some((gen, dir, v.clone()));
    v
}

/// The daily notes among `files` (relative to Notes): inside `dir`, `.org` and `.md`, no auto-save, backup or dot
/// file; in directory-files-recursively's order (a folder's folders' notes before its own, each sorted).
pub fn daily_list(dir: &str, files: impl Iterator<Item = String>) -> Vec<String> {
    let pre = format!("{dir}/");
    let mut v: Vec<String> = files
        .filter(|r| {
            let name = r.rsplit('/').next().unwrap_or(r);
            let ext = name.rsplit_once('.').map_or("", |(_, e)| e);
            r.starts_with(&pre) && (ext == "org" || ext == "md") && !name.starts_with('.') && !name.starts_with('#') && !name.ends_with('~')
        })
        .collect();
    v.sort_by(|x, y| {
        let (xs, ys): (Vec<&str>, Vec<&str>) = (x.split('/').collect(), y.split('/').collect());
        for k in 0..xs.len().min(ys.len()) {
            if xs[k] == ys[k] {
                continue;
            }
            return match (k + 1 < xs.len(), k + 1 < ys.len()) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                (true, true) => format!("{}/", xs[k]).cmp(&format!("{}/", ys[k])),
                (false, false) => xs[k].cmp(ys[k]),
            };
        }
        xs.len().cmp(&ys.len())
    });
    v
}

/// The date a daily note's name has (org-roam-dailies-calendar--file-to-date: the first YYYY-MM-DD in it).
pub fn date_of_name(rel: &str) -> Option<CivilDate> {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let b = name.as_bytes();
    (0..b.len().saturating_sub(9)).find_map(|i| {
        let w = &b[i..i + 10];
        let ok = w.iter().enumerate().all(|(k, c)| if k == 4 || k == 7 { *c == b'-' } else { c.is_ascii_digit() });
        if !ok {
            return None;
        }
        let n = |r: std::ops::Range<usize>| std::str::from_utf8(&w[r]).ok()?.parse::<u32>().ok();
        let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
        civil_valid(y as i32, m, d).then_some(CivilDate { y: y as i32, m: m as u8, d: d as u8 })
    })
}

/// org-roam-dailies-goto-next-note (negative: previous) from the daily note in front.
fn daily_step(a: &mut App, n: i64) {
    let dir = st(a).config.vars.dailies_dir.clone();
    let rel = if cur(a).kind == Kind::File { cur(a).loc.rel().map(str::to_string) } else { None };
    let Some(rel) = rel.filter(|r| r.starts_with(&format!("{dir}/"))) else {
        // TRANSLATORS: Grimacs's echo area for C-c n d f and C-c n d b outside a daily note (org-roam's words).
        // About 600 px at 44 px.
        echo(a, tr("Not in a daily-note"));
        return;
    };
    let list = dailies(a);
    let Some(pos) = list.iter().position(|r| *r == rel) else {
        // TRANSLATORS: Grimacs's echo area for C-c n d f in a daily note the notes' index does not have yet
        // (org-roam's words). One line of about 1500 px at 44 px.
        echo(a, tr("Can't find current note file - have you saved it yet?"));
        return;
    };
    if n >= 0 && pos + 1 == list.len() {
        // TRANSLATORS: Grimacs's echo area for C-c n d f on the newest daily note (org-roam's words). About 600 px.
        echo(a, tr("Already at newest note"));
        return;
    }
    if n < 0 && pos == 0 {
        // TRANSLATORS: Grimacs's echo area for C-c n d b on the oldest daily note (org-roam's words). About 600 px.
        echo(a, tr("Already at oldest note"));
        return;
    }
    let to = (pos as i64 + n).clamp(0, list.len() as i64 - 1) as usize;
    let r = list[to].clone();
    crate::grimacscmd::visit(a, &r, crate::grimacscmd::Place::Keep);
}

// ---- the prefix argument (C-u, M-3) ----

/// C-u, M-0..M-9 and M-- typed as Emacs's prefix argument (where the keymaps leave them unbound, and evil mode is
/// not in normal state), digits and `-` after them; the dailies' commands take it. True when the key was one.
pub(crate) fn count_key(a: &mut App, ch: &str) -> bool {
    let s = st(a);
    if s.evil.on && s.evil.state != crate::grimacsevil::State::Insert {
        s.cap.count = None;
        return false;
    }
    if let Some(c) = s.cap.count {
        if c.armed {
            if !s.prefix.is_empty() {
                return false;
            }
            s.cap.count = None;
        }
    }
    // (the *org-roam* buffer's magit-section-mode-map binds M-1 to M-4, magit-section-show-level-N-all: no prefix
    // argument there, as in Emacs; M-0, M-5 to M-9, M-- and C-u stay one)
    let free = |a: &mut App, k: &str| {
        crate::grimacsrun::lookup(a, k) == crate::grimacsinit::Found::Undefined
            && !(cur(a).kind == Kind::OrgRoam && matches!(k, "M-1" | "M-2" | "M-3" | "M-4"))
    };
    let digit = |k: &str| k.len() == 1 && k.as_bytes()[0].is_ascii_digit();
    let meta = ch.strip_prefix("M-").filter(|k| digit(k) || *k == "-");
    let idle = st(a).prefix.is_empty();
    let c = match st(a).cap.count {
        None if !idle => return false,
        None => {
            if ch == "C-u" && free(a, ch) {
                Count { cu: 1, ..Default::default() }
            } else if let Some(k) = meta.filter(|_| free(a, ch)) {
                if k == "-" {
                    Count { neg: true, ..Default::default() }
                } else {
                    Count { n: k.parse().unwrap_or(0), digits: true, ..Default::default() }
                }
            } else {
                return false;
            }
        }
        Some(mut c) => {
            let k = meta.unwrap_or(ch);
            if digit(k) {
                c.n = (c.n * 10 + k.parse::<i64>().unwrap_or(0)).min(999_999);
                c.digits = true;
            } else if k == "-" && !c.digits && !c.neg {
                c.neg = true;
            } else if ch == "C-u" && !c.digits && !c.neg {
                c.cu += 1;
            } else {
                c.armed = true;
                st(a).cap.count = Some(c);
                return false;
            }
            c
        }
    };
    st(a).cap.count = Some(c);
    st(a).echo = match (c.digits, c.neg) {
        (true, _) => format!("C-u {}{}-", if c.neg { "-" } else { "" }, c.n),
        (false, true) => "C-u --".to_string(),
        (false, false) => format!("{}-", vec!["C-u"; c.cu.max(1) as usize].join(" ")),
    };
    true
}

/// The prefix argument given to the command running, taken (None: none).
fn take_count(a: &mut App) -> Option<Count> {
    st(a).cap.count.take()
}

// ---- the minibuffer's answers ----

/// A capture question answered (grimacscmd::answer).
pub(crate) fn answer(a: &mut App, q: CapAsk, e: crate::grimacsmini::MiniEnd) {
    use crate::grimacsmini::MiniEnd;
    let text = match &e {
        MiniEnd::Pick(_, t) | MiniEnd::Create(t) | MiniEnd::Input(t) => t.clone(),
        _ => String::new(),
    };
    match q {
        CapAsk::Node => {
            let Some(tpls) = templates(a) else { return };
            let node = match e {
                MiniEnd::Pick(i, _) => match st(a).cands.get(i).map(|c| c.kind.clone()) {
                    Some(crate::roam::CandidateKind::Node { id, .. }) => crate::roam::roam_node(&id),
                    _ => None,
                },
                _ => None,
            };
            let title = node.as_ref().map_or(text.trim().to_string(), |n| n.title.clone());
            if title.is_empty() {
                return;
            }
            let mut ctx = ctx_here(a, &title, crate::light::sys_wall_clock());
            if let Some(n) = &node {
                ctx.id = n.id.clone();
                ctx.fields = node_fields(n);
            }
            let origin = cur(a).name.clone();
            let node = node.map(|n| (n.file, n.pos));
            start(a, Run { tpls, ctx, origin, node, ..Default::default() });
        }
        CapAsk::Menu => menu_pick(a, &text),
        CapAsk::Field(k) => {
            if let Some(r) = st(a).cap.run.as_mut() {
                r.ctx.fields.push((k, text));
            }
            step(a);
        }
        CapAsk::Prompt(_) => {
            if let Some(r) = st(a).cap.run.as_mut() {
                r.ctx.answers.push(text);
            }
            step(a);
        }
        CapAsk::Stamp(..) | CapAsk::Daily(_) => date_answer(a, q, &text),
    }
}

/// C-g on a capture question: the capture dropped. True when it said so itself (the menu's "Abort").
pub(crate) fn quit(a: &mut App, q: &CapAsk) -> bool {
    let s = st(a);
    s.cap.run = None;
    s.cap.cal = None;
    if s.cap.menu.take().is_some() && *q == CapAsk::Menu {
        echo(a, tr("Abort"));
        return true;
    }
    false
}

/// The on-screen keyboard's input changed: the menu takes the key typed; a date question's calendar follows what
/// is typed.
pub(crate) fn mini_changed(a: &mut App) {
    match st(a).ask.clone() {
        Ask::Cap(CapAsk::Menu) => {
            let k = st(a).mini.input.text().chars().next();
            st(a).mini.input = crate::textedit::TextBuf::new("");
            if let Some(k) = k {
                menu_key(a, &k.to_string());
            }
        }
        // (as org-read-date-display: the calendar stays, the answer shows after the input)
        Ask::Cap(CapAsk::Stamp(..) | CapAsk::Daily(_)) => date_shown(a),
        _ => {}
    }
}

/// A paired keyboard's key on a capture question before the minibuffer takes it: the menu's keys, the calendar's
/// moves. True when taken.
pub(crate) fn mini_key(a: &mut App, ch: &str) -> bool {
    match st(a).ask {
        Ask::Cap(CapAsk::Menu) => {
            if ch == "C-g" || ch == "ESC" {
                return false;
            }
            menu_key(a, ch);
            true
        }
        Ask::Cap(CapAsk::Stamp(..) | CapAsk::Daily(_)) => cal_key(a, ch),
        _ => false,
    }
}

// ---- the template menu (org-mks) ----

fn menu_open(a: &mut App) {
    // TRANSLATORS: Grimacs's prompt under the capture template menu (Org's words, org-mks): a key picks a
    // template. About 500 px at 44 px.
    crate::grimacscmd::open_mini(a, Ask::Cap(CapAsk::Menu), tr("Template key: "), "", Vec::new(), false);
}

/// The menu's lines as org-mks writes them for the keys typed so far, each with the key it picks (None for the
/// title, its rule, the blank line and the dashes).
fn menu_lines(tpls: &[CapTemplate], prefix: &str) -> Vec<(String, Option<String>)> {
    // TRANSLATORS: the title of Grimacs's capture template menu (Org's words, org-capture-select-template). About
    // 700 px at 44 px.
    let title = tr("Select a capture template");
    let mut v = vec![(title.to_string(), None), ("=".repeat(25), None), (String::new(), None)];
    let lead = if prefix.is_empty() { String::new() } else { format!("{prefix} ") };
    for t in tpls {
        let Some(rest) = t.keys.strip_prefix(prefix) else { continue };
        let mut it = rest.chars();
        let (Some(k), None) = (it.next(), it.next()) else { continue };
        let line = if t.body.is_none() { format!("{lead}[{k}]...  {}...", t.desc) } else { format!("{lead}[{k}]     {}", t.desc) };
        v.push((line, Some(k.to_string())));
    }
    v.push(("-".repeat(79), None));
    // TRANSLATORS: a row of Grimacs's capture template menu (Org's words): C opens the init file, where the
    // templates are set. About 1100 px at 44 px.
    v.push((format!("[C]     {}", tr("Customize org-capture-templates")), Some("C".into())));
    // TRANSLATORS: the last row of Grimacs's capture template menu, and the echo area after it closes with q or
    // C-g (Org's word). One short word.
    v.push((format!("[q]     {}", tr("Abort")), Some("q".into())));
    v
}

/// A key at the menu (org-mks): a group's key shows its templates, a template's key starts it, C opens the init
/// file, q aborts; another key is said to pick nothing.
fn menu_key(a: &mut App, ch: &str) {
    let Some(tpls) = st(a).cap.run.as_ref().map(|r| r.tpls.clone()) else { return };
    let Some(menu) = st(a).cap.menu.clone() else { return };
    let lines = menu_lines(&tpls, &menu.prefix);
    let rows = st(a).cap.menu_rows;
    if rows > 0 && matches!(ch, "C-n" | "C-p" | "C-v" | "M-v") {
        // (org-mks with lines out of sight: org-scroll, a line or a screen less two lines, "End of buffer" and
        // "Beginning of buffer" at the ends)
        let (len, top) = (lines.len(), menu.top);
        let page = rows.saturating_sub(2).max(1);
        let end = top + rows >= len;
        let (top, msg) = match ch {
            "C-n" if !end => (top + 1, String::new()),
            "C-v" if !end => ((top + page).min(len - rows), String::new()),
            "C-p" | "M-v" if top > 0 => (if ch == "C-p" { top - 1 } else { top.saturating_sub(page) }, String::new()),
            // TRANSLATORS: Grimacs's capture template menu scrolled past its last line (Emacs's words). About 500
            // px at 44 px.
            "C-n" | "C-v" => (top, tr("End of buffer").to_string()),
            _ => (top, tr("Beginning of buffer").to_string()),
        };
        st(a).cap.menu = Some(Menu { top, msg, ..menu });
        g::redraw_over(a, false);
        return;
    }
    if !lines.iter().any(|(_, k)| k.as_deref() == Some(ch)) {
        // (a control key as Emacs shows its character: C-n is ^N)
        let shown = match ch.strip_prefix("C-").map(str::as_bytes) {
            Some(&[c]) if c.is_ascii_lowercase() => format!("^{}", c.to_ascii_uppercase() as char),
            _ => ch.to_string(),
        };
        // TRANSLATORS: Grimacs's capture template menu when a key picks nothing (Org's words): %s the key. About
        // 600 px at 44 px.
        let msg = cformat!(tr("Invalid key: `%s'"), shown.as_str());
        st(a).cap.menu = Some(Menu { msg, ..menu });
        g::redraw_over(a, false);
        return;
    }
    let keys = format!("{}{ch}", menu.prefix);
    if tpls.iter().any(|t| t.keys == keys && t.body.is_none()) {
        st(a).cap.menu = Some(Menu { prefix: keys, ..Default::default() });
        g::redraw_over(a, false);
        return;
    }
    // (the menu's answer: menu_pick)
    crate::grimacscmd::mini_finish(a, crate::grimacsmini::MiniEnd::Input(keys));
}

/// The menu answered with a template's keys (or C, q, keys of none).
fn menu_pick(a: &mut App, keys: &str) {
    st(a).cap.menu = None;
    let at = st(a).cap.run.as_ref().and_then(|r| r.tpls.iter().position(|t| t.keys == keys));
    if let Some(i) = at {
        choose(a, i);
        return;
    }
    st(a).cap.run = None;
    match keys {
        "C" => crate::grimacscmd::run(a, Cmd::FindInit),
        "q" => echo(a, tr("Abort")),
        _ => echo(a, tr("No entry available")),
    }
}

/// A tap on the card: a menu row picks its key, a day of the calendar picks that day.
pub(crate) fn tap(a: &mut App, arg: i32) {
    match st(a).ask.clone() {
        Ask::Cap(CapAsk::Menu) => {
            if let Some(k) = st(a).cap.keys.get(arg as usize).cloned() {
                menu_key(a, &k);
            }
        }
        Ask::Cap(CapAsk::Stamp(..) | CapAsk::Daily(_)) => {
            let d = civil_from_days(arg as i64);
            if let Some(c) = st(a).cap.cal.as_mut() {
                c.sel = d;
            }
            crate::grimacscmd::mini_finish(a, crate::grimacsmini::MiniEnd::Input(civil_text(d)));
        }
        _ => {}
    }
}

// ---- the card: the menu's, the calendar's ----

/// The card over the body above the mode line while the menu or a date is asked (draw_overlays): drawn, its taps
/// handed to grimacs.rs; its rect (empty for none).
pub(crate) fn draw_card(a: &mut App) -> Rect {
    match st(a).ask {
        Ask::Cap(CapAsk::Menu) => draw_menu(a),
        Ask::Cap(CapAsk::Stamp(..) | CapAsk::Daily(_)) => draw_cal(a),
        _ => RECT_EMPTY,
    }
}

/// The card's rect for `rows` lines of `row_h` (as much as fits above the mode line, the minibuffer's rows and the
/// on-screen keyboard), and its inside.
fn card_rect(a: &mut App, rows: i32, row_h: i32) -> (Rect, Rect) {
    let s = st(a);
    let f = s.frame;
    let pad = ui_px(20.0);
    let mut bottom = f.mode.y - ui_px(14.0);
    if !rect_is_empty(s.mini_rect) {
        bottom = bottom.min(s.mini_rect.y - ui_px(8.0));
    }
    if s.mini.touch && s.mini.kb.open {
        bottom = bottom.min(s.mini.kb.area.y - ui_px(8.0));
    }
    let h = (rows * row_h + 2 * pad).min((bottom - f.body.y).max(row_h));
    let r = Rect::new(f.body.x, bottom - h, f.body.w, h);
    (r, Rect::new(r.x + pad, r.y + pad, r.w - 2 * pad, r.h - 2 * pad))
}

fn draw_menu(a: &mut App) -> Rect {
    let Some(tpls) = st(a).cap.run.as_ref().map(|r| r.tpls.clone()) else { return RECT_EMPTY };
    let menu = st(a).cap.menu.clone().unwrap_or_default();
    let mut lines = menu_lines(&tpls, &menu.prefix);
    let px = ui_text_size();
    let row_h = (px * 1.45) as i32;
    let (r, inner) = card_rect(a, lines.len() as i32, row_h);
    let fit = (inner.h / row_h).max(2) as usize;
    canvas_fill(&mut a.screen, r, 255);
    canvas_fill(&mut a.screen, Rect::new(r.x, r.y, r.w, ui_px(3.0).max(2)), 0);
    // (taller than the card: org-mks's header line, then the lines from the menu's top, scrolled by C-n, C-p,
    // C-v and M-v; a message shows on the header line)
    let shown: Vec<(String, Option<String>)> = if lines.len() > fit {
        let rows = fit - 1;
        let top = menu.top.min(lines.len() - rows);
        // TRANSLATORS: the first line of Grimacs's capture template menu when it is taller than the screen (Org's
        // words): its keys scroll it. About 1000 px at 44 px.
        let head = if menu.msg.is_empty() { tr("Use C-n, C-p, C-v, M-v to navigate.").to_string() } else { menu.msg.clone() };
        st(a).cap.menu_rows = rows;
        std::iter::once((head, None)).chain(lines[top..top + rows].iter().cloned()).collect()
    } else {
        st(a).cap.menu_rows = 0;
        if !menu.msg.is_empty() {
            lines[2].0 = menu.msg.clone();
        }
        lines
    };
    st(a).cap.shown = shown.iter().map(|(t, _)| t.clone()).collect();
    let (mut hits, mut keys) = (Vec::new(), Vec::new());
    for (k, (text, key)) in shown.iter().enumerate() {
        let row = Rect::new(inner.x, inner.y + k as i32 * row_h, inner.w, row_h);
        font_draw_left_name(&mut a.screen, FontFace::Fixed, px, row, text, 0);
        if let Some(key) = key {
            hits.push((row, keys.len() as i32));
            keys.push(key.clone());
        }
    }
    st(a).cap.keys = keys;
    g::cap_hits(a, &hits);
    r
}

// ---- the calendar ----

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The date question (org-read-date) with the calendar over it: `Date+time [today]: ` after the caller's prompt;
/// the days with a daily note marked.
fn date_open(a: &mut App, q: CapAsk, prompt: Option<&str>, t: i64, future: bool, time: bool) {
    let today = calendar_today();
    let shown = crate::grimacsinit::format_time(if time { "%Y-%m-%d %H:%M" } else { "%Y-%m-%d" }, t);
    let lead = match (&q, prompt) {
        (_, Some(p)) => format!("{p} "),
        // TRANSLATORS: Grimacs's prompt for a daily note's date (org-roam's words), before org-read-date's
        // "Date+time [...]: ". About 500 px at 44 px.
        (CapAsk::Daily(true), None) => format!("{} ", tr("Find daily-note: ")),
        // TRANSLATORS: Grimacs's prompt for the date a daily note's capture goes to (org-roam's words), before
        // org-read-date's "Date+time [...]: ". About 600 px at 44 px.
        (CapAsk::Daily(false), None) => format!("{} ", tr("Capture to daily-note: ")),
        _ => String::new(),
    };
    let p = format!("{lead}{}", cformat!(tr("Date+time [%s]: "), shown.as_str()));
    // (org-calendar-goto-today-or-insert-dot's looking-back "^[^:]+: ", on the prompt Emacs shows)
    let en = match (&q, prompt) {
        (_, Some(p)) => format!("{p} "),
        (CapAsk::Daily(true), None) => "Find daily-note:  ".to_string(),
        (CapAsk::Daily(false), None) => "Capture to daily-note:  ".to_string(),
        _ => String::new(),
    } + &format!("Date+time [{shown}]: ");
    let dot_today = en.strip_suffix(": ").is_some_and(|x| !x.is_empty() && !x.contains(':'));
    let marked = marked_days(a);
    st(a).cap.cal = Some(Cal { month: (today.y, today.m), sel: today, today, marked, future, dot_today, cells: Vec::new() });
    crate::grimacscmd::open_mini(a, Ask::Cap(q), &p, "", Vec::new(), false);
    date_shown(a);
}

/// org-read-date-display: the date the question would take now (what is typed, else the calendar's day) after the
/// input, `=> <2026-12-24 Thu>` (with the time when one is typed, or the question has one; in brackets when
/// inactive).
fn date_shown(a: &mut App) {
    let Some(cal) = st(a).cap.cal.as_ref() else { return };
    let (sel, today, future) = (cal.sel, cal.today, cal.future);
    let (d, time) = parse_date(st(a).mini.input.text(), today, future).unwrap_or((sel, None));
    let (with_time, inactive) = match st(a).ask {
        Ask::Cap(CapAsk::Stamp(t, i)) => (t, i),
        _ => (false, false),
    };
    let time = time.or_else(|| {
        let t = st(a).cap.run.as_ref().map_or_else(crate::light::sys_wall_clock, |r| r.ctx.t);
        let tm = crate::util::local_tm(t);
        with_time.then_some((tm.tm_hour as u8, tm.tm_min as u8))
    });
    let stamp = crate::grimacsagenda::stamp_text(&crate::grimacsagenda::Stamp { date: d, time, active: !inactive });
    st(a).mini.after = format!("=> {stamp}");
}

/// The days with a daily note, from the index (sorted).
fn marked_days(a: &mut App) -> Vec<CivilDate> {
    let mut v: Vec<CivilDate> = dailies(a).iter().filter_map(|r| date_of_name(r)).collect();
    v.sort();
    v.dedup();
    v
}

/// What is typed read as org-read-date reads it (grimacsagenda's subset: `2026-12-24`, `12-24`, `24`, `+3`, `-1`,
/// `+2w`, `fri`, `.`, a time `12:45`); the past taken unless `future` (org-read-date-prefer-future).
pub fn parse_date(input: &str, today: CivilDate, future: bool) -> Option<(CivilDate, Option<(u8, u8)>)> {
    let input = input.trim();
    if input.is_empty() {
        return None;
    }
    let (d, t) = crate::grimacsagenda::read_date(input, today, today)?;
    if future {
        return Some((d, t));
    }
    // (prefer-future nil: `12-01` this year's, `24` this month's, past or not)
    let w = input.split_whitespace().find(|w| !w.contains(':')).unwrap_or("");
    let num = |s: &str| s.parse::<u32>().ok().filter(|_| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()));
    let d = match w.split('-').collect::<Vec<_>>()[..] {
        [m, dd] => match (num(m), num(dd)) {
            (Some(m), Some(dd)) if civil_valid(today.y, m, dd) => CivilDate { y: today.y, m: m as u8, d: dd as u8 },
            _ => d,
        },
        [dd] if dd.len() <= 2 => match num(dd) {
            Some(dd) if (1..=31).contains(&dd) => CivilDate { y: today.y, m: today.m, d: (dd as u8).min(civil_days_in_month(today.y, today.m)) },
            _ => d,
        },
        _ => d,
    };
    Some((d, t))
}

/// A date question answered (typed, or the calendar's day): a stamp for `%^t`; a daily note's capture or goto.
fn date_answer(a: &mut App, q: CapAsk, text: &str) {
    let Some(cal) = st(a).cap.cal.take() else { return };
    let (d, time) = parse_date(text, cal.today, cal.future).unwrap_or((cal.sel, None));
    match q {
        CapAsk::Stamp(with_time, inactive) => {
            let Some(run) = st(a).cap.run.as_mut() else { return };
            let tm = crate::util::local_tm(run.ctx.t);
            let time = time.or(with_time.then_some((tm.tm_hour as u8, tm.tm_min as u8)));
            let s = crate::grimacsagenda::stamp_text(&crate::grimacsagenda::Stamp { date: d, time, active: !inactive });
            run.ctx.answers.push(s);
            step(a);
        }
        CapAsk::Daily(goto) => {
            // (org-read-date's time: that day at this time of day)
            let now = crate::light::sys_wall_clock();
            let mut t = now + (civil_days(d) - civil_days(cal.today)) * 86400;
            for _ in 0..3 {
                let tm = crate::util::local_tm(t);
                let got = CivilDate { y: tm.tm_year + 1900, m: (tm.tm_mon + 1) as u8, d: tm.tm_mday as u8 };
                if got == d {
                    break;
                }
                t += if got < d { 3600 } else { -3600 };
            }
            daily(a, t, goto);
        }
        _ => {}
    }
}

/// The calendar's keys, org-read-date-minibuffer-local-map's and no others (every other key is the minibuffer's,
/// as in Emacs): S-<left> and S-<right> a day, S-<up> and S-<down> a week, M-S-<left> and M-S-<right> a month,
/// M-S-<up> and M-S-<down> a year, `<` and `>` scroll a month, C-v and M-v three, C-. today, `.` today with the
/// caret right after a prompt of one colon (else it is typed: org-roam's dailies' prompts, a date with a time),
/// `!` (the diary's entries: Grimacs has no diary).
fn cal_key(a: &mut App, ch: &str) -> bool {
    let at_prompt = st(a).mini.input.caret() == 0;
    let Some((sel, today, dot)) = st(a).cap.cal.as_ref().map(|c| (c.sel, c.today, c.dot_today)) else { return false };
    let d = match ch {
        "S-<right>" => civil_add_days(sel, 1),
        "S-<left>" => civil_add_days(sel, -1),
        "S-<down>" => civil_add_days(sel, 7),
        "S-<up>" => civil_add_days(sel, -7),
        "M-S-<right>" => month_on(sel, 1),
        "M-S-<left>" => month_on(sel, -1),
        "M-S-<down>" => month_on(sel, 12),
        "M-S-<up>" => month_on(sel, -12),
        ">" => return cal_scroll(a, 1),
        "<" => return cal_scroll(a, -1),
        "C-v" => return cal_scroll(a, 3),
        "M-v" => return cal_scroll(a, -3),
        "." if at_prompt && dot => today,
        "C-." => today,
        "!" => return true,
        _ => return false,
    };
    cal_move(a, d);
    true
}

fn month_on(d: CivilDate, n: i32) -> CivilDate {
    let (y, m) = civil_add_months(d.y, d.m, n);
    CivilDate { y, m, d: d.d.min(civil_days_in_month(y, m)) }
}

/// calendar-scroll-left by `n` months: the day stays where it is when still shown, else today when shown, else the
/// first of the month at its place among the three; the card drawn again.
fn cal_scroll(a: &mut App, n: i32) -> bool {
    let Some(cal) = st(a).cap.cal.as_mut() else { return false };
    let offset = (cal.sel.y - cal.month.0) * 12 + cal.sel.m as i32 - cal.month.1 as i32;
    cal.month = civil_add_months(cal.month.0, cal.month.1, n);
    let shown = |d: CivilDate, m: (i32, u8)| (-1..=1).any(|k| civil_add_months(m.0, m.1, k) == (d.y, d.m));
    if !shown(cal.sel, cal.month) {
        cal.sel = if shown(cal.today, cal.month) {
            cal.today
        } else {
            let (y, m) = civil_add_months(cal.month.0, cal.month.1, offset);
            CivilDate { y, m, d: 1 }
        };
    }
    date_shown(a);
    g::redraw_over(a, false);
    true
}

/// The calendar's day moved to `d`: the two days that changed drawn again and refreshed alone (when `d`'s month is
/// not shown, the months scrolled to it: the card drawn again).
fn cal_move(a: &mut App, d: CivilDate) {
    let Some(cal) = st(a).cap.cal.as_mut() else { return };
    if cal.sel == d {
        return;
    }
    let old = cal.sel;
    cal.sel = d;
    if !(-1..=1).any(|k| civil_add_months(cal.month.0, cal.month.1, k) == (d.y, d.m)) {
        cal.month = (d.y, d.m);
        date_shown(a);
        g::redraw_over(a, false);
        return;
    }
    let cells: Vec<(CivilDate, Rect)> = cal.cells.iter().filter(|(c, _)| *c == old || *c == d).cloned().collect();
    date_shown(a);
    // (each day a refresh of its own: together with the echo row after the key they would be one tall rect)
    for (c, r) in cells {
        draw_day(a, c, r);
        app_invalidate(a, r, RefreshMode::Ui);
        app_flush(a);
    }
}

/// The calendar's sizes for a card `w` wide: a day's cell (width, height) and the text's size.
fn cal_metrics(w: i32) -> (i32, i32, f32) {
    let cw = (w / 23).max(8);
    let px = ui_text_size().min(cw as f32 / 1.35).max(8.0);
    (cw, (px * 1.45) as i32, px)
}

/// Emacs's calendar: three months side by side (the selected one in the middle), weeks from Sunday.
fn draw_cal(a: &mut App) -> Rect {
    let Some(cal) = st(a).cap.cal.clone() else { return RECT_EMPTY };
    let (cw, rh, px) = cal_metrics(st(a).frame.body.w - 2 * ui_px(20.0));
    let (r, inner) = card_rect(a, 8, rh);
    canvas_fill(&mut a.screen, r, 255);
    canvas_fill(&mut a.screen, Rect::new(r.x, r.y, r.w, ui_px(3.0).max(2)), 0);
    let total = 23 * cw;
    let x0 = inner.x + (inner.w - total).max(0) / 2;
    let (mut cells, mut hits) = (Vec::new(), Vec::new());
    for k in -1..=1 {
        let (y, m) = civil_add_months(cal.month.0, cal.month.1, k);
        let mx = x0 + (k + 1) * 8 * cw;
        let title = format!("{} {y}", MONTHS[(m - 1) as usize]);
        font_draw_centered(&mut a.screen, FontFace::Fixed, px, Rect::new(mx, inner.y, 7 * cw, rh), &title, 0);
        for (i, w) in ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"].iter().enumerate() {
            font_draw_centered(&mut a.screen, FontFace::Fixed, px, Rect::new(mx + i as i32 * cw, inner.y + rh, cw, rh), w, 0x50);
        }
        let lead = (civil_weekday(CivilDate { y, m, d: 1 }) as i32 + 1) % 7;
        for dd in 1..=civil_days_in_month(y, m) {
            let slot = lead + dd as i32 - 1;
            let cell = Rect::new(mx + (slot % 7) * cw, inner.y + (2 + slot / 7) * rh, cw, rh);
            let date = CivilDate { y, m, d: dd };
            cells.push((date, cell));
            hits.push((cell, civil_days(date) as i32));
        }
    }
    if let Some(c) = st(a).cap.cal.as_mut() {
        c.cells = cells.clone();
    }
    for (d, c) in cells {
        draw_day(a, d, c);
    }
    g::cap_hits(a, &hits);
    r
}

/// One day's cell: its number, bold with a daily note, underlined today, inverse when selected.
fn draw_day(a: &mut App, d: CivilDate, cell: Rect) {
    let Some(cal) = st(a).cap.cal.as_ref() else { return };
    let (sel, today, marked) = (cal.sel == d, cal.today == d, cal.marked.binary_search(&d).is_ok());
    let (_, _, px) = cal_metrics(st(a).frame.body.w - 2 * ui_px(20.0));
    canvas_fill(&mut a.screen, cell, 255);
    let face = if marked { FontFace::FixedBold } else { FontFace::Fixed };
    let text = format!("{:>2}", d.d);
    let tw = font_measure(face, px, &text);
    let at = Rect::new(cell.x + (cell.w - tw) / 2, cell.y, tw, cell.h);
    font_draw_left_name(&mut a.screen, face, px, at, &text, 0);
    if today {
        canvas_hline(&mut a.screen, at.x, at.x + tw, cell.y + cell.h - ui_px(8.0), ui_px(3.0).max(2), 0);
    }
    if sel {
        canvas_invert(&mut a.screen, cell);
    }
}

/// The runner's and the tests' `cap.` probes: `menu` (the menu's lines), `menu.shown` (the card's), `date`
/// (org-read-date's `=> <...>` after the input), `cal.sel`, `cal.month`, `cal.marked`, `count`, `redraws` (the
/// screen's, whole or over the body).
pub(crate) fn probe(s: &g::GrimacsState, k: &str) -> Option<String> {
    Some(match k {
        "menu" => match (&s.cap.run, &s.cap.menu) {
            (Some(r), Some(m)) => {
                let mut l = menu_lines(&r.tpls, &m.prefix);
                if !m.msg.is_empty() {
                    l[2].0 = m.msg.clone();
                }
                l.into_iter().map(|(t, _)| t).collect::<Vec<_>>().join("\n")
            }
            _ => String::new(),
        },
        "menu.shown" => s.cap.shown.join("\n"),
        "date" => s.mini.after.clone(),
        "cal.sel" => s.cap.cal.as_ref().map_or(String::new(), |c| civil_text(c.sel)),
        "cal.month" => s.cap.cal.as_ref().map_or(String::new(), |c| civil_month_text(c.month.0, c.month.1)),
        "cal.marked" => s.cap.cal.as_ref().map_or(String::new(), |c| c.marked.iter().map(|d| civil_text(*d)).collect::<Vec<_>>().join(" ")),
        "count" => s.cap.count.map_or(String::new(), |c| c.value().to_string()),
        "redraws" => s.redraws.to_string(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Targets from a list of (path, text).
    struct Files(Vec<(String, String)>, Vec<(String, String, usize)>);

    impl Target for Files {
        fn text(&self, rel: &str) -> Option<String> {
            self.0.iter().find(|(p, _)| p == rel).map(|(_, t)| t.clone())
        }
        fn node(&self, name: &str) -> Option<(String, usize)> {
            self.1.iter().find(|(n, _, _)| n == name).map(|(_, f, at)| (f.clone(), *at))
        }
    }

    fn none() -> Files {
        Files(Vec::new(), Vec::new())
    }

    /// 2026-12-19 05:06 local time (a Saturday).
    fn t0() -> i64 {
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        tm.tm_year = 126;
        tm.tm_mon = 11;
        tm.tm_mday = 19;
        tm.tm_hour = 5;
        tm.tm_min = 6;
        tm.tm_isdst = -1;
        unsafe { libc::mktime(&mut tm) as i64 }
    }

    fn ctx(title: &str) -> Ctx {
        Ctx { t: t0(), title: title.into(), id: "ID-1".into(), full_name: "Ann Author".into(), ..Default::default() }
    }

    fn tpl(src: &str) -> Vec<CapTemplate> {
        let x = crate::grimacsread::read_one(src).unwrap();
        let (v, notes) = templates_of("org-roam-capture-templates", x.unquoted());
        assert!(notes.is_empty(), "{notes:?}");
        v
    }

    fn body(src: &str) -> CapBody {
        tpl(src).remove(0).body.unwrap()
    }

    /// The plan's text with the caret marked `|`.
    fn shown(p: &Plan) -> String {
        format!("{}|{}", &p.text[..p.caret], &p.text[p.caret..])
    }

    const OWNER: &str = "'((\"d\" \"default\" plain \"%?\"\n    :target (file+head \"%<%Y%m%d%H%M%S>-${slug}.org\"\n                       \"#+title: ${title}\\n#+date: %<%Y-%m-%d>\\n\\n\")\n    :unnarrowed t))";

    /// The owner's template (#611) makes what org-roam makes from it: the ID drawer, the title, the date, a blank
    /// line where typing starts; the file named by the time and the slug; unnarrowed.
    #[test]
    fn the_owners_template_as_org_roam_makes_it() {
        let b = body(OWNER);
        assert!(b.props.unnarrowed && b.kind == CapKind::Plain);
        let p = plan(&b, &ctx("Café Owner"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(p.rel, "20261219050600-cafe_owner.org");
        assert!(p.new_file);
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: Café Owner\n#+date: 2026-12-19\n|\n");
        assert_eq!(p.id, "ID-1");
        // (org-roam's own default: the title line only)
        let v = body("'((\"d\" \"default\" plain \"%?\" :target (file+head \"%<%Y%m%d%H%M%S>-${slug}.org\" \"#+title: ${title}\\n\") :unnarrowed t))");
        let p = plan(&v, &ctx("X"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: X\n|\n");
    }

    /// Narrowed (no :unnarrowed): to what was put in, the caret at `%?`; an entry into a new file+head; empty lines.
    #[test]
    fn narrowing_entries_and_empty_lines() {
        let b = body("'((\"n\" \"n\" plain \"%?\\nmore\" :target (file+head \"n.org\" \"#+title: N\\n\")))");
        let p = plan(&b, &ctx("N"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: N\n|\nmore\n");
        assert_eq!(&p.text[p.narrow.0..p.narrow.1], "\nmore");
        let c = Ctx { answers: vec!["film".into()], ..ctx("Ent") };
        let b = body("'((\"e\" \"e\" entry \"* ${title} %^{Kind|book|film}\\n%?\" :target (file+head \"e.org\" \"#+title: ${title}\\n\")))");
        let p = plan(&b, &c, &PlanIn::default(), &none()).unwrap();
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: Ent\n* Ent film\n|\n");
        let b = body("'((\"l\" \"l\" plain \"text %?\" :target (file+head \"l.org\" \"#+title: EL\\n\") :empty-lines 1))");
        let p = plan(&b, &ctx("EL"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(p.text, ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: EL\n\ntext \n\n");
    }

    /// Outline paths: made in a new file (the ID on its first heading, as org-entry-put at the file's start puts
    /// it), the entry a level below; found in an existing one.
    #[test]
    fn outline_paths() {
        let b = body("'((\"o\" \"o\" plain \"%?\" :target (file+olp \"o.org\" (\"Top\" \"Sub\"))))");
        let p = plan(&b, &ctx("O"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(shown(&p), "* Top\n:PROPERTIES:\n:ID:       ID-1\n:END:\n** Sub\n|\n");
        let b = body("'((\"h\" \"h\" entry \"* %?\" :target (file+head+olp \"h.org\" \"#+title: HO\\n\" (\"Top\" \"Sub\"))))");
        let p = plan(&b, &ctx("HO"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: HO\n* Top\n** Sub\n*** |\n");
        let file = ":PROPERTIES:\n:ID: F\n:END:\n#+title: In\n* Top\n** Sub\n*** child\n* Other\n";
        let fs = Files(vec![("in.org".into(), file.into())], Vec::new());
        let b = body("'((\"h\" \"h\" entry \"* new %?\" :target (file+olp \"in.org\" (\"Top\" \"Sub\"))))");
        let p = plan(&b, &ctx("x"), &PlanIn::default(), &fs).unwrap();
        assert!(!p.new_file);
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID: F\n:END:\n#+title: In\n* Top\n** Sub\n*** child\n*** new |\n* Other\n");
        assert_eq!(p.id, "F");
        let b = body("'((\"h\" \"h\" plain \"added %?\" :target (file+olp \"in.org\" (\"Top\" \"Sub\"))))");
        let p = plan(&b, &ctx("x"), &PlanIn::default(), &fs).unwrap();
        // (org-roam puts point at Sub's entry's end, the child's heading; org-capture then takes that heading as
        // the target entry and goes past it: after the child, as Emacs does)
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID: F\n:END:\n#+title: In\n* Top\n** Sub\n*** child\nadded |\n* Other\n");
    }

    /// Org's escapes: the stamps, `%%` kept, an escaped `\%t` expanded by the second pass, `%n`, `%<...>`.
    #[test]
    fn escapes_expand_as_org_does() {
        let b = body("'((\"s\" \"s\" plain \"%t|%T|%u|%U|%%|\\\\%t|%n|%<%a %A %b %B %j %e>\" :target (file \"s.org\")))");
        let p = plan(&b, &ctx("S"), &PlanIn::default(), &none()).unwrap();
        assert_eq!(p.text, ":PROPERTIES:\n:ID:       ID-1\n:END:\n<2026-12-19 Sat>|<2026-12-19 Sat 05:06>|[2026-12-19 Sat]|[2026-12-19 Sat 05:06]|%%|<2026-12-19 Sat>|Ann Author|Sat Saturday Dec December 353 19\n");
        // (%i with its line's lead repeated; %a's link)
        let c = Ctx { initial: "one\ntwo".into(), annotation: "[[file:src.org::*Head][Head]]".into(), ..ctx("I") };
        let b = body("'((\"i\" \"i\" plain \"  > %i\\nafter %a %l %L\" :target (file \"i.org\")))");
        let p = plan(&b, &c, &PlanIn::default(), &none()).unwrap();
        assert!(p.text.ends_with("  > one\n  > two\nafter [[file:src.org::*Head][Head]] [[file:src.org::*Head]] file:src.org::*Head\n"), "{}", p.text);
        let c = Ctx { initial: String::new(), ..ctx("I") };
        let b = body("'((\"i\" \"i\" plain \"  > %i\\nafter\" :target (file \"i.org\")))");
        let p = plan(&b, &c, &PlanIn::default(), &none()).unwrap();
        assert!(p.text.ends_with("ID-1\n:END:\n  > \nafter\n"), "{:?}", p.text);
    }

    /// The questions, in org-roam's order (the file's name, the head, the body; `${...}` before Org's `%^{...}`):
    /// one at a time; `${who}` asked once; `%^{First|one|two}`'s default; `%\1` the first answer again.
    #[test]
    fn questions_one_at_a_time() {
        let b = body("'((\"p\" \"p\" plain \"A=%^{First|one|two} B=%^{Second} again=%\\\\1 ${who}\" :target (file+head \"${who}.org\" \"#+title: Pr ${who}\\n\")))");
        let mut c = ctx("Pr");
        assert_eq!(plan(&b, &c, &PlanIn::default(), &none()), Err(Need::Field("who".into(), None)));
        c.fields.push(("who".into(), "X-who".into()));
        assert_eq!(plan(&b, &c, &PlanIn::default(), &none()), Err(Need::Prompt("First (default one): ".into(), Some("one".into()), vec!["two".into()])));
        c.answers.push(String::new());
        assert_eq!(plan(&b, &c, &PlanIn::default(), &none()), Err(Need::Prompt("Second: ".into(), None, vec![])));
        c.answers.push("sec".into());
        let p = plan(&b, &c, &PlanIn::default(), &none()).unwrap();
        assert_eq!(p.rel, "X-who.org");
        assert!(p.text.ends_with("#+title: Pr X-who\nA=one B=sec again=one X-who\n"), "{:?}", p.text);
        // (${key=default}: the default offered)
        let b = body("'((\"p\" \"p\" plain \"${who=me}\" :target (file \"w.org\")))");
        assert_eq!(plan(&b, &ctx("W"), &PlanIn::default(), &none()), Err(Need::Field("who".into(), Some("me".into()))));
        // (%^t: a date asked)
        let b = body("'((\"p\" \"p\" plain \"%^T\" :target (file \"w.org\")))");
        assert_eq!(plan(&b, &ctx("W"), &PlanIn::default(), &none()), Err(Need::Date(true, false, None)));
    }

    /// An existing file: no head; a plain template goes to the end of the entry at the target (org-capture's
    /// target-entry-p at the first heading), an entry at the end with a blank line before it as the others have.
    #[test]
    fn existing_files() {
        let fs = Files(vec![("inbox.org".into(), "#+title: Inbox\nbody\n".into())], Vec::new());
        let b = body("'((\"d\" \"d\" plain \"added %?\" :target (file+head \"inbox.org\" \"#+title: never\\n\")))");
        let p = plan(&b, &ctx("x"), &PlanIn::default(), &fs).unwrap();
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: Inbox\nbody\nadded |\n");
        let e = ":PROPERTIES:\n:ID: E\n:END:\n#+title: E\n\n* one\n\n* two\n";
        let fs = Files(vec![("e.org".into(), e.into())], Vec::new());
        let b = body("'((\"d\" \"d\" entry \"* new %?\" :target (file \"e.org\")))");
        let p = plan(&b, &ctx("x"), &PlanIn::default(), &fs).unwrap();
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID: E\n:END:\n#+title: E\n\n* one\n\n* two\n\n* new |\n");
        assert_eq!(p.edits.iter().map(|e| e.ins.len() as i64 - e.del as i64).sum::<i64>(), p.text.len() as i64 - e.len() as i64);
        let mut replay = e.to_string();
        for x in &p.edits {
            replay.replace_range(x.at..x.at + x.del, &x.ins);
        }
        assert_eq!(replay, p.text);
    }

    /// Dailies (org-roam's default template): a new day's note, the entry right under the title; an existing one
    /// with its own spacing; goto puts the caret at the top.
    #[test]
    fn dailies_with_the_default_template() {
        let b = default_dailies().remove(0).body.unwrap();
        let how = PlanIn { dir: "daily".into(), ..Default::default() };
        let p = plan(&b, &ctx(""), &how, &none()).unwrap();
        assert_eq!(p.rel, "daily/2026-12-19.org");
        assert_eq!(shown(&p), ":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: 2026-12-19\n* |\n");
        let fs = Files(vec![("daily/2026-12-19.org".into(), "x\n* a\n".into())], Vec::new());
        let p = plan(&b, &ctx(""), &how, &fs).unwrap();
        assert!(shown(&p).ends_with("x\n* a\n* |\n"), "{}", shown(&p));
        let fs = Files(vec![("daily/2026-12-19.org".into(), "x\n\n* a\n".into())], Vec::new());
        let p = plan(&b, &ctx(""), &how, &fs).unwrap();
        assert!(shown(&p).ends_with("x\n\n* a\n\n* |\n"), "{}", shown(&p));
        let fs = Files(vec![("daily/2026-12-19.org".into(), "x".into())], Vec::new());
        let p = plan(&b, &ctx(""), &how, &fs).unwrap();
        assert!(shown(&p).ends_with("x\n* |\n"), "{}", shown(&p));
        let goto = PlanIn { goto: true, ..how.clone() };
        let p = plan(&b, &ctx(""), &goto, &none()).unwrap();
        assert_eq!((p.text.as_str(), p.pos), (":PROPERTIES:\n:ID:       ID-1\n:END:\n#+title: 2026-12-19\n", 0));
    }

    /// What is not carried is named (the template's key with it), a template without a target or of another type
    /// left out; `ignore` before the body taken out; groups kept as groups.
    #[test]
    fn what_is_not_carried() {
        let x = crate::grimacsread::read_one("'((\"a\" \"A\" plain \"%(foo) %^g\" :target (file \"a.org\") :clock-in t) (\"b\" \"Books\") (\"bx\" \"X\" item \"- %?\" :target (file \"b.org\")) (\"c\" \"C\" plain ignore \"%?\" :target (file+datetree \"c.org\")) (\"e\" \"E\" entry #'ignore \"* %?\" :target (file \"e.org\")))").unwrap();
        let (v, notes) = templates_of("org-roam-capture-templates", x.unquoted());
        assert_eq!(v.iter().map(|t| t.keys.as_str()).collect::<Vec<_>>(), ["a", "b", "e"]);
        assert!(v[1].body.is_none());
        assert_eq!(notes, ["org-roam-capture-templates \"a\" %(", "org-roam-capture-templates \"a\" %^g", "org-roam-capture-templates \"a\" :clock-in", "org-roam-capture-templates \"bx\" item", "org-roam-capture-templates \"c\" file+datetree"]);
    }
}

/// The capture through the screen, as the runner drives it: a paired keyboard's keys, taps.
#[cfg(test)]
mod screen_tests {
    use crate::grimacs::*;
    use crate::prelude::*;

    /// Grimacs in front of 1404x1872 over a data folder of its own: `init` as `grimacs/init.el`, `files` in its
    /// notes folder (folders made).
    fn front_init(tag: &str, init: &str, files: &[(&str, &str)]) -> (App, std::path::PathBuf) {
        let r = std::env::temp_dir().join(format!("grimoire-cap-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("grimacs")).unwrap();
        std::fs::write(r.join("grimacs/init.el"), init).unwrap();
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        for (rel, text) in files {
            let p = r.join("notes").join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        std::fs::create_dir_all(r.join("notes")).unwrap();
        #[cfg(feature = "sim")]
        {
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
        }
        assert_eq!(font_init(), 0);
        let mut a = App { w: 1404, h: 1872, dpi: 300.0, scr: ScreenId::Grimacs, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, 1404, 1872), 0);
        settings_default(&mut a.settings);
        a.settings.grimacs_keyboard = true;
        grimacs_init(&mut a);
        st(&mut a).open = true;
        grimacs_enter(&mut a);
        (a, r)
    }

    fn key(a: &mut App, code: i32, mods: i32) {
        let ev = InEvent { value: code, key_mods: mods as u32, ..Default::default() };
        grimacs_key(a, &ev);
        grimacs_key_up(a, &ev);
    }

    /// Text typed (lower case letters, digits, `.-/:+ `; upper case with Shift).
    fn typ(a: &mut App, text: &str) {
        const LETTERS: [i32; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
        for c in text.chars() {
            let (code, mods) = match c {
                'a'..='z' => (LETTERS[(c as u8 - b'a') as usize], 0),
                'A'..='Z' => (LETTERS[(c as u8 - b'A') as usize], KEYMOD_SHIFT),
                '1'..='9' => (c as i32 - '1' as i32 + 2, 0),
                '0' => (11, 0),
                '.' => (52, 0),
                '/' => (53, 0),
                '-' => (12, 0),
                ':' => (39, KEYMOD_SHIFT),
                '+' => (13, KEYMOD_SHIFT),
                '<' => (51, KEYMOD_SHIFT),
                '>' => (52, KEYMOD_SHIFT),
                ' ' => (57, 0),
                _ => panic!("{c}"),
            };
            key(a, code, mods);
        }
    }

    fn probe(a: &mut App, k: &str) -> String {
        let mut o = String::new();
        assert_eq!(grimacs_probe(a, k, &mut o, 1 << 16), 0, "{k}");
        o
    }

    /// A finger's tap on a control point.
    fn tap(a: &mut App, name: &str) {
        let (x, y) = grimacs_control_point(a, name).unwrap_or_else(|| panic!("{name}"));
        for type_ in [InType::TouchDown, InType::TouchUp] {
            grimacs_event(a, &InEvent { type_, x, y, ..Default::default() });
        }
    }

    const C: i32 = KEYMOD_CTRL;
    const M: i32 = KEYMOD_ALT;
    const S: i32 = KEYMOD_SHIFT;
    const RET: i32 = 28;

    /// C-c n then `k`.
    fn c_c_n(a: &mut App, k: &str) {
        key(a, 46, C);
        typ(a, "n");
        typ(a, k);
    }

    fn notes(r: &std::path::Path, rel: &str) -> String {
        std::fs::read_to_string(r.join("notes").join(rel)).unwrap_or_default()
    }

    /// `%<%Y-%m-%d>` now.
    fn ymd(days: i64) -> String {
        civil_text(civil_add_days(calendar_today(), days))
    }

    const OWNER: &str = "(setq org-roam-capture-templates\n '((\"d\" \"default\" plain \"%?\"\n    :target (file+head \"%<%Y%m%d%H%M%S>-${slug}.org\"\n                       \"#+title: ${title}\\n#+date: %<%Y-%m-%d>\\n\\n\")\n    :unnarrowed t)))\n";

    /// #611: the owner's template, set with setq and in use-package's :custom: C-c n f makes the note it names (no
    /// question: one template), unnarrowed, the caret at `%?`; C-c C-c leaves the note in front. No note in
    /// *Warnings*.
    #[test]
    fn the_owners_template_from_the_init_file() {
        let list = OWNER.strip_prefix("(setq org-roam-capture-templates\n").and_then(|x| x.strip_suffix(")\n")).unwrap();
        let custom = format!("(use-package org-roam\n  :custom\n  (org-roam-capture-templates\n{list}))\n");
        for (tag, init) in [("setq", OWNER.to_string()), ("custom", custom)] {
            let (mut a, r) = front_init(&format!("owner-{tag}"), &init, &[]);
            assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()), "{tag}: {init}");
            c_c_n(&mut a, "f");
            typ(&mut a, "Cafe Owner");
            key(&mut a, RET, 0);
            assert_eq!((probe(&mut a, "mini"), probe(&mut a, "capture")), (String::new(), "1".into()), "{tag}");
            let rel = probe(&mut a, "file");
            let (stamp, slug) = rel.split_once('-').unwrap();
            assert!(stamp.len() == 14 && stamp.bytes().all(|c| c.is_ascii_digit()) && slug == "cafe_owner.org", "{rel}");
            let text = notes(&r, &rel);
            let id = text.strip_prefix(":PROPERTIES:\n:ID:       ").and_then(|t| t.split_once('\n')).map(|(id, _)| id.to_string()).unwrap();
            assert_eq!(text, format!(":PROPERTIES:\n:ID:       {id}\n:END:\n#+title: Cafe Owner\n#+date: {}\n\n", ymd(0)), "{tag}");
            // (the caret on the head's blank line, as org-roam leaves it)
            assert_eq!(probe(&mut a, "caret"), (text.len() - 1).to_string());
            typ(&mut a, "Body");
            key(&mut a, 46, C);
            key(&mut a, 46, C);
            assert_eq!((probe(&mut a, "capture"), probe(&mut a, "dirty"), probe(&mut a, "file")), ("0".into(), "0".into(), rel.clone()), "{tag}");
            assert!(notes(&r, &rel).ends_with(&format!("#+date: {}\nBody\n", ymd(0))), "{tag}");
            let _ = std::fs::remove_dir_all(&r);
        }
    }

    /// No templates in the init file: Grimacs's own (GRIMACS.md 4.5) as before; add-to-list adds to org-roam's
    /// default; a template Grimacs cannot carry is named in *Warnings* with its key.
    #[test]
    fn grimacs_defaults_add_to_list_and_warnings() {
        let (mut a, r) = front_init("none", "", &[]);
        c_c_n(&mut a, "f");
        typ(&mut a, "Plain");
        key(&mut a, RET, 0);
        let rel = probe(&mut a, "file");
        assert!(rel.ends_with("-plain.org") && notes(&r, &rel).contains(&format!("\n#+title: Plain\n#+date: {}\n", ymd(0))), "{rel}");
        let _ = std::fs::remove_dir_all(&r);
        let init = "(add-to-list 'org-roam-capture-templates '(\"r\" \"ref\" plain \"%?\" :target (file+head \"ref/${slug}.org\" \"#+title: ${title}\\n\")) t)\n(add-to-list 'org-roam-capture-templates '(\"x\" \"day\" entry \"* %?\" :target (file+datetree \"x.org\")))\n";
        let (mut a, r) = front_init("addlist", init, &[]);
        assert_eq!(probe(&mut a, "init.notes"), "1");
        crate::grimacsrun::warnings_show(&mut a);
        assert!(probe(&mut a, "text").contains("init.el:2: Not in Grimacs: org-roam-capture-templates \"x\" file+datetree"), "{}", probe(&mut a, "text"));
        c_c_n(&mut a, "f");
        typ(&mut a, "Two");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "cap.menu").lines().filter(|l| l.starts_with('[')).collect::<Vec<_>>(), ["[d]     default", "[r]     ref", "[C]     Customize org-capture-templates", "[q]     Abort"]);
        typ(&mut a, "r");
        assert_eq!(probe(&mut a, "file"), "ref/two.org");
        assert!(r.join("notes/ref/two.org").exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    const MENU: &str = "(setq org-roam-capture-templates\n '((\"d\" \"default\" plain \"%?\" :target (file+head \"${slug}.org\" \"#+title: ${title}\\n\") :unnarrowed t)\n   (\"g\" \"Group\")\n   (\"ga\" \"A in group\" plain \"%^{Kind|book|film} %?\" :target (file+head \"ga-${slug}.org\" \"#+title: ${title}\\n\"))))\n";

    /// A menu taller than the screen: org-mks's header line, C-n and C-p a line, C-v and M-v a screen less two
    /// lines, Emacs's words at the ends; a key still picks.
    #[test]
    fn a_menu_taller_than_the_screen_scrolls() {
        let keys: Vec<char> = ('a'..='z').filter(|&c| c != 'q').chain(('A'..='Z').filter(|&c| c != 'C')).chain('0'..='9').collect();
        let tpls: String = keys.iter().map(|k| format!(" (\"{k}\" \"Kind {k}\" plain \"%?\" :target (file+head \"{k}-${{slug}}.org\" \"#+title: ${{title}}\\n\") :immediate-finish t)\n")).collect();
        let (mut a, r) = front_init("tall", &format!("(setq org-roam-capture-templates\n '({tpls}))\n"), &[]);
        c_c_n(&mut a, "f");
        typ(&mut a, "Tall");
        key(&mut a, RET, 0);
        let full: Vec<String> = probe(&mut a, "cap.menu").lines().map(String::from).collect();
        let shown = |a: &mut App| probe(a, "cap.menu.shown").lines().map(String::from).collect::<Vec<_>>();
        let first = shown(&mut a);
        assert!(first.len() < full.len(), "{} lines fit", first.len());
        assert_eq!(first[0], "Use C-n, C-p, C-v, M-v to navigate.");
        assert_eq!(first[1..], full[..first.len() - 1]);
        let (rows, page) = (first.len() - 1, first.len() - 3);
        key(&mut a, 25, C);
        assert_eq!(shown(&mut a)[..2], ["Beginning of buffer".to_string(), full[0].clone()]);
        key(&mut a, 49, C);
        assert_eq!(shown(&mut a)[..2], [first[0].clone(), full[1].clone()]);
        key(&mut a, 47, C);
        assert_eq!(shown(&mut a)[1], full[1 + page]);
        key(&mut a, 47, M);
        assert_eq!(shown(&mut a)[1], full[1]);
        for _ in 0..full.len() {
            key(&mut a, 47, C);
        }
        let end = shown(&mut a);
        assert_eq!((end[0].as_str(), end[1..].to_vec()), ("End of buffer", full[full.len() - rows..].to_vec()));
        // (a key of a row out of sight still picks: org-mks reads keys, not rows)
        typ(&mut a, "b");
        assert_eq!(probe(&mut a, "mini"), String::new());
        assert!(r.join("notes/b-tall.org").exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    /// Several templates: Org's menu (org-mks) over the screen, a key or a tap picks; a group's key shows its own;
    /// a key that picks nothing is said in the menu; q and C-g abort.
    #[test]
    fn the_template_menu() {
        let (mut a, r) = front_init("menu", MENU, &[]);
        c_c_n(&mut a, "f");
        typ(&mut a, "Pick");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), "Template key: ");
        let dash = "-".repeat(79);
        assert_eq!(probe(&mut a, "cap.menu"), format!("Select a capture template\n=========================\n\n[d]     default\n[g]...  Group...\n{dash}\n[C]     Customize org-capture-templates\n[q]     Abort"));
        typ(&mut a, "z");
        assert!(probe(&mut a, "cap.menu").contains("\nInvalid key: `z'\n"));
        typ(&mut a, "g");
        assert!(probe(&mut a, "cap.menu").contains("\ng [a]     A in group\n"), "{}", probe(&mut a, "cap.menu"));
        // (a tap on the group's row picks it: the rows after the title, the rule and the message)
        tap(&mut a, "cap.0");
        assert_eq!(probe(&mut a, "mini"), "Kind (default book): ");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "file"), probe(&mut a, "capture")), ("ga-pick.org".into(), "1".into()));
        assert!(notes(&r, "ga-pick.org").ends_with("#+title: Pick\nbook \n"), "{:?}", notes(&r, "ga-pick.org"));
        key(&mut a, 46, C);
        key(&mut a, 37, C);
        assert!(!r.join("notes/ga-pick.org").exists());
        // q and C-g: Abort, nothing made
        for (code, mods) in [(16, 0), (34, C)] {
            c_c_n(&mut a, "f");
            typ(&mut a, "Never");
            key(&mut a, RET, 0);
            key(&mut a, code, mods);
            assert_eq!((probe(&mut a, "mini"), probe(&mut a, "echo")), (String::new(), "Abort".into()));
            assert!(!r.join("notes/never.org").exists());
        }
        let _ = std::fs::remove_dir_all(&r);
    }

    /// A controller at the capture's questions (#526 with #611), no on-screen keyboard: the template menu's rows and
    /// the calendar's days are the ring's, as they are a finger's, the chosen day its first place; each is a surface
    /// of its own beside the minibuffer's, so none starts where another was left.
    #[test]
    fn a_controller_reaches_the_card() {
        let (mut a, r) = front_init("pad", MENU, &[]);
        a.settings.grimacs_keyboard = false;
        let at = |a: &App, name: &str| {
            let p = grimacs_control_point(a, name).unwrap();
            let f = grimacs_focus_front(a, true);
            let i = f.hits.h.iter().position(|h| rect_contains(h.r, p.0 as i32, p.1 as i32));
            (f.key, f.hits.h.len(), i.map(|i| hits_meta(&f.hits, i).role))
        };
        c_c_n(&mut a, "f");
        typ(&mut a, "Pick");
        let ask = grimacs_focus_front(&a, true).key;
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), "Template key: ");
        let (menu, rows, role) = at(&a, "cap.0");
        assert_eq!((rows, role), (4, Some(HitRole::Button)), "d, g, C and q");
        key(&mut a, 34, C);
        c_c_n(&mut a, "d");
        key(&mut a, 46, 0);
        let today = crate::calendar::civil_days(crate::calendar::calendar_today());
        let (cal, days, role) = at(&a, &format!("cap.{today}"));
        assert_eq!(role, Some(HitRole::Current));
        assert!(ask != menu && ask != cal && menu != cal, "{ask} {menu} {cal}");
        assert!((89..=92).contains(&days), "three months: {days}");
        assert_eq!(at(&a, &format!("cap.{}", today + 1)).2, Some(HitRole::Button));
        let _ = std::fs::remove_dir_all(&r);
    }

    /// :immediate-finish from C-c n i: the node made and the link put in at once, no capture buffer.
    #[test]
    fn immediate_finish_from_node_insert() {
        let init = "(setq org-roam-capture-templates '((\"i\" \"now\" plain \"%?\" :target (file+head \"${slug}.org\" \"#+title: ${title}\\n\") :immediate-finish t)))\n";
        let orig = ":PROPERTIES:\n:ID:       A1\n:END:\n#+title: Orig\n\n, said.\n";
        let (mut a, r) = front_init("imm", init, &[("orig.org", orig)]);
        key(&mut a, 45, C);
        key(&mut a, 33, C);
        typ(&mut a, "orig.org");
        key(&mut a, RET, 0);
        c_c_n(&mut a, "i");
        typ(&mut a, "Now Made");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "capture"), probe(&mut a, "mini")), ("orig.org".into(), "0".into(), String::new()));
        let made = notes(&r, "now_made.org");
        let id = made.strip_prefix(":PROPERTIES:\n:ID:       ").and_then(|t| t.split_once('\n')).map(|(id, _)| id.to_string()).unwrap();
        assert!(made.ends_with(":END:\n#+title: Now Made\n\n"), "{made:?}");
        assert!(probe(&mut a, "text").starts_with(&format!("[[id:{id}][Now Made]]")), "{}", probe(&mut a, "text"));
        let _ = std::fs::remove_dir_all(&r);
    }

    /// M-x org-roam-capture on a node that is there adds the template's text to it (no second ID); C-c C-k takes
    /// it out again.
    #[test]
    fn capture_to_a_node_and_abort() {
        let orig = ":PROPERTIES:\n:ID:       A1\n:END:\n#+title: Orig\n\n, said.\n";
        let init = "(setq org-roam-capture-templates '((\"p\" \"plain\" plain \"Added %?\" :target (file+head \"${slug}.org\" \"#+title: ${title}\\n\"))))\n";
        let (mut a, r) = front_init("tonode", init, &[("orig.org", orig)]);
        key(&mut a, 45, M);
        typ(&mut a, "org-roam-capture");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), "Node: ");
        typ(&mut a, "Orig");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "file"), probe(&mut a, "capture")), ("orig.org".into(), "1".into()));
        key(&mut a, 46, C);
        key(&mut a, 46, C);
        assert_eq!(notes(&r, "orig.org"), ":PROPERTIES:\n:ID:       A1\n:END:\n#+title: Orig\n\n, said.\nAdded \n");
        // C-c C-k on a note that was there takes out what was put in
        key(&mut a, 45, M);
        typ(&mut a, "org-roam-capture");
        key(&mut a, RET, 0);
        typ(&mut a, "Orig");
        key(&mut a, RET, 0);
        typ(&mut a, "x");
        key(&mut a, 46, C);
        key(&mut a, 37, C);
        assert_eq!(probe(&mut a, "echo"), "Capture aborted");
        assert_eq!(notes(&r, "orig.org"), ":PROPERTIES:\n:ID:       A1\n:END:\n#+title: Orig\n\n, said.\nAdded \n");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// `%^t` and `%^T` ask org-read-date's question: at `Date+time [...]: ` (one colon) `.` goes to today, at a
    /// prompt with a time it is typed and reads as today (org-calendar-goto-today-or-insert-dot).
    #[test]
    fn a_dot_at_the_date_prompt() {
        let init = "(setq org-roam-capture-templates '((\"d\" \"dated\" plain \"On %^t then %^T%?\" :target (file+head \"${slug}.org\" \"#+title: ${title}\\n\") :immediate-finish t)))\n";
        let (mut a, r) = front_init("dot", init, &[]);
        c_c_n(&mut a, "f");
        typ(&mut a, "Dot");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), format!("Date+time [{}]: ", ymd(0)));
        key(&mut a, 106, S);
        key(&mut a, 106, S);
        typ(&mut a, ".");
        assert_eq!((probe(&mut a, "cap.cal.sel"), probe(&mut a, "mini.input")), (ymd(0), String::new()));
        key(&mut a, 106, S);
        key(&mut a, RET, 0);
        assert!(probe(&mut a, "mini").starts_with(&format!("Date+time [{} ", ymd(0))), "{}", probe(&mut a, "mini"));
        key(&mut a, 106, S);
        typ(&mut a, ".");
        assert_eq!((probe(&mut a, "cap.cal.sel"), probe(&mut a, "mini.input")), (ymd(1), ".".to_string()));
        assert!(probe(&mut a, "cap.date").starts_with(&format!("=> <{} ", ymd(0))));
        key(&mut a, RET, 0);
        let text = notes(&r, "dot.org");
        assert!(text.contains(&format!("On <{} ", ymd(1))) && text.contains(&format!("then <{} ", ymd(0))), "{text:?}");
        let _ = std::fs::remove_dir_all(&r);
    }

    fn daily(d: &str) -> (String, String) {
        (format!("daily/{d}.org"), format!(":PROPERTIES:\n:ID:       D-{d}\n:END:\n#+title: {d}\n"))
    }

    /// #611 dailies: goto-date and capture-date ask for the date with the calendar (days with a note marked, the
    /// keys move it, a typed date or a tap picks); next and previous note with counts; find-directory.
    #[test]
    fn dailies_by_date() {
        let days = [ymd(-20), ymd(-3), ymd(-1)];
        let files: Vec<(String, String)> = days.iter().map(|d| daily(d)).collect();
        let fs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let (mut a, r) = front_init("daily", "", &fs);
        c_c_n(&mut a, "d");
        typ(&mut a, "f");
        assert_eq!(probe(&mut a, "echo"), "Not in a daily-note");
        c_c_n(&mut a, "d");
        typ(&mut a, "c");
        assert_eq!(probe(&mut a, "mini"), format!("Find daily-note:  Date+time [{}]: ", ymd(0)));
        assert_eq!(probe(&mut a, "cap.cal.marked"), days.join(" "));
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(0));
        assert!(probe(&mut a, "cap.date").starts_with(&format!("=> <{} ", ymd(0))));
        // the calendar's moves: org-read-date-minibuffer-local-map's keys alone (S-arrows a day or a week)
        key(&mut a, 106, S);
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(1));
        assert!(probe(&mut a, "cap.date").starts_with(&format!("=> <{} ", ymd(1))));
        key(&mut a, 108, S);
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(8));
        key(&mut a, 105, S);
        key(&mut a, 103, S);
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(0));
        // C-f, C-b, C-n, C-p, the arrows and q are the minibuffer's, as in Emacs: the calendar stays, q is typed
        for (code, mods) in [(33, C), (48, C), (49, C), (25, C), (106, 0), (105, 0), (108, 0), (103, 0)] {
            key(&mut a, code, mods);
        }
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(0));
        typ(&mut a, "q");
        assert_eq!(probe(&mut a, "mini.input"), "q");
        key(&mut a, 106, 0);
        key(&mut a, 48, C);
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(0));
        key(&mut a, 33, C);
        key(&mut a, 14, 0);
        assert_eq!(probe(&mut a, "mini.input"), "");
        let redraws = probe(&mut a, "cap.redraws");
        key(&mut a, 106, S);
        assert_eq!(probe(&mut a, "cap.redraws"), redraws, "a day's move draws its two days alone");
        // `.` is typed, org-roam's prompt having two colons (Org's looking-back "^[^:]+: "), and reads as today;
        // C-. goes to today
        typ(&mut a, ".");
        assert_eq!((probe(&mut a, "cap.cal.sel"), probe(&mut a, "mini.input")), (ymd(1), ".".to_string()));
        assert!(probe(&mut a, "cap.date").starts_with(&format!("=> <{} ", ymd(0))));
        key(&mut a, 52, C);
        assert_eq!((probe(&mut a, "cap.cal.sel"), probe(&mut a, "mini.input")), (ymd(0), ".".to_string()));
        key(&mut a, 14, 0);
        // `>` scrolls a month: today still shown, kept
        typ(&mut a, ">");
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(0));
        typ(&mut a, "<");
        // a typed date: the calendar stays, the answer shows after the input (org-read-date-display); RET, the
        // note of that day
        typ(&mut a, &days[1]);
        assert_eq!(probe(&mut a, "cap.cal.sel"), ymd(0));
        assert!(probe(&mut a, "cap.date").starts_with(&format!("=> <{} ", days[1])));
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "file"), format!("daily/{}.org", days[1]));
        // previous, next, with counts
        c_c_n(&mut a, "d");
        typ(&mut a, "b");
        assert_eq!(probe(&mut a, "file"), format!("daily/{}.org", days[0]));
        key(&mut a, 3, M);
        c_c_n(&mut a, "d");
        typ(&mut a, "f");
        assert_eq!(probe(&mut a, "file"), format!("daily/{}.org", days[2]));
        c_c_n(&mut a, "d");
        typ(&mut a, "f");
        assert_eq!(probe(&mut a, "echo"), "Already at newest note");
        key(&mut a, 12, M);
        c_c_n(&mut a, "d");
        typ(&mut a, "f");
        assert_eq!(probe(&mut a, "file"), format!("daily/{}.org", days[1]));
        // capture-date: a tap on a day; the default template's entry
        c_c_n(&mut a, "d");
        typ(&mut a, "v");
        assert!(probe(&mut a, "mini").starts_with("Capture to daily-note:  Date+time ["));
        let day = civil_add_days(calendar_today(), -1);
        tap(&mut a, &format!("cap.{}", civil_days(day)));
        assert_eq!((probe(&mut a, "file"), probe(&mut a, "capture")), (format!("daily/{}.org", days[2]), "1".into()), "{} {}", probe(&mut a, "echo"), probe(&mut a, "text"));
        typ(&mut a, "Done");
        key(&mut a, 46, C);
        key(&mut a, 46, C);
        assert_eq!(notes(&r, &format!("daily/{}.org", days[2])), format!("{}* Done\n", files[2].1));
        // find-directory
        c_c_n(&mut a, "d");
        typ(&mut a, ".");
        assert_eq!(probe(&mut a, "dread.dir"), "/notes/daily");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// The prefix argument: C-u and M-digits typed before a dailies command (goto-yesterday with 2: the day
    /// before yesterday); any other command lets it go.
    #[test]
    fn prefix_argument_for_the_dailies() {
        // (the init file's dailies template: its entry under the time)
        let init = "(setq org-roam-dailies-capture-templates '((\"d\" \"default\" entry \"* %<%Y> %?\" :target (file+head \"%<%Y-%m-%d>.org\" \"#+title: %<%Y-%m-%d>\\n\"))))\n";
        let (mut a, r) = front_init("dtpl", init, &[]);
        c_c_n(&mut a, "d");
        typ(&mut a, "n");
        assert_eq!((probe(&mut a, "file"), probe(&mut a, "capture")), (format!("daily/{}.org", ymd(0)), "1".into()));
        assert!(probe(&mut a, "text").ends_with(&format!("#+title: {}\\n* {} \\n", ymd(0), &ymd(0)[..4])), "{}", probe(&mut a, "text"));
        let _ = std::fs::remove_dir_all(&r);
        let (mut a, r) = front_init("count", "", &[]);
        key(&mut a, 3, M);
        assert_eq!((probe(&mut a, "cap.count"), probe(&mut a, "echo")), ("2".into(), "C-u 2-".into()));
        c_c_n(&mut a, "d");
        typ(&mut a, "y");
        assert_eq!(probe(&mut a, "file"), format!("daily/{}.org", ymd(-2)));
        assert_eq!(probe(&mut a, "cap.count"), "");
        key(&mut a, 12, M);
        key(&mut a, 3, 0);
        assert_eq!(probe(&mut a, "echo"), "C-u -2-");
        c_c_n(&mut a, "d");
        typ(&mut a, "t");
        assert_eq!(probe(&mut a, "file"), format!("daily/{}.org", ymd(-2)));
        let _ = std::fs::remove_dir_all(&r);
    }
}
