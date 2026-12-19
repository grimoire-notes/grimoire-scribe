//! org-roam-node-display-template (Rust only, Grimacs, issue #610): how node-find's and node-insert's rows show a
//! node, as org-roam 20260425.1623's org-roam-node--format-entry makes them.
//!
//! - The string form: `${field}` and `${field:N}`, N columns (padded with spaces, or cut: the row is cut, what the
//!   minibuffer matches keeps the whole value, as org-roam makes the cut part invisible), `${field:*}` the columns
//!   left (the row's width less the template's own, org-roam-node--process-display-format's sum). Fields: title (an
//!   alias's row: the alias), tags (each with org-roam-node-template-prefixes' `#`, joined by spaces), olp (joined
//!   by " > "), file (relative to the notes), aliases and refs (joined by spaces), id. `${field=default}`'s default
//!   is left out, as org-roam leaves it. Another field (todo, priority, a cl-defmethod of one's own) shows empty.
//! - `(concat ...)` of strings, and `(propertize S 'face F)`: S drawn gray (e-ink's one face). The tags are drawn
//!   gray always (org-tag's face).
//! - A function (`'my-format`, a lambda) is not carried: the rows stay `${title}`, with a note.
//!
//! The default, `${title}`, makes no rows of its own: the candidates' texts are the titles and aliases as before.

use crate::roam::RoamNode;

/// A field's width: none (as it is), N columns, or the columns left (`*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Width {
    Free,
    Cols(usize),
    Rest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Title,
    Tags,
    Olp,
    File,
    Aliases,
    Refs,
    Id,
    /// a field Grimacs has no value for: empty
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Lit(String, bool),
    Field(Field, Width, bool),
}

/// A display template, parsed once (the init file's read).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeTemplate {
    parts: Vec<Part>,
    /// org-roam-node--process-display-format's width: the template's own columns and its numbered fields'
    own: usize,
    /// as written (C-h v's value)
    pub text: String,
    /// fields Grimacs shows empty, as written (the init file's note)
    pub others: Vec<String>,
}

impl Default for NodeTemplate {
    fn default() -> Self {
        node_template(&[("${title}".to_string(), false)])
    }
}

impl NodeTemplate {
    /// `${title}` and nothing else: the rows are the titles as they are.
    pub fn is_plain(&self) -> bool {
        matches!(self.parts.as_slice(), [Part::Field(Field::Title, Width::Free, false)])
    }
}

/// A row as a template makes it: what is shown, what the minibuffer matches (the cut fields whole), and the gray
/// spans of `shown` (byte ranges).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeRow {
    pub shown: String,
    pub matched: String,
    pub gray: Vec<(u32, u32)>,
}

/// A template from its strings in order, each gray or not (a propertize'd part). `${...}` within a string is a field.
pub fn node_template(strings: &[(String, bool)]) -> NodeTemplate {
    let mut parts = Vec::new();
    let mut others = Vec::new();
    let mut text = String::new();
    // (org-roam-node--process-display-format: each field replaced by the numbered widths' sum so far, printed)
    let (mut fields_width, mut own_text) = (0usize, String::new());
    for (s, gray) in strings {
        text.push_str(s);
        let mut rest = s.as_str();
        while let Some(at) = rest.find("${") {
            let Some(end) = rest[at + 2..].find('}').filter(|&e| e > 0) else { break };
            if at > 0 {
                parts.push(Part::Lit(rest[..at].to_string(), *gray));
                own_text.push_str(&rest[..at]);
            }
            let var = &rest[at + 2..at + 2 + end];
            // ("\\(.+\\)=\\(.+\\)": the default after the last `=` with something before and after it)
            let var = match var.rfind('=') {
                Some(e) if e > 0 && e + 1 < var.len() => &var[..e],
                _ => var,
            };
            let mut sp = var.split(':');
            let name = sp.next().unwrap_or("");
            let w = sp.next();
            fields_width += w.map_or(0, |w| string_to_number(w).max(0) as usize);
            own_text.push_str(&fields_width.to_string());
            let width = match w {
                None => Width::Free,
                Some("*") => Width::Rest,
                Some(w) if string_to_number(w) >= 0 => Width::Cols(string_to_number(w) as usize),
                Some(_) => Width::Free,
            };
            let field = match name {
                "title" => Field::Title,
                "tags" => Field::Tags,
                "olp" => Field::Olp,
                "file" => Field::File,
                "aliases" => Field::Aliases,
                "refs" => Field::Refs,
                "id" => Field::Id,
                _ => {
                    others.push(format!("${{{name}}}"));
                    Field::Other
                }
            };
            parts.push(Part::Field(field, width, *gray));
            rest = &rest[at + 2 + end + 1..];
        }
        if !rest.is_empty() {
            parts.push(Part::Lit(rest.to_string(), *gray));
            own_text.push_str(rest);
        }
    }
    NodeTemplate { parts, own: fields_width + cols(&own_text), text, others }
}

