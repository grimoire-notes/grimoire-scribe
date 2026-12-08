//! Package trust (issue #426; DESIGN.md "Package consent"): where an installed package comes from, what it may
//! do, and what an install or an update would change of either, so that a change is asked about before it
//! happens; and the revocations a signed catalog lists.
//!
//! - **The source** of a package is the place its manifest came from, as one key (`source_key`): a GitHub
//!   repository (`github.com/owner/repo`, however it was named: `owner/repo`, a github.com page, a raw file of
//!   it), the folder of another https manifest, or the developer import folder. Two installs of one id are the
//!   same package only when their sources are the same; a same-id package from another source is another
//!   package, and never inherits the first one's saved data (widgetpkg.rs and apppkg.rs carry `state/` only
//!   between installs of one source, `state_carries`).
//! - **What changes** (`Changes`): the capabilities, the source and the author the manifest gives, and whether
//!   the version goes back. An update with none of these changes installs as it always did, without a question;
//!   any of them puts the trust page in front of it, with the difference in words (`consent_lines`), and the
//!   unattended update paths (Settings > Updates, Update all) leave it for the user to open.
//! - **Revocations** (`apply_revocations`): a signed catalog may list package builds its maintainers withdrew. An
//!   installed one is turned off: its code is not loaded again (the index marks it, widgetpkg.rs
//!   `package_artifact`'s callers refuse it), and nothing of the user's is touched, its saved data included.

use crate::prelude::*;

/// The source an import from `packages/import/` records: a folder on the device, never a repository, so that a
/// package tried there and the published one are two sources (DESIGN.md "Package consent").
pub const DEV_IMPORT_SOURCE: &str = "packages/import";

/// The file beside a removed package's kept `state/` that says which source it was installed from, so that only a
/// later install from that source takes the data again (`state_carries`).
pub const KEPT_SOURCE_FILE: &str = "kept-source";

/// A package's source as one key, two installs of one id being one package only when theirs are equal: a GitHub
/// repository as `github.com/owner/repo` (lower case, as GitHub matches names), another https address as its host
/// and the folder of its file, the import folder as itself; empty when nothing says where it came from.
pub fn source_key(source: &str) -> String {
    let s = source.trim();
    if s.is_empty() {
        return String::new();
    }
    if s == DEV_IMPORT_SOURCE {
        return s.to_string();
    }
    if let Some(repo) = widget_github_repo(s) {
        return format!("github.com/{}", repo.to_ascii_lowercase());
    }
    if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        let rest = rest.split(['?', '#']).next().unwrap_or("");
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let lower = path.to_ascii_lowercase();
        let dir = if lower.ends_with(".yaml") || lower.ends_with(".yml") { path.rsplit_once('/').map_or("", |(d, _)| d) } else { path.trim_end_matches('/') };
        let host = host.to_ascii_lowercase();
        return if dir.is_empty() { host } else { format!("{host}/{dir}") };
    }
    s.to_string()
}

/// Whether two sources are one: both known, and the same key.
pub fn same_source(a: &str, b: &str) -> bool {
    let (a, b) = (source_key(a), source_key(b));
    !a.is_empty() && a == b
}

/// A source as the trust page names it: its key, or that nothing says where the package came from.
pub fn source_label(source: &str) -> String {
    let k = source_key(source);
    if k == DEV_IMPORT_SOURCE {
        // TRANSLATORS: the trust page's source line for a package a developer left in the packages/import folder of
        // the Kindle's storage (a line of about 1500 px at 34 px).
        return tr("the packages/import folder on this Kindle (developer)").to_string();
    }
    if k.is_empty() {
        // TRANSLATORS: the trust page's source line when nothing says where a package came from.
        return tr("unknown").to_string();
    }
    k
}

/// A capability in plain words, as the trust pages list them (the manifest's own word for one this build does
/// not know).
pub fn capability_text(cap: &str) -> String {
    match cap {
        // TRANSLATORS: what a package may do, on the trust page's list (each about 1400 px at 34 px): a widget's
        // frame draws over the notebook page it is opened on.
        WIDGET_CAP_OVERLAY => tr("draw in its frame over your notebook").to_string(),
        // TRANSLATORS: what a package may do: it keeps settings and data of its own on the Kindle.
        WIDGET_CAP_STORAGE | APP_CAP_STORAGE => tr("keep its own saved data").to_string(),
        // TRANSLATORS: what a package may do: an app sends and receives over the Internet.
        APP_CAP_NETWORK => tr("use the Internet").to_string(),
        other => other.to_string(),
    }
}

