//! Grimoire, a handwriting notebook for the Kindle Scribe: the Rust port of the C tree in ../src,
//! one module per C file, under the same names (rust/PORTING.md has the rules and the map). The
//! design record is the C's comments, carried over: docs/DESIGN.md and docs/FORMAT.md are the
//! architecture and the byte-exact formats.
//!
//! The C has one namespace, its headers included where needed; here `prelude` re-exports every
//! header's module, and each module starts with `use crate::prelude::*;`, so a call reads as the C
//! call it translates (`canvas_fill(c, r, 0)`, `qlog!("...")`). The platform modules
//! (display_fbink, input_evdev, light_kindle; sim_sdl; platform_none) are not in the prelude: their
//! functions reach the rest through display.rs, input.rs and light.rs, as display.h, input.h and
//! light.h are implemented by one platform file per build in the C.

// Three of clippy's lints would change what the port keeps: functions take the C's arguments,
// however many (the signatures are the contract between the modules, PORTING.md); loops over an
// index stay loops over the index the C writes; and a cast to a libc type's width stays where that
// width differs by target (time_t, off_t and c_long are 32 bits on the Kindle, 64 on the host,
// where clippy sees the cast do nothing).
#![allow(clippy::too_many_arguments, clippy::needless_range_loop, clippy::unnecessary_cast)]

#[cfg(all(feature = "kindle", feature = "sim"))]
compile_error!("the kindle and sim features are two builds of the app: enable one");
#[cfg(all(feature = "external-platform", any(feature = "kindle", feature = "sim")))]
compile_error!("the external-platform feature takes its platform from another crate: not with kindle or sim");

// ---- infrastructure (no C file of its own) ----
pub mod actions; // action ids, registry metadata and binding groups
pub mod assets; // build/gen/*.c: fonts, eraser sample, web pages, catalogs
pub mod cfmt; // printf, for log lines, translations and every byte-exact text
pub mod ffi_fbink; // third_party/FBInk via csrc/fbink_shim.c (the Kindle)
pub mod ffi_qr; // third_party/qrcodegen
pub mod ffi_stb; // third_party/stb_*.h

// ---- wave 1: foundations ----
pub mod bluetooth;
pub mod btapi;
pub mod calib_fit;
pub mod canvas;
pub mod fbcheck;
pub mod fbpack;
pub mod fingershape;
pub mod fingershape_synth;
pub mod font;
pub mod fontcheck; // your own fonts: the safe face, the check's worker and the writer's side of it (2.1.0-beta.2)
pub mod userfonts; // your own fonts: grimoire/fonts, its cache, the FontCheck job, the load and the crash guard
pub mod gesturemap; // which action each gesture does: the built-ins and gestures.ini
pub mod hidkeys;
pub mod hwr; // handwriting to text: feature spec 1 and the recognizer's network (issues #404, #595)
pub mod hwrread; // the reading of its output: the language model and the beam search (issues #404, #595)
pub mod hwrpage; // the page reader: a page's ink to lines in reading order (issue #595)
pub mod hwrpkg; // recognizer packages: install, list, load (issue #595)
pub mod hwrindex; // handwriting read for Find: the background job and the search (issue #595)
pub mod i18n;
pub mod json_min;
pub mod koreader;
pub mod md5; // MD5 and KOReader's partial MD5, a book's key (2.1)
pub mod nbk; // Kindle Scribe notebooks: .notebooks/<id>/nbk read into pages (2.3, issue #196)
pub mod nbkpaper; // a Kindle notebook's layouts drawn as image papers (2.4, issue #480)
pub mod sha256; // SHA-256, the digest of a file's whole contents (2.2.0)
pub mod sigs; // the maintainers' Ed25519 signatures on the Store's catalog and the update feed (issue #426)
pub mod latency;
pub mod linkoutline;
pub mod pair;
pub mod pdfimport; // PDFs imported without KOReader: scan, slices, commit (2.1.0-beta.2)
pub mod pdfwork; // the PDF worker and its record protocol (2.1)
pub mod picwork; // pictures decoded in the sandboxed worker, and the writer's side of it (2.1.0-beta.2)
pub mod pensync;
pub mod penbutton;
pub mod power;
pub mod qr;
pub mod sandbox; // the safe loader: one worker for every untrusted parser (2.1)
pub mod shortcuts;
pub mod shortcut_profiles; // per-device shortcuts: root/shortcuts/<device>.ini (Rust only, 2.0.0-beta.2)
pub mod touchgest; // the touch recognizer: contact frames in, touch, pinch and gesture events out
pub mod update;
pub mod wifi;
pub mod wpa; // WPA/WPA2's PSK from a passphrase and a name, so add needs no wpa_passphrase
pub mod util; // common.h (util.c)
pub use util as common;

