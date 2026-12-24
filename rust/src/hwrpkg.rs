//! Recognizer packages (issue #595): what reads handwriting for Find, a package kind beside apps and widgets.
//!
//! A recognizer is a `package.yaml` with `type: recognizer` and one artifact, `model.bin` (tools/hwr/README.md,
//! "The model file"): the network's weights, its alphabet and word list, and the language model it reads with,
//! carried after the word list. It is data, not code: nothing of it runs but Grimoire's own reader (hwr.rs,
//! hwrread.rs), which refuses a file that is not exactly what its header says. So a recognizer asks for no
//! capability, has no settings, no icon file and no saved data.
//!
//! Installed under `packages/recognizers/<id>/`: the manifest, the artifact, and `source.txt`, where it came from.
//! There is no index: the folder is the record, and the artifact's SHA-256 is checked against the manifest's on
//! every load, and against the catalog's withdrawals (pkgtrust.rs `revoked`).

use crate::hwr::Model;
use crate::hwrread::Lm;
use crate::prelude::*;
use crate::sha256::sha256_of;
use crate::widgetpkg::{artifact_path_ok, semver_ok, sha_ok};

pub const RECOGNIZER_PKG_DIR: &str = "packages/recognizers";
/// How many recognizers may be installed at once.
pub const RECOGNIZER_PKG_COUNT_MAX: usize = 16;
const SOURCE_FILE: &str = "source.txt";

pub fn recognizer_package_dir(id: &str) -> String {
    format!("{}/{RECOGNIZER_PKG_DIR}/{id}", store_root())
}

/// The manifest rules of a recognizer: those every package has (id, name, version, platforms, a safe artifact
/// path with its digest and size), and none of an app's or a widget's: no capability, setting or runtime.
pub fn recognizer_package_validate(p: &WidgetPackage) -> Result<(), String> {
    if p.type_ != "recognizer" {
        // TRANSLATORS: a recognizer's install error: what was fetched is another kind of package. A recognizer reads
        // handwriting for Find. No full stop.
        return Err(tr("This repository is not a recognizer package").into());
    }
    if !widget_id_ok(&p.id) {
        return Err("`id` must be lowercase letters, digits, dots and hyphens".into());
    }
    if p.name.trim().is_empty() {
        return Err("`name` is missing".into());
    }
    for (field, text) in [("name", &p.name), ("version", &p.version), ("author", &p.author), ("description", &p.description)] {
        if text.len() > WIDGET_PKG_TEXT_MAX {
            return Err(format!("`{field}` is longer than {WIDGET_PKG_TEXT_MAX} bytes"));
        }
    }
    for (field, text) in [("name", &p.name), ("author", &p.author)] {
        if !identity_text_ok(text) {
            return Err(format!("`{field}` holds a control character or one that is not seen"));
        }
    }
    if !semver_ok(&p.version) {
        return Err(format!("`version` (`{}`) is not a valid version", p.version));
    }
    if !p.min_grimoire_version.is_empty() {
        if !update_version_key(&p.min_grimoire_version, &mut [0; 3]) {
            return Err("`min_grimoire_version` is not a valid version".into());
        }
        if update_version_cmp(GRIMOIRE_VERSION, &p.min_grimoire_version) < 0 {
            // TRANSLATORS: a recognizer's install or update error. %s is a version of Grimoire.
            return Err(cformat!(tr("This recognizer needs Grimoire %s or newer."), &p.min_grimoire_version));
        }
    }
    if p.platforms.is_empty() {
        return Err("`platforms` is an empty list (omit it to mean all devices)".into());
    }
    for name in &p.platforms {
        if !widget_platform_known(name) {
            return Err(format!("Unknown platform '{name}'."));
        }
    }
    if !p.platforms.iter().any(|x| x == "all") && !widget_platform_supported(&p.platforms) {
        // TRANSLATORS: a recognizer's install or update error.
        return Err(tr("This recognizer does not support your device.").into());
    }
    if !p.capabilities.is_empty() {
        return Err("A recognizer asks for no capabilities: it is read, never run".into());
    }
    if !p.settings.is_empty() {
        return Err("A recognizer has no settings".into());
    }
    if !p.spec.runtime.trim().is_empty() || !p.spec.entry.trim().is_empty() || !p.spec.icon.trim().is_empty() {
        return Err("A recognizer has no `spec`: no runtime, entry or icon".into());
    }
    if !artifact_path_ok(&p.artifact.path) {
        return Err("`artifact.path` is not a safe relative path (it cannot be package.yaml or inside state/)".into());
    }
    if p.artifact.path.contains('/') || p.artifact.path == SOURCE_FILE {
        return Err("`artifact.path` must be a file name at the package's top, other than source.txt".into());
    }
    if !sha_ok(&p.artifact.sha256) {
        return Err("`artifact.sha256` is not a SHA-256 digest".into());
    }
    if p.artifact.size == 0 || p.artifact.size > WIDGET_PKG_ARTIFACT_MAX {
        return Err("`artifact.size` is outside the allowed size".into());
    }
    Ok(())
}