/// A manifest's capabilities as a set: sorted, each once.
pub fn capability_set(caps: &[String]) -> Vec<String> {
    let mut v: Vec<String> = caps.iter().map(|c| c.trim().to_string()).filter(|c| !c.is_empty()).collect();
    v.sort();
    v.dedup();
    v
}

/// An installed package as a change is measured from: what its index entry and its installed manifest say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub version: String,
    pub author: String,
    pub source_url: String,
    /// the capabilities its installed manifest declares: what the user installed it with
    pub capabilities: Vec<String>,
    pub sha: String,
    pub revoked: bool,
}

/// The installed package of that kind ("app" or "widget") and id, if there is one.
pub fn installed(kind: &str, id: &str) -> Option<Installed> {
    let (it, m) = if kind == "app" {
        (app_package_installed(id)?, app_package_installed_manifest(id))
    } else {
        (widget_package_installed(id)?, widget_package_installed_manifest(id))
    };
    let author = m.as_ref().map(|m| m.author.clone()).filter(|a| !a.trim().is_empty()).unwrap_or_else(|| it.author.clone());
    Some(Installed {
        name: it.name,
        version: it.version,
        author,
        source_url: it.source_url,
        capabilities: capability_set(&m.map(|m| m.capabilities).unwrap_or_default()),
        sha: it.sha,
        revoked: it.revoked,
    })
}

/// The source a removed package's kept data was installed from (KEPT_SOURCE_FILE in its folder `dir`), if its
/// data was kept; None when there is no kept data, and an empty source for data kept by a build before 2.5,
/// which wrote no such file.
pub fn kept_source(dir: &str) -> Option<String> {
    if std::fs::metadata(format!("{dir}/state")).is_err() {
        return None;
    }
    Some(read_file_max(&format!("{dir}/{KEPT_SOURCE_FILE}"), 2048).map(|b| String::from_utf8_lossy(&b).trim().to_string()).unwrap_or_default())
}

/// The source of the saved data an id's folder `dir` holds before an install: the installed package's (its index
/// entry `entry`), else a removed one's kept data's (kept_source), else None (no data).
pub fn prior_state_source(entry: Option<&WidgetInstall>, dir: &str) -> Option<String> {
    match entry {
        Some(it) => Some(it.source_url.clone()),
        None => kept_source(dir),
    }
}

/// Whether an install from `source` takes the saved data (`state/`) its id's folder holds: only when the data
/// came from that same source (the installed package's, or a removed one's kept data). Data whose source is not
/// known is not carried.
pub fn state_carries(prior_source: Option<&str>, source: &str) -> bool {
    prior_source.is_some_and(|p| same_source(p, source))
}

/// After a remove: the folder of the removed package `dir` keeps only what the user chose. Its `.previous` copy
/// (an earlier version an update set aside) goes, and kept data says which source it was installed from.
pub fn remove_finish(dir: &str, kept: bool, source: &str) {
    let _ = std::fs::remove_dir_all(format!("{dir}{WIDGET_ID_PREVIOUS}"));
    if kept && std::fs::metadata(format!("{dir}/state")).is_ok() {
        let _ = write_file_atomic(&format!("{dir}/{KEPT_SOURCE_FILE}"), source.trim().as_bytes());
    }
}

/// What installing a manifest from a source would change of what is under its id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// the package installed under the id, if any
    pub installed: Option<Installed>,
    /// the source a removed package's kept data came from (empty: not known), when nothing is installed and data
    /// was kept
    pub kept: Option<String>,
    pub caps_added: Vec<String>,
    pub caps_removed: Vec<String>,
    /// the installed package comes from another source: this is another package with the same id
    pub other_source: bool,
    /// the author the manifest gives differs from the installed one's
    pub author_changed: bool,
    /// the version is lower than the installed one
    pub older: bool,
    /// the saved data under the id goes with the install (installed or kept, from this same source)
    pub carries: bool,
    /// the version offered
    pub version: String,
}