// ---- wave 2: the model ----
pub mod annotate;
pub mod filestamp; // the number a cache tells a changed file by, the same after a restart (Rust only, 2.5, issue #660)
pub mod backlinks; // which pages of other notebooks link here: root/backlinks.ini, a cache (Rust only, 2.0.0-beta.2)
pub mod libindex; // every notebook's pages, names and links for the Graph of all notebooks: root/graph-index.ini (Rust only, 2.0.0-beta.2)
pub mod inkledger; // what the library's ink adds up to: root/ink-ledger.ini, a cache, and BgKind::InkLedger (Rust only, 2.5, issue #625)
pub mod bgimage;
pub mod pngread; // the PNG reader of the pictures Grimoire's own processes draw, in pure Rust (2.4)
pub mod opening; // the crash-loop breaker: what a run stopped while opening is held back at the next start (2.4)
pub mod bgjob;
pub mod bgwork_compact; // compact.h + bg_compact_pages
pub mod bgwork_template; // templates.h + bg_template, bg_import_folder
pub mod bgwork_copy; // a file copied into Grimoire's folders for the user's files: BgKind::CopyFile (2.2)
pub mod bgwork_previews; // Files' previews and the Covers view's tiles: BgKind::FilePreviews and its cache (2.2)
pub mod bgwork_tplpdf; // PDFs as templates: a PDF in grimoire/templates made into one template a page (2.2)
pub mod bgwork_empty; // Files' Empty trash: the trash entries listed, deleted inside the trash: BgKind::EmptyTrash (2.3)
pub mod pkgpics; // packages' pictures: an app's icon and the Package Store's pictures, by the worker: BgKind::PackagePictures and its cache (2.3)
pub mod brush;
pub mod compact; // compact.h's surface (bodies in bgwork_compact.rs)
pub mod export;
pub mod childcaps; // oom_score_adj and RLIMIT_AS for every background child (2.1, lane L9)
pub mod pdfcache; // the notebook PDF's page streams (2.1, lane L9)
pub mod pagemd; // the typed text of a notebook as Markdown (Rust only, issue #405)
pub mod pdftext; // typed text in the notebook PDF: found and copied, and its web links (Rust only, issue #405)
pub mod zpieces; // stb's zlib compressor with the same bytes out, in pieces of a fixed size (issue 79)
pub mod history;
pub mod lasso; // lasso select, copy, cut, paste, move (the pure part)
pub mod lasso_live; // the lasso's live selection preview (the pure part)
pub mod clipboard; // root/clipboard.qpg
pub mod stickers; // root/stickers/: saved lasso selections, placed again (2.4, issue #403)
pub mod shape;
pub mod graph;
pub mod musicbuild;
pub mod nav;
pub mod doclinks; // doclinks.ini: the links a document brought (2.1, lane L4)
pub mod pdflinks; // document links from any source: validation, seeds, fills, the water level (2.1, lane L4)
pub mod weblinks; // weblinks.ini: a document's web links, shown as a card with a QR code (2.2, issue #174)
pub mod notebookpicker;
pub mod page;
pub mod pagetext; // typed text on a page: its boxes and their chunk (2.5, issue #405)
pub mod pagetextdraw; // typed text laid out and drawn (2.5, issue #405)
pub mod pagetextlink; // the links typed on pages, mirrored in links.ini (Rust only, issue #405)
pub mod paper;
pub mod store;
pub mod templates; // templates.h's surface (bodies in bgwork_template.rs)
pub mod tplsheet;