/// Whether a model file reads, with the language model it carries if it carries one.
fn model_reads(artifact: &[u8]) -> Result<Model, String> {
    // TRANSLATORS: a recognizer's install or update error. The model is what it reads handwriting with. %s is what is
    // wrong with the file, in English.
    let m = Model::parse(artifact).map_err(|e| cformat!(tr("The recognizer's model does not read: %s."), &e.to_string()))?;
    if !m.lm.is_empty() {
        // TRANSLATORS: a recognizer's install or update error. The language model is what it knows of a language's
        // words. %s is what is wrong with the file, in English.
        Lm::parse(&m.lm).map_err(|e| cformat!(tr("The recognizer's language model does not read: %s."), &e.to_string()))?;
    }
    Ok(m)
}

/// Installs a recognizer's manifest and artifact, after the checks again: the manifest's rules, the artifact's size
/// and SHA-256, the catalog's withdrawals, and the model file read whole. The version it replaces is swapped out
/// whole and removed.
pub fn recognizer_package_install(manifest: &str, artifact: &[u8], source_url: &str) -> Result<WidgetInstall, String> {
    let p = widget_package_parse(manifest)?;
    recognizer_package_validate(&p)?;
    let (want_sha, want_size) = widget_package_artifact_digest(&p);
    if want_size != artifact.len() as u64 {
        return Err(crate::widgetpkg::artifact_size_error(artifact.len(), want_size));
    }
    let got = sha256_of(artifact);
    if !got.eq_ignore_ascii_case(want_sha) {
        return Err(tr("The artifact's SHA-256 does not match the manifest.").into());
    }
    if revoked(&p.id, &got) {
        return Err(tr(PACKAGE_REVOKED).into());
    }
    model_reads(artifact)?;
    let installed = recognizer_package_list();
    if installed.len() >= RECOGNIZER_PKG_COUNT_MAX && !installed.iter().any(|x| x.id == p.id) {
        // TRANSLATORS: a recognizer's install error: as many as Grimoire keeps are installed.
        return Err(tr("No more recognizers can be installed.").into());
    }
    let base = format!("{}/{RECOGNIZER_PKG_DIR}", store_root());
    let stage = format!("{base}/.install-{}", std::process::id());
    let _ = std::fs::remove_dir_all(&stage);
    if std::fs::create_dir_all(&stage).is_err() {
        // TRANSLATORS: a recognizer's install or update error (the storage would not take it).
        return Err(tr("Could not make the recognizer's folder.").into());
    }
    let wrote = write_file_atomic(&format!("{stage}/package.yaml"), manifest.as_bytes()) == 0
        && write_file_atomic(&format!("{stage}/{}", p.artifact.path), artifact) == 0
        && write_file_atomic(&format!("{stage}/{SOURCE_FILE}"), source_url.trim().as_bytes()) == 0;
    if !wrote {
        let _ = std::fs::remove_dir_all(&stage);
        // TRANSLATORS: a recognizer's install or update error (the storage would not take it).
        return Err(tr("Could not write the recognizer.").into());
    }
    let dir = recognizer_package_dir(&p.id);
    let old = format!("{dir}{WIDGET_ID_PREVIOUS}");
    let _ = std::fs::remove_dir_all(&old);
    if std::fs::metadata(&dir).is_ok() && std::fs::rename(&dir, &old).is_err() {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(tr("Could not move the installed version aside.").into());
    }
    if let Err(e) = std::fs::rename(&stage, &dir) {
        if std::fs::metadata(&old).is_ok() {
            let _ = std::fs::rename(&old, &dir);
        }
        let _ = std::fs::remove_dir_all(&stage);
        // TRANSLATORS: a recognizer's install or update error. %s is the system's own error, in English.
        return Err(cformat!(tr("Could not put the recognizer in place: %s"), &e.to_string()));
    }
    let _ = std::fs::remove_dir_all(&old);
    // TRANSLATORS: a recognizer's install or update error: its files are there, but do not read as a recognizer's.
    recognizer_package_installed(&p.id).ok_or_else(|| tr("The recognizer did not install.").to_string())
}