/// string-to-number on a width: its leading digits (a sign first), 0 when there are none.
fn string_to_number(s: &str) -> i64 {
    let s = s.trim_start();
    let (neg, d) = match s.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let n: i64 = d.bytes().take_while(u8::is_ascii_digit).take(9).fold(0, |n, b| n * 10 + (b - b'0') as i64);
    if neg {
        -n
    } else {
        n
    }
}

/// A string's columns (string-width: 2 for the wide East Asian characters, 0 for combining marks).
pub fn cols(s: &str) -> usize {
    s.chars().map(crate::roamfile::char_width).sum()
}

/// truncate-string-to-width with padding: `s` cut to `w` columns (a wide character that would cross it left out
/// and a space put in its place), or padded with spaces to them. The second value: whether it was cut.
fn fit(s: &str, w: usize) -> (String, bool) {
    let mut out = String::new();
    let mut c = 0;
    for ch in s.chars() {
        let cw = crate::roamfile::char_width(ch);
        if c + cw > w {
            out.extend(std::iter::repeat_n(' ', w - c));
            return (out, true);
        }
        out.push(ch);
        c += cw;
    }
    out.extend(std::iter::repeat_n(' ', w - c));
    (out, false)
}

/// Node `n`'s row (`title`: its title, or the alias the row is for) at `width` columns (the minibuffer's row less
/// one, as org-roam-node-read--to-candidate gives it).
pub fn node_row(t: &NodeTemplate, n: &RoamNode, title: &str, width: usize) -> NodeRow {
    let mut row = NodeRow::default();
    for p in &t.parts {
        match p {
            Part::Lit(s, gray) => {
                let at = row.shown.len() as u32;
                row.shown.push_str(s);
                row.matched.push_str(s);
                if *gray {
                    row.gray.push((at, row.shown.len() as u32));
                }
            }
            Part::Field(f, w, gray) => {
                let v = match f {
                    Field::Title => title.to_string(),
                    Field::Tags => n.tags.iter().map(|t| format!("#{t}")).collect::<Vec<_>>().join(" "),
                    Field::Olp => n.olp.join(" > "),
                    Field::File => n.file.clone(),
                    Field::Aliases => n.aliases.join(" "),
                    Field::Refs => n.refs.join(" "),
                    Field::Id => n.id.clone(),
                    Field::Other => String::new(),
                };
                let w = match w {
                    Width::Free => None,
                    Width::Cols(c) => Some(*c),
                    Width::Rest => Some(width.saturating_sub(t.own)),
                };
                let (shown, matched) = match w {
                    None => (v.clone(), v),
                    Some(w) => match fit(&v, w) {
                        (cut, true) => (cut, v),
                        (padded, false) => (padded.clone(), padded),
                    },
                };
                let at = row.shown.len() as u32;
                row.shown.push_str(&shown);
                row.matched.push_str(&matched);
                if *gray || *f == Field::Tags {
                    let end = at + shown.trim_end_matches(' ').len() as u32;
                    if end > at {
                        row.gray.push((at, end));
                    }
                }
            }
        }
    }
    row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node() -> RoamNode {
        RoamNode {
            id: "A1".into(),
            title: "Garden plan".into(),
            aliases: vec!["Plot".into(), "Beds".into()],
            tags: vec!["home".into(), "green".into()],
            refs: vec!["https://example.org".into()],
            file: "projects/garden.org".into(),
            level: 2,
            olp: vec!["Projects".into(), "Outside".into()],
            ..Default::default()
        }
    }

    fn t(s: &str) -> NodeTemplate {
        node_template(&[(s.to_string(), false)])
    }

    // org-roam-node--format-entry's fields, as org-roam joins and prefixes them.
    #[test]
    fn fields_as_org_roam_makes_them() {
        let n = node();
        let r = node_row(&t("${title} ${tags} | ${olp} | ${file} | ${aliases} | ${refs} | ${id}"), &n, "Garden plan", 80);
        assert_eq!(r.shown, "Garden plan #home #green | Projects > Outside | projects/garden.org | Plot Beds | https://example.org | A1");
        assert_eq!(r.matched, r.shown);
        // the tags gray
        let (a, b) = r.gray[0];
        assert_eq!(&r.shown[a as usize..b as usize], "#home #green");
        // an alias's row: the alias as the title
        assert_eq!(node_row(&t("${title}"), &n, "Plot", 80).shown, "Plot");
        // a default after `=` is left out; a field Grimacs lacks shows empty, and is named
        let o = t("${title=x}${todo:5}!");
        assert_eq!(o.others, ["${todo}"]);
        assert_eq!(node_row(&o, &n, "Garden plan", 80).shown, "Garden plan     !");
        assert!(NodeTemplate::default().is_plain());
        assert!(!t("${title:*}").is_plain());
    }

    // Widths: N pads or cuts (the minibuffer matches the whole value), `*` takes what is left of the row after
    // org-roam's own count of the template.
    #[test]
    fn widths() {
        let n = node();
        let r = node_row(&t("${title:6}|${tags:20}|"), &n, "Garden plan", 80);
        assert_eq!(r.shown, "Garden|#home #green        |");
        assert_eq!(r.matched, "Garden plan|#home #green        |");
        // "${title:*} ${tags:10}": own = 10 + width("0 10") = 14; 40 - 14 = 26 for the title
        let m = t("${title:*} ${tags:10}");
        assert_eq!(m.own, 14);
        let r = node_row(&m, &n, "Garden plan", 40);
        assert_eq!(r.shown, format!("{:<26} #home #gre", "Garden plan"));
        assert_eq!(r.matched, format!("{:<26} #home #green", "Garden plan"));
        assert_eq!(cols(&r.shown), 37);
        // a wide character that would cross the width: a space in its place
        assert_eq!(fit("日本語", 5), ("日本 ".to_string(), true));
        assert_eq!(fit("ab", 4), ("ab  ".to_string(), false));
        // string-to-number: no digits is 0 columns; a negative width none
        assert_eq!(node_row(&t("${title:x}|"), &n, "Garden plan", 80).shown, "|");
        assert_eq!(node_row(&t("${title:-3}|"), &n, "Garden plan", 80).shown, "Garden plan|");
    }

    // propertize'd parts gray, as the manual's example writes the tags.
    #[test]
    fn propertized_parts_are_gray() {
        let n = node();
        let m = node_template(&[("${title:*} ".to_string(), false), ("${tags:10}".to_string(), true)]);
        assert_eq!(m.text, "${title:*} ${tags:10}");
        let r = node_row(&m, &n, "Garden plan", 30);
        let (a, b) = r.gray[0];
        assert_eq!(&r.shown[a as usize..b as usize], "#home #gre");
        let m = node_template(&[("[".to_string(), true), ("${title}".to_string(), false)]);
        assert_eq!(node_row(&m, &n, "Garden plan", 30).gray, [(0, 1)]);
    }
}