// ---- wave 3: the UI and the app ----
pub mod about; // the About sheet, What's new (Rust only, 2.0.0)
pub mod app;
pub mod bat; // header only
pub mod browser; // the file picker: Library > New > From a file... (2.1.0-beta.2, lane L8)
pub mod calibrate;
pub mod dispmenu;
pub mod editor;
pub mod erasersample; // header only (the bytes are in assets.rs)
pub mod findsheet; // the Find sheet: go to a page by its number or name (Rust only, the Index's phase 1)
pub mod textedit; // the multi-line text engine of text notes: buffer, caret, selection, layout (Rust only, #405)
pub mod notemd; // basic markdown of text notes: headings, lists, tasks, bold (Rust only, #405)
pub mod textnote; // the text note screen: a .md or .txt typed and read (Rust only, #405)
pub mod wayback; // the way back along followed links between notes, pages and Grimacs (Rust only, #405)
pub mod textkeys; // the editing core text notes, Grimacs and a page's typed text share: what each key does (Rust only, #405)
pub mod textfind; // typed words for Find: read from the page files, and marked on a page (Rust only, issue #405)
pub mod hwrselect; // handwriting a lasso took, turned into text (Rust only, issue #405)
pub mod textseen; // links shown as their words alone, and the caret over them: a page's typed text (Rust only, #405)
pub mod textview; // a text document's view and edit core, the text note's and Grimacs's buffers' (Rust only, Grimacs)
pub mod notelink; // links in notes' text, Org and Markdown: parse, write, escape (Rust only, Grimacs)
pub mod orgline; // Org lines: the classifier and edit helpers, beside notemd.rs (Rust only, Grimacs)
pub mod orgpretty; // org-pretty: Org and Markdown drawn with their markup out of sight (Rust only, Grimacs)
pub mod roam; // the notes' nodes: the roam API, its types and the paths inside Notes (Rust only, Grimacs)
pub mod roamid; // node ids, slugs and timestamped names (Rust only, Grimacs)
pub mod roamfile; // a .org or .md note's nodes, todos and links, and its edits (Rust only, Grimacs)
pub mod roamindex; // root/roam-index.ini: the nodes' cache, its steps and queries (Rust only, Grimacs)
#[cfg(test)]
mod roambench; // the roam benchmark: Grimacs's org-roam timed over synthetic notes (#606; ignored, run by hand)
pub mod grimacs; // the Grimacs screen: an Emacs-alike for the notes (Rust only, Grimacs)
pub mod grimacskeys; // Grimacs's key chords, keymap and M-x table (Rust only, Grimacs)
pub mod grimacsmini; // Grimacs's minibuffer and completion (Rust only, Grimacs)
pub mod grimacspath; // Grimacs's file prompt on a computer: the input's parts, the rows and their order (Rust only, Grimacs)
pub mod grimacsdash; // Grimacs's start screen and its icon (Rust only, Grimacs)
pub mod grimacscmd; // Grimacs's commands: files, buffers, nodes, capture, dailies (Rust only, Grimacs)
pub mod grimacsagenda; // Grimacs's dates and agenda: timestamps, schedule, deadline, the week and the TODO list
pub mod grimacsexport; // Grimacs's export: C-c C-e to Markdown, HTML and plain text
pub mod grimacsorg;
pub mod grimacsrefile; // Grimacs's refile and archive: C-c C-w, C-c $, C-c C-x a, C-c C-x A
pub mod grimacstable; // Grimacs's Org tables: align, cells, rows and columns // Grimacs's Org structure: folding, subtree moves and levels, priorities, cookies, narrowing
pub mod grimacsedit; // Grimacs's editing commands: query-replace, fill, transpose, case, occur, macros, registers, rectangles
pub mod grimacsevil; // Grimacs's evil mode: vim's keys on a toggle (Rust only, Grimacs)
pub mod grimacsdigraph; // Evil's digraphs, C-k in insert state (Rust only, Grimacs)
pub mod grimacsread; // Grimacs's init file read as data: the reader, pure (Rust only, Grimacs)
pub mod grimacsinit; // Grimacs's init file: where it is, its one read, its forms applied to a Config (Rust only, Grimacs)
pub mod grimacsrun; // Grimacs's init file at run time: steps, macros, hooks, its commands (Rust only, Grimacs)
pub mod grimacsguide; // Grimacs's guide and quickstart: docs/GRIMACS-GUIDE.org in a read-only buffer (Rust only, Grimacs)
pub mod dread; // Grimacs's dread: a directory buffer on C-x d, as Emacs's dired (Rust only, Grimacs)
pub mod gfile; // Grimacs's files beyond Notes on a computer: the reach, paths, opening and saving (Rust only, Grimacs)
pub mod nodepick; // the editor's node picker: Link to... > Note... (Rust only, Grimacs)
pub mod roamgraph; // the notes as one more book of the Graph of all notebooks (Rust only, Grimacs)
pub mod fsview; // one storage layer: the walk, zones, listing and stats of the Kindle's storage (2.1), and its writes in Grimoire's folders (2.2)
pub mod home; // the home folder: settings.ini's home= read strictly, and what it names (2.2)
pub mod httpd;
pub mod inkmode; // header only
pub mod keyboard;
pub mod library;
pub mod linkbar; // the Links bar: the page's links as numbered rows (Rust only, the Index's phase 1)
pub mod linkcard; // the long-press card: what a held link (or bar row) can do (Rust only, the Index's phase 2)
pub mod popout; // one popout: a card anchored beside what was held, its place (2.1, DESIGN.md "One popout")
pub mod quicksize; // quick sizes: a held pen button's card of four widths (2.1, lane L1)
pub mod pixelicons; // the icons as pictures of 13 by 13 pixels (issue #638)
pub mod relief; // square panels in whole units: raised boxes, wells, grooves, the desk (issue #638)
pub mod savedpens; // saved pens: the pen in use under a name, in the tool picker and pinned (2.4, #397)
pub mod stickersheet; // the Stickers sheet: the sticker library's tiles, a tap places one (2.4, issue #403)
pub mod pixelart; // pixel art: the pixel editor over the page and its cell strokes (2.4, issue #406)
pub mod live;
pub mod live_keys;
pub mod pagesview;
pub mod panel; // header only
pub mod pensettings;
pub mod settingsmenu; // Settings' categories and rows as data (Rust only)
pub mod share;
pub mod status; // not a port: the clock and battery corner, Rust only (2.0.0-beta.5)
pub mod globalui; // the global themed UI elements (2.3, issue #209)
pub mod link; // a paired computer (Napture) reads notebooks without Share: pairing, keys, discovery's datagrams
pub mod linkwire; // the link protocol's primitives, names, records and datagrams (grimoire-link/2, docs/LINK-PROTOCOL.md)
pub mod linkstate; // the link's peers, pairing card and sessions, with no clock, file or log of its own (grimoire-link/2)
pub mod linkui; // Link to Napture on the Kindle: the pairing card, the paired computers, the link's questions (2.4)
pub mod linkfind; // the link's discovery: announcements, probes and change events over UDP (link.rs makes them)
pub mod quick; // the global quick settings panel (2.3)
pub mod theme; // the themes: each one row of a table, and drawing in a given one (issue #627)
pub mod ui;
pub mod upload; // Send a PDF from the Share page: the request's rules, the name shown, the temporary file (2.2, #175)
pub mod widgets; // the editor's widget windows and widgets.ini (2.2, issue #200)
pub mod wasmhost; // what the widget host and the app host share: the rules of a call, written once (Rust only)
pub mod kithost; // the package kit both hosts link: `grimoire_kit`, the theme's sizes and elements (2.3, #267)
pub mod widgetwasm; // the generic WebAssembly widget host (2.2, issue #200)
pub mod widgetpkg; // widget packages: manifests, platforms, installs and the packages index (2.2, #200)
pub mod widgetpkgui; // the Packages page: installed widgets and apps, install from a repository (2.2, #200)
pub mod apppkg; // app packages: manifests, installs, the apps index and app settings (2.3)
pub mod appicon; // built-in and bundled .ico icons for app launchers (2.3)
pub mod apphost; // the full-screen web app host and its safe close (2.3)
pub mod packagestore; // the Package Store: a GitHub catalog of apps and widgets, with screenshots (Rust only)
pub mod pkgtrust; // package consent: sources, capability changes, kept data and revocations (issue #426)