/// An installed recognizer's manifest, when its folder holds one of the kind under its own id.
pub fn recognizer_package_installed_manifest(id: &str) -> Option<WidgetPackage> {
    if !widget_id_ok(id) {
        return None;
    }
    let data = read_file_max(&format!("{}/package.yaml", recognizer_package_dir(id)), WIDGET_PKG_MANIFEST_MAX)?;
    let m = widget_package_parse(&String::from_utf8_lossy(&data)).ok()?;
    (m.id == id && m.type_ == "recognizer").then_some(m)
}

/// An installed recognizer as the Store lists installed packages: its manifest's names, the digest it gives, when
/// it was installed (its manifest's time) and where from.
pub fn recognizer_package_installed(id: &str) -> Option<WidgetInstall> {
    let m = recognizer_package_installed_manifest(id)?;
    let dir = recognizer_package_dir(id);
    let installed_at = std::fs::metadata(format!("{dir}/package.yaml"))
        .and_then(|md| md.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    let source_url = read_file_max(&format!("{dir}/{SOURCE_FILE}"), 4096)
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .unwrap_or_default();
    let (sha, _) = widget_package_artifact_digest(&m);
    Some(WidgetInstall {
        id: m.id.clone(),
        name: m.name.clone(),
        version: m.version.clone(),
        author: m.author.clone(),
        description: m.description.clone(),
        icon: String::new(),
        path: format!("{RECOGNIZER_PKG_DIR}/{}/{}", m.id, m.artifact.path),
        sha: sha.to_ascii_lowercase(),
        installed_at,
        source_url,
        revoked: false,
    })
}

/// The recognizers installed, by name.
pub fn recognizer_package_list() -> Vec<WidgetInstall> {
    let Ok(rd) = std::fs::read_dir(format!("{}/{RECOGNIZER_PKG_DIR}", store_root())) else {
        return Vec::new();
    };
    let mut out: Vec<WidgetInstall> = rd
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .filter_map(|n| recognizer_package_installed(&n))
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    out.truncate(RECOGNIZER_PKG_COUNT_MAX);
    out
}

/// Removes an installed recognizer, all of it.
pub fn recognizer_package_remove(id: &str) -> Result<(), String> {
    if !widget_id_ok(id) {
        return Err("That id is not a recognizer package's.".into());
    }
    let dir = recognizer_package_dir(id);
    let _ = std::fs::remove_dir_all(&dir);
    remove_finish(&dir, false, "");
    if std::fs::metadata(&dir).is_ok() {
        return Err("Could not remove the recognizer.".into());
    }
    Ok(())
}

/// The recognizer Find reads with: of those installed and not withdrawn, the one installed last.
pub fn recognizer_active() -> Option<WidgetInstall> {
    recognizer_package_list()
        .into_iter()
        .filter(|it| !package_withdrawn(it))
        .max_by(|a, b| a.installed_at.cmp(&b.installed_at).then(b.id.cmp(&a.id)))
}

/// A loaded recognizer: its install record, its network and the language model it carries.
pub struct Recognizer {
    pub it: WidgetInstall,
    pub model: Model,
    pub lm: Option<Lm>,
}

impl Recognizer {
    /// A stamp for what this recognizer read: its id, version, the first 16 of its digest, and the feature spec,
    /// so text read by another (or by this one's earlier build) is known for what it is and read again.
    pub fn stamp(&self) -> String {
        format!("{} {} {} {}", self.it.id, self.it.version, &self.it.sha[..16.min(self.it.sha.len())], crate::hwr::SPEC_VERSION)
    }
}

/// Loads an installed recognizer, its artifact checked again as at the install: a plain file in its own folder, no
/// larger than an artifact may be, of the SHA-256 its manifest gives and not withdrawn, and the model file read
/// whole (with the language model it carries).
pub fn recognizer_load(id: &str) -> Result<Recognizer, String> {
    let it = recognizer_package_installed(id).ok_or("That recognizer is no longer installed.")?;
    let m = recognizer_package_installed_manifest(id).ok_or("That recognizer is no longer installed.")?;
    if package_withdrawn(&it) {
        return Err(tr(PACKAGE_REVOKED).into());
    }
    let path = format!("{}/{}", recognizer_package_dir(id), m.artifact.path);
    let md = std::fs::symlink_metadata(&path).map_err(|_| "The recognizer's model is missing.".to_string())?;
    if !md.file_type().is_file() {
        return Err("The recognizer's model is not a plain file.".into());
    }
    let blob = read_file_max(&path, WIDGET_PKG_ARTIFACT_MAX as usize).ok_or("The recognizer's model could not be read.")?;
    if !sha256_of(&blob).eq_ignore_ascii_case(&it.sha) {
        return Err("The recognizer's model is not the one its manifest names.".into());
    }
    let model = model_reads(&blob)?;
    let lm = if model.lm.is_empty() { None } else { Some(Lm::parse(&model.lm)?) };
    Ok(Recognizer { it, model, lm })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY_MODEL: &[u8] = include_bytes!("../../tools/hwr/fixtures/tiny/model.bin");

    /// A store root of the test's own (the root is the thread's), gone at the end.
    struct Root(std::path::PathBuf);
    impl Root {
        fn new(name: &str) -> Root {
            let root = std::env::temp_dir().join(format!("grimoire-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            assert_eq!(store_init(root.to_str().unwrap()), 0);
            Root(root)
        }
    }
    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn manifest(id: &str, version: &str, blob: &[u8], extra: &str) -> String {
        format!(
            "name: Handwriting (test)\nid: {id}\nversion: {version}\ntype: recognizer\nauthor: Grimoire\n\
             description: A test.\nlicense: GPL-3.0-or-later\nplatforms: [all]\n{extra}artifact:\n  path: model.bin\n  \
             sha256: {}\n  size: {}\n",
            sha256_of(blob),
            blob.len()
        )
    }

    #[test]
    fn a_recognizer_installs_lists_loads_and_goes() {
        let _root = Root::new("hwrpkg");
        assert!(recognizer_active().is_none());
        let it = recognizer_package_install(&manifest("org.example.hwr", "1.0.0", TINY_MODEL, ""), TINY_MODEL, "https://example.org/hwr")
            .expect("installs");
        assert_eq!((it.id.as_str(), it.version.as_str(), it.source_url.as_str()), ("org.example.hwr", "1.0.0", "https://example.org/hwr"));
        assert_eq!(recognizer_package_list().len(), 1);
        let r = recognizer_load("org.example.hwr").expect("loads");
        assert_eq!(r.model.alphabet.len(), 95);
        assert!(r.lm.is_none());
        assert!(r.stamp().starts_with("org.example.hwr 1.0.0 "));
        assert_eq!(recognizer_active().map(|a| a.id), Some("org.example.hwr".to_string()));

        // an update replaces it whole
        recognizer_package_install(&manifest("org.example.hwr", "1.1.0", TINY_MODEL, ""), TINY_MODEL, "https://example.org/hwr").unwrap();
        assert_eq!(recognizer_package_list().len(), 1);
        assert_eq!(recognizer_package_installed("org.example.hwr").unwrap().version, "1.1.0");
        assert!(std::fs::metadata(format!("{}{WIDGET_ID_PREVIOUS}", recognizer_package_dir("org.example.hwr"))).is_err());

        // a model file changed after the install does not load
        let path = format!("{}/model.bin", recognizer_package_dir("org.example.hwr"));
        let mut changed = TINY_MODEL.to_vec();
        let at = changed.len() - 30;
        changed[at] ^= 1;
        std::fs::write(&path, &changed).unwrap();
        assert!(recognizer_load("org.example.hwr").is_err(), "another file than the manifest names");

        recognizer_package_remove("org.example.hwr").unwrap();
        assert!(recognizer_package_list().is_empty());
        assert!(recognizer_load("org.example.hwr").is_err());
    }

    #[test]
    fn what_a_recognizer_is_refused_for() {
        let _root = Root::new("hwrpkg-refused");
        let ok = manifest("org.example.hwr", "1.0.0", TINY_MODEL, "");
        let short = &TINY_MODEL[..TINY_MODEL.len() - 1];
        assert!(recognizer_package_install(&ok, short, "").is_err(), "a byte short of the manifest's size");
        let not_a_model = vec![7u8; TINY_MODEL.len()];
        let m = manifest("org.example.hwr", "1.0.0", &not_a_model, "");
        assert!(recognizer_package_install(&m, &not_a_model, "").unwrap_err().contains("does not read"), "a file that is no model");
        let m = manifest("org.example.hwr", "1.0.0", TINY_MODEL, "capabilities: [network:http]\n");
        assert!(recognizer_package_install(&m, TINY_MODEL, "").is_err(), "a capability");
        let m = ok.replace("type: recognizer", "type: app");
        assert!(recognizer_package_install(&m, TINY_MODEL, "").is_err(), "another kind");
        let m = ok.replace("path: model.bin", "path: sub/model.bin");
        assert!(recognizer_package_install(&m, TINY_MODEL, "").is_err(), "a model in a folder");
        assert!(recognizer_package_list().is_empty(), "nothing installed by any of them");
    }
}