impl Changes {
    /// Whether the install must be asked about though the package is installed: a capability, the source or the
    /// author changes, or the version goes back. An update with none of these stays as silent as it always was.
    pub fn needs_consent(&self) -> bool {
        self.installed.is_some() && (!self.caps_added.is_empty() || !self.caps_removed.is_empty() || self.other_source || self.author_changed || self.older)
    }

    /// Whether the install deletes saved data that is there: data of another (or an unknown) source.
    pub fn deletes_data(&self) -> bool {
        (self.installed.is_some() || self.kept.is_some()) && !self.carries
    }
}

/// What installing a package (its capabilities `caps`, `author` and `version`, from `source`) changes, measured
/// from `installed` (the package under its id, if any) or, when nothing is installed, `kept` (the source of data a
/// removed one kept). Pure: changes() reads the two from the disk.
pub fn changes_from(installed: Option<Installed>, kept: Option<String>, caps: &[String], author: &str, version: &str, source: &str) -> Changes {
    let caps = capability_set(caps);
    let mut c = Changes { version: version.to_string(), ..Default::default() };
    if let Some(it) = installed {
        c.caps_added = caps.iter().filter(|x| !it.capabilities.contains(x)).cloned().collect();
        c.caps_removed = it.capabilities.iter().filter(|x| !caps.contains(x)).cloned().collect();
        c.other_source = !same_source(&it.source_url, source);
        c.author_changed = it.author.trim() != author.trim();
        c.older = update_version_cmp(version, &it.version) < 0;
        c.carries = !c.other_source;
        c.installed = Some(it);
    } else if let Some(k) = kept {
        c.carries = same_source(&k, source);
        c.kept = Some(k);
    }
    c
}

/// changes_from what is installed under the id of that kind ("app" or "widget"), or kept in its folder.
pub fn changes(kind: &str, id: &str, caps: &[String], author: &str, version: &str, source: &str) -> Changes {
    let it = installed(kind, id);
    let kept = if it.is_none() { kept_source(&if kind == "app" { app_package_dir(id) } else { widget_package_dir(id) }) } else { None };
    changes_from(it, kept, caps, author, version, source)
}

fn caps_words(caps: &[String]) -> String {
    caps.iter().map(|c| capability_text(c)).collect::<Vec<_>>().join(", ")
}

/// The trust page's lines for an install: where it comes from and what it may do, then what it changes of the
/// package installed under its id (a replace, a downgrade, another source or author, capabilities added or taken
/// away) and what becomes of saved data. The Store's trust page and the Packages page's show the same.
pub fn consent_lines(c: &Changes, caps: &[String], source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    // TRANSLATORS: the trust page, one line each (a page about 1500 px wide at 34 px, a line may wrap to two):
    // where the package comes from. %s is a repository (github.com/owner/repo) or a web address's folder.
    csnprintf!(&mut line, 600, tr("Source: %s"), &source_label(source));
    out.push(line.clone());
    let caps = capability_set(caps);
    if caps.is_empty() {
        // TRANSLATORS: the trust page: the package declares no capability (it only draws in its own frame or page).
        out.push(tr("It asks for no permissions.").to_string());
    } else {
        // TRANSLATORS: the trust page: what the package may do. %s is a list such as "keep its own saved data, use
        // the Internet".
        csnprintf!(&mut line, 600, tr("It may: %s."), &caps_words(&caps));
        out.push(line.clone());
    }
    if let Some(it) = &c.installed {
        if c.older {
            // TRANSLATORS: the trust page, when the install would go back to a lower version. %1$s is the offered
            // version, %2$s the installed one.
            csnprintf!(&mut line, 600, tr("Warning: version %s is OLDER than the installed %s."), &c.version, &it.version);
            out.push(line.clone());
        }
        if c.other_source {
            // TRANSLATORS: the trust page: the offered package has the installed one's id but comes from elsewhere.
            // %s is the installed one's source.
            csnprintf!(&mut line, 600, tr("It replaces a package of the same id from another source (%s)."), &source_label(&it.source_url));
            out.push(line.clone());
        } else {
            // TRANSLATORS: the trust page, for an update of an installed package. %1$s is its name, %2$s the
            // installed version.
            csnprintf!(&mut line, 600, tr("It replaces %s %s."), &it.name, &it.version);
            out.push(line.clone());
        }
        if c.author_changed {
            // TRANSLATORS: the trust page: the manifest names another author than the installed package's. %s is
            // the installed one's author.
            csnprintf!(&mut line, 600, tr("The author changed (it was %s)."), &it.author);
            out.push(line.clone());
        }
        if !c.caps_added.is_empty() {
            // TRANSLATORS: the trust page: capabilities the update adds. %s is a list, as in "It may: %s."
            csnprintf!(&mut line, 600, tr("New: it may %s."), &caps_words(&c.caps_added));
            out.push(line.clone());
        }
        if !c.caps_removed.is_empty() {
            // TRANSLATORS: the trust page: capabilities the update gives up. %s is a list, as in "It may: %s."
            csnprintf!(&mut line, 600, tr("No longer: %s."), &caps_words(&c.caps_removed));
            out.push(line.clone());
        }
    }
    if c.deletes_data() {
        // TRANSLATORS: the trust page: saved data under this id is another source's, and the install deletes it.
        out.push(tr("The saved data already there is another source's: it is deleted.").to_string());
    } else if c.carries && c.installed.is_none() {
        // TRANSLATORS: the trust page: an earlier install from the same source kept its data, and this one takes it.
        out.push(tr("It takes back the data its earlier install kept.").to_string());
    }
    out
}