// ---- wave 4: the platform and the main loop ----
pub mod display; // display.h: the types; the functions are the build's platform's
// light_kindle.c is plain POSIX (lipc through the shell): it builds everywhere, as tests/test_lockui.c
// compiles it on the host; light.rs takes it as the platform on the Kindle only. (Not where the
// platform is another crate's: that build brings its own and may be for a system without this one's calls.)
pub mod input; // input.h: the same
pub mod light; // light.h: the same
#[cfg(not(feature = "external-platform"))]
pub mod light_kindle;
pub mod mainloop; // main.c
pub mod mapview;
pub mod platform; // the one interface display.rs, input.rs and light.rs forward to

#[cfg(feature = "kindle")]
pub mod display_fbink;
#[cfg(feature = "kindle")]
pub mod input_evdev;
#[cfg(feature = "sim")]
pub mod sim_sdl; // the headless runner (the SDL window simulator is not ported: PORTING.md)
// (its stubs take the platform's arguments, as the platform modules declare them, and use none)
#[cfg(not(any(feature = "kindle", feature = "sim")))]
#[allow(unused_variables, clippy::ptr_arg)]
pub mod platform_none; // host builds: tools and cargo test link no platform

// Custom layout (#493): civil dates, the layout model, its storage, presets and drawing, the builder sheet, planners
pub mod calendar;
pub mod layout;
pub mod layoutstore;
pub mod layoutpresets;
pub mod layoutdraw;
pub mod layoutbuild;
pub mod planner;
pub mod plannersheet;

/// Every header's surface, as the C's one namespace: `use crate::prelude::*;` in each module.
pub mod prelude {
    pub use crate::actions::*;
    pub use crate::annotate::*;
    pub use crate::app::*;
    pub use crate::backlinks::*;
    pub use crate::libindex::*;
    pub use crate::inkledger::*;
    pub use crate::bat::*;
    pub use crate::bgimage::*;
    pub use crate::bgjob::*;
    pub use crate::bluetooth::*;
    pub use crate::brush::*;
    pub use crate::btapi::*;
    pub use crate::calib_fit::*;
    pub use crate::canvas::*;
    pub use crate::cfmt::Arg;
    pub use crate::compact::*;
    pub use crate::display::*;
    pub use crate::dispmenu::*;
    pub use crate::erasersample::*;
    pub use crate::export::*;
    pub use crate::pdfcache::*;
    pub use crate::pagemd::*;
    pub use crate::pdftext::*;
    pub use crate::childcaps::*;
    pub use crate::fbcheck::*;
    pub use crate::fbpack::*;
    pub use crate::findsheet::*;
    pub use crate::fingershape::*;
    pub use crate::font::*;
    pub use crate::gesturemap::*;
    pub use crate::hidkeys::*;
    pub use crate::history::*;
    pub use crate::shape::*;
    pub use crate::graph::*;
    pub use crate::httpd::*;
    pub use crate::i18n::*;
    pub use crate::inkmode::*;
    pub use crate::input::*;
    pub use crate::json_min::*;
    pub use crate::keyboard::*;
    pub use crate::koreader::*;
    pub use crate::latency::*;
    pub use crate::lasso::*;
    pub use crate::lasso_live::*;
    pub use crate::clipboard::*;
    pub use crate::stickers::*;
    pub use crate::linkoutline::*;
    pub use crate::light::*;
    pub use crate::linkbar::*;
    pub use crate::linkcard::*;
    pub use crate::popout::*;
    pub use crate::quicksize::*;
    pub use crate::savedpens::*;
    pub use crate::stickersheet::*;
    pub use crate::pixelart::*;
    pub use crate::live::*;
    pub use crate::musicbuild::*;
    pub use crate::nav::*;
    pub use crate::doclinks::*;
    pub use crate::pdflinks::*;
    pub use crate::weblinks::*;
    pub use crate::notebookpicker::*;
    pub use crate::mapview::*;
    pub use crate::page::*;
    pub use crate::pagesview::*;
    pub use crate::pair::*;
    pub use crate::panel::*;
    pub use crate::paper::*;
    pub use crate::pensync::*;
    pub use crate::penbutton::*;
    pub use crate::power::*;
    pub use crate::qr::*;
    pub use crate::shortcuts::*;
    pub use crate::shortcut_profiles::*;
    pub use crate::status::*;
    pub use crate::store::*;
    pub use crate::templates::*;
    pub use crate::touchgest::*;
    pub use crate::tplsheet::*;
    pub use crate::theme::{spec, ui_in_theme, ui_set_theme, ui_theme, UiTheme};
    pub use crate::ui::*;
    pub use crate::update::*;
    pub use crate::wifi::*;
    pub use crate::widgets::*;
    pub use crate::widgetwasm::*;
    pub use crate::widgetpkg::*;
    pub use crate::widgetpkgui::*;
    pub use crate::apppkg::*;
    pub use crate::appicon::*;
    pub use crate::apphost::*;
    pub use crate::packagestore::*;
    pub use crate::pkgtrust::*;
    pub use crate::util::*;
    pub use crate::{buf_printf, cformat, csnprintf, qlog};
    // Custom layout (#493)
    pub use crate::calendar::*;
    pub use crate::layout::*;
    pub use crate::layoutstore::*;
    pub use crate::pagetext::*;
    pub use crate::pagetextdraw::*;
    pub use crate::pagetextlink::*;
    pub use crate::layoutpresets::*;
    pub use crate::layoutdraw::*;
    pub use crate::layoutbuild::*;
    pub use crate::planner::*;
    pub use crate::plannersheet::*;
}