/// Draws the trust page's consent lines (consent_lines) from the top of `r`, each on one line or, when it is
/// longer, on two. The y below the last line drawn.
pub fn consent_draw(c: &mut Canvas, r: Rect, lines: &[String]) -> i32 {
    let px = ui_small_size();
    let one = font_ascent(FontFace::Regular, px) + font_descent(FontFace::Regular, px) + ui_px(8.0);
    let mut y = r.y;
    for line in lines {
        let two = font_measure(FontFace::Regular, px, line) > r.w;
        let h = if two { 2 * one } else { one };
        if y + h > r.y + r.h {
            break;
        }
        ui_text(c, FontFace::Regular, px, px * 0.85, Rect::new(r.x, y, r.w, h), line, 2, false, 0);
        y += h;
    }
    y
}

// ---- revocations ----

/// One withdrawn build a signed catalog lists: a package id, and the SHA-256 of the artifact withdrawn (empty:
/// every build of the id).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Revocation {
    pub id: String,
    pub sha256: String,
}

impl Revocation {
    pub fn matches(&self, id: &str, sha: &str) -> bool {
        self.id == id && (self.sha256.is_empty() || self.sha256.eq_ignore_ascii_case(sha))
    }
}

/// Where the last verified catalog's revocations are kept, for the checks that run without the catalog (an install
/// from a repository, a load).
fn revoked_path() -> String {
    format!("{}/packages/revoked.txt", store_root())
}

/// The revocations kept from the last verified catalog: a line is `id sha256`, or `id *` for every build.
pub fn revocations_load() -> Vec<Revocation> {
    let Some(b) = read_file_max(&revoked_path(), 256 * 1024) else { return Vec::new() };
    String::from_utf8_lossy(&b)
        .lines()
        .filter_map(|l| {
            let (id, sha) = l.trim().split_once(' ')?;
            let sha = sha.trim();
            (widget_id_ok(id) && (sha == "*" || crate::widgetpkg::sha_ok(sha))).then(|| Revocation { id: id.to_string(), sha256: if sha == "*" { String::new() } else { sha.to_ascii_lowercase() } })
        })
        .collect()
}

/// Whether a build (its id and artifact SHA-256) is withdrawn by the last verified catalog.
pub fn revoked(id: &str, sha: &str) -> bool {
    revocations_load().iter().any(|r| r.matches(id, sha))
}

/// A verified catalog's revocations: kept for the checks without it (`revoked`), and every installed build they
/// list turned off, one way (its index entry marked: its code no longer loads; its files and saved data stay until
/// the user removes it). The names of the packages turned off now.
pub fn apply_revocations(list: &[Revocation]) -> Vec<String> {
    let mut text = String::new();
    for r in list {
        text.push_str(&r.id);
        text.push(' ');
        text.push_str(if r.sha256.is_empty() { "*" } else { &r.sha256 });
        text.push('\n');
    }
    let had = read_file_max(&revoked_path(), 256 * 1024).unwrap_or_default();
    if had != text.as_bytes() {
        mkdir_p(&format!("{}/packages", store_root()));
        let _ = write_file_atomic(&revoked_path(), text.as_bytes());
    }
    let mut off = Vec::new();
    let mut widgets = widget_package_index_load();
    let mut changed = false;
    for it in widgets.iter_mut().filter(|it| !it.revoked && list.iter().any(|r| r.matches(&it.id, &it.sha))) {
        it.revoked = true;
        changed = true;
        off.push(it.name.clone());
    }
    if changed && widget_package_index_save(&widgets) == 0 {
        widget_catalog_invalidate();
    }
    let mut apps = app_package_index_load();
    changed = false;
    for it in apps.iter_mut().filter(|it| !it.revoked && list.iter().any(|r| r.matches(&it.id, &it.sha))) {
        it.revoked = true;
        changed = true;
        off.push(it.name.clone());
    }
    if changed {
        app_package_index_save(&apps);
    }
    for name in &off {
        qlog!("packages: %s was withdrawn by the catalog; its code is turned off, its data kept", name);
    }
    off
}

/// Whether an installed package's code may load: not turned off by a revocation (its entry's mark, or the kept list).
pub fn package_withdrawn(it: &WidgetInstall) -> bool {
    it.revoked || revoked(&it.id, &it.sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256::sha256_of;

    fn inst(source: &str, author: &str, version: &str, caps: &[&str]) -> Installed {
        Installed {
            name: "Timer".into(),
            version: version.into(),
            author: author.into(),
            source_url: source.into(),
            capabilities: capability_set(&caps.iter().map(|c| c.to_string()).collect::<Vec<_>>()),
            sha: "00".repeat(32),
            revoked: false,
        }
    }

    fn caps(c: &[&str]) -> Vec<String> {
        c.iter().map(|c| c.to_string()).collect()
    }

    // One repository however it is named; another repository, host or folder is another source.
    #[test]
    fn a_source_is_one_key_however_it_is_named() {
        let k = "github.com/jane/wordle";
        assert_eq!(source_key("jane/wordle"), k);
        assert_eq!(source_key("https://github.com/Jane/Wordle"), k);
        assert_eq!(source_key("https://github.com/jane/wordle.git"), k);
        assert_eq!(source_key("https://raw.githubusercontent.com/jane/wordle/main/package.yaml"), k);
        assert!(same_source("jane/wordle", "https://raw.githubusercontent.com/jane/wordle/v2/package.yaml"));
        assert!(!same_source("jane/wordle", "someone/gri-wordle"));
        assert_eq!(source_key("https://example.org/pkgs/timer/package.yaml"), "example.org/pkgs/timer");
        assert!(!same_source("https://example.org/a/package.yaml", "https://example.org/b/package.yaml"));
        assert_eq!(source_key(DEV_IMPORT_SOURCE), DEV_IMPORT_SOURCE);
        assert!(!same_source(DEV_IMPORT_SOURCE, "jane/wordle"));
        // (nothing known is never the same as anything, itself included)
        assert!(!same_source("", ""));
    }

    // An update from the same source, author and capabilities is silent; each changed field asks, and a lower
    // version asks with its warning.
    #[test]
    fn each_changed_field_asks_and_an_unchanged_update_does_not() {
        let src = "https://raw.githubusercontent.com/grimoire-notes/package-store-contents/main/packages/t/package.yaml";
        let now = || Some(inst(src, "Jane", "1.0.0", &["storage:widget-local"]));
        let same = changes_from(now(), None, &caps(&["storage:widget-local"]), "Jane", "1.1.0", src);
        assert!(!same.needs_consent() && same.carries && !same.deletes_data());
        let added = changes_from(now(), None, &caps(&["storage:widget-local", "editor:overlay"]), "Jane", "1.1.0", src);
        assert!(added.needs_consent());
        assert_eq!(added.caps_added, caps(&["editor:overlay"]));
        let removed = changes_from(now(), None, &caps(&[]), "Jane", "1.1.0", src);
        assert!(removed.needs_consent());
        assert_eq!(removed.caps_removed, caps(&["storage:widget-local"]));
        let author = changes_from(now(), None, &caps(&["storage:widget-local"]), "Someone else", "1.1.0", src);
        assert!(author.needs_consent() && author.author_changed && author.carries);
        let moved = changes_from(now(), None, &caps(&["storage:widget-local"]), "Jane", "1.1.0", "jane/timer");
        assert!(moved.needs_consent() && moved.other_source && !moved.carries && moved.deletes_data());
        let older = changes_from(now(), None, &caps(&["storage:widget-local"]), "Jane", "0.9.0", src);
        assert!(older.needs_consent() && older.older);
        let lines = consent_lines(&older, &caps(&["storage:widget-local"]), src);
        assert!(lines.iter().any(|l| l.contains("OLDER") && l.contains("1.0.0")), "{lines:?}");
        assert!(consent_lines(&moved, &[], "jane/timer").iter().any(|l| l.contains("another source")));
        assert!(consent_lines(&added, &caps(&["editor:overlay"]), src).iter().any(|l| l.starts_with("New: it may draw")));
        // (a fresh install asks once, at its trust page, and is no "change")
        let fresh = changes_from(None, None, &caps(&["network:http"]), "Jane", "1.0.0", src);
        assert!(!fresh.needs_consent() && !fresh.deletes_data());
        let lines = consent_lines(&fresh, &caps(&["network:http"]), src);
        assert_eq!(lines[0], "Source: github.com/grimoire-notes/package-store-contents");
        assert_eq!(lines[1], "It may: use the Internet.");
    }

    // Data a removed package kept goes to a later install from its source only; data of an unknown source (kept
    // before sources were recorded) is not carried.
    #[test]
    fn kept_data_goes_back_to_its_own_source_only() {
        let c = changes_from(None, Some("jane/hiragana".into()), &[], "n", "1.0.0", "https://github.com/jane/hiragana");
        assert!(c.carries && !c.deletes_data());
        let c = changes_from(None, Some("jane/hiragana".into()), &[], "n", "1.0.0", "other/hiragana");
        assert!(!c.carries && c.deletes_data());
        let c = changes_from(None, Some(String::new()), &[], "n", "1.0.0", "jane/hiragana");
        assert!(!c.carries && c.deletes_data());
        assert!(state_carries(Some("jane/hiragana"), "jane/hiragana"));
        assert!(!state_carries(Some(""), "jane/hiragana"));
        assert!(!state_carries(None, "jane/hiragana"));
    }

    fn temp_root(name: &str) -> std::path::PathBuf {
        let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let root = base.join(format!("grimoire-trust-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert_eq!(store_init(root.to_str().unwrap()), 0);
        root
    }

    fn widget_yaml(version: &str, bytes: &[u8]) -> String {
        format!(
            "name: Timer\nid: com.example.timer\ntype: widget\nversion: {version}\nauthor: Jane\ndescription: A timer.\nlicense: MIT\nmin_grimoire_version: 2.0.0\nplatforms: [all]\nartifact:\n  path: module.bin\n  sha256: {}\n  size: {}\ncapabilities: [editor:overlay, storage:widget-local]\nspec:\n  runtime: wasm\n  entry: _start\n  size:\n    mode: fixed\n    default: [220, 160]\n",
            sha256_of(bytes),
            bytes.len()
        )
    }

    // Saved data goes with an update from the package's own source, and with nothing else: a same-id package from
    // another source starts empty, the old data and the set-aside copy deleted. Uninstall keeps the data only when
    // asked (with its source beside it, for a later install from that source alone) and else leaves nothing.
    #[test]
    fn saved_data_goes_only_to_installs_from_its_own_source() {
        let root = temp_root("state");
        let dir = root.join("packages/widgets/com.example.timer");
        let state = dir.join("state");
        let previous = root.join("packages/widgets/com.example.timer.previous");
        let a = "https://github.com/jane/timer";
        let b = "https://github.com/someone/timer";
        let put = || {
            std::fs::create_dir_all(&state).unwrap();
            std::fs::write(state.join("runtime.bin"), b"saved").unwrap();
        };
        widget_package_install(&widget_yaml("1.0.0", b"one"), b"one", a, 1860, 2400).unwrap();
        put();
        // an update from the same source (named another way) keeps it
        widget_package_install(&widget_yaml("1.1.0", b"two"), b"two", "jane/timer", 1860, 2400).unwrap();
        assert_eq!(std::fs::read(state.join("runtime.bin")).unwrap(), b"saved");
        assert!(previous.is_dir(), "the set-aside copy of a same-source update stays");
        // the same id from another source: no data carried, none left behind
        widget_package_install(&widget_yaml("1.2.0", b"three"), b"three", b, 1860, 2400).unwrap();
        assert!(!state.exists() && !previous.exists());
        // uninstall, keeping the data: it stays, with its source
        put();
        widget_package_remove("com.example.timer", true).unwrap();
        assert!(state.join("runtime.bin").is_file() && !previous.exists());
        assert_eq!(kept_source(dir.to_str().unwrap()).as_deref(), Some(b));
        // a later install from another source does not take it
        widget_package_install(&widget_yaml("1.2.0", b"three"), b"three", a, 1860, 2400).unwrap();
        assert!(!state.exists());
        // kept data goes back to its own source
        put();
        widget_package_remove("com.example.timer", true).unwrap();
        widget_package_install(&widget_yaml("1.2.0", b"three"), b"three", a, 1860, 2400).unwrap();
        assert_eq!(std::fs::read(state.join("runtime.bin")).unwrap(), b"saved");
        assert!(!dir.join(KEPT_SOURCE_FILE).exists() && !previous.exists());
        // uninstall and delete: nothing of it is left
        widget_package_install(&widget_yaml("1.3.0", b"four"), b"four", a, 1860, 2400).unwrap();
        assert!(previous.is_dir());
        widget_package_remove("com.example.timer", false).unwrap();
        assert!(!dir.exists() && !previous.exists());
        // data kept by a build that wrote no source is not carried
        put();
        widget_package_install(&widget_yaml("1.3.0", b"four"), b"four", a, 1860, 2400).unwrap();
        assert!(!state.exists());
    }

    // An app's uninstall: delete leaves nothing, keep leaves its saved data and source.
    #[test]
    fn an_apps_uninstall_keeps_or_deletes_its_data() {
        let root = temp_root("app-state");
        let yaml = |bytes: &[u8]| format!(
            "name: App\nid: com.example.app\ntype: app\nversion: 1.0.0\nauthor: Tests\ndescription: An app.\nlicense: MIT\nartifact:\n  path: app.wasm\n  sha256: {}\n  size: {}\nspec:\n  runtime: wasm\n  entry: _start\n",
            sha256_of(bytes),
            bytes.len()
        );
        let dir = root.join("packages/apps/com.example.app");
        let src = "https://github.com/tests/app";
        app_package_install(&yaml(b"one"), b"one", None, src, 1860, 2400).unwrap();
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::write(dir.join("state/settings.json"), b"{}").unwrap();
        app_package_remove("com.example.app", true).unwrap();
        assert!(dir.join("state/settings.json").is_file());
        assert_eq!(kept_source(dir.to_str().unwrap()).as_deref(), Some(src));
        app_package_install(&yaml(b"one"), b"one", None, src, 1860, 2400).unwrap();
        assert!(dir.join("state/settings.json").is_file());
        app_package_remove("com.example.app", false).unwrap();
        assert!(!dir.exists());
    }

    #[test]
    fn a_revocation_names_a_build_or_every_build() {
        let one = Revocation { id: "com.example.timer".into(), sha256: "ab".repeat(32) };
        let all = Revocation { id: "com.example.timer".into(), sha256: String::new() };
        assert!(one.matches("com.example.timer", &"AB".repeat(32)));
        assert!(!one.matches("com.example.timer", &"cd".repeat(32)));
        assert!(!one.matches("com.example.other", &"ab".repeat(32)));
        assert!(all.matches("com.example.timer", &"cd".repeat(32)));
    }
}
