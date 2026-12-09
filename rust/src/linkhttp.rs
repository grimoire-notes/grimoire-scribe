//! The link's /link routes (Link to Napture): pairing, the signed reads of a paired computer, its Live
//! view, and the head of a PDF it sends. A child module of httpd.rs (`#[path]`), so it answers with the
//! server's helpers as they are; httpd.rs dispatches to it (route_link from route, send_head from
//! route_link_send), and link.rs keeps the keys and checks the signatures.

use super::*;

// The pairing's two routes carry their small payload in the query (a public key, a session, a
// code), which is how /live/pair already does it: no body has to be read here. They are taken only
// while the pairing card is open on the Kindle (link.rs), and never from a web page: Napture's
// client sends no Origin and no Sec-Fetch-* header, and a browser always sends one of them with a
// POST. Everything after them is signed by link.rs and refuses a replay.

/// The headers only a browser sends: a pairing request carrying one is a web page's, refused.
const BROWSER_HEADERS: [&str; 5] = ["Origin", "Sec-Fetch-Site", "Sec-Fetch-Mode", "Sec-Fetch-Dest", "Sec-Fetch-User"];

/// The answer to a refused pairing request (the computer logs it; Napture says "refused"). Every reply body on the
/// link's routes is protocol, never put through tr(): Napture reads them (a 403 whose body says "off" is the link
/// off), and a translated one would read otherwise.
fn pair_refused(why: crate::link::PairRefused) {
    use crate::link::PairRefused;
    match why {
        PairRefused::NoCard => respond_text(403, "Open the pairing card on the Kindle first."),
        PairRefused::Locked => respond_text(403, "Too many wrong codes. Try again in 30 seconds."),
        PairRefused::Wrong => respond_text(403, "wrong code"),
    }
}

pub(super) fn route_link(path: &[u8], query: &[u8], req: &[u8], signed_path: &[u8], method: &[u8]) {
    if owners() & HTTPD_LINK == 0 {
        return respond_text(403, "Link to Napture is off.");
    }
    if !host_ok(req) {
        return respond_text(400, "use the address shown on the Kindle");
    }

    if (path == b"/link/pair/begin" || path == b"/link/pair/finish") && BROWSER_HEADERS.iter().any(|h| !header_all(req, h).is_empty()) {
        return respond_text(403, "Pair from Napture, not from a web page.");
    }
    if path == b"/link/pair/begin" {
        let (Some(id), Some(name), Some(pubkey)) = (
            query_get(query, "id", 80),
            query_get(query, "name", 120),
            query_get(query, "pub", 200),
        ) else {
            return respond_text(400, "id, name and pub are required");
        };
        let id = String::from_utf8_lossy(&id).into_owned();
        let name = String::from_utf8_lossy(&name).into_owned();
        let pubkey = String::from_utf8_lossy(&pubkey).into_owned();
        match crate::link::pair_begin(&id, &name, &pubkey) {
            Ok(session) => {
                let mut b = Buf::default();
                buf_printf!(&mut b, "{\"v\":%d,\"session\":\"%s\"}", crate::link::PROTOCOL_VERSION, session.as_str());
                respond_json(&b);
                buf_free(&mut b);
            }
            Err(why) => pair_refused(why),
        }
        return;
    }

    if path == b"/link/pair/finish" {
        // (the name was taken with the ask: the one in this query is not read)
        let (Some(session), Some(code), Some(id), Some(pubkey)) = (
            query_get(query, "session", 80),
            query_get(query, "code", 12),
            query_get(query, "id", 80),
            query_get(query, "pub", 200),
        ) else {
            return respond_text(400, "session, code, id and pub are required");
        };
        let session = String::from_utf8_lossy(&session).into_owned();
        let code = String::from_utf8_lossy(&code).into_owned();
        let id = String::from_utf8_lossy(&id).into_owned();
        let pubkey = String::from_utf8_lossy(&pubkey).into_owned();
        match crate::link::pair_finish(&session, &code, &id, &pubkey) {
            Ok((id, name, public, proof)) => {
                let mut b = Buf::default();
                buf_printf!(&mut b, "{\"v\":%d,\"id\":\"%s\",\"name\":", crate::link::PROTOCOL_VERSION, id.as_str());
                json_str(&mut b, name.as_bytes());
                buf_printf!(&mut b, ",\"pub\":\"%s\",\"proof\":\"%s\"}", public.as_str(), proof.as_str());
                respond_json(&b);
                buf_free(&mut b);
            }
            Err(why) => pair_refused(why),
        }
        return;
    }

    let Some(peer) = link_signed(req, signed_path, method) else { return };

    if path == b"/link/ping" {
        // A computer that found this address by discovery asks it to prove the pairing key before
        // sending its signed requests here: the announcement's public key alone proves nothing.
        if method != b"GET" {
            return respond_text(400, "GET only");
        }
        let Some(challenge) = query_get(query, "c", 80) else {
            return respond_text(400, "challenge required");
        };
        let challenge = String::from_utf8_lossy(&challenge).into_owned();
        let Some(proof) = crate::link::host_proof(&peer, &challenge) else {
            return respond_text(400, "bad challenge");
        };
        let mut b = Buf::default();
        buf_printf!(&mut b, "{\"proof\":\"%s\"}", proof.as_str());
        respond_json(&b);
        buf_free(&mut b);
        return;
    }
    if path == b"/link/manifest" {
        link_manifest();
        return;
    }
    if path == b"/link/live/page" {
        // Share's own Live view page, for the computer's browser: the page is the one a browser
        // reaches at /live, and this gives it the link's own session (watching only) so it needs no
        // code from the Kindle. The Kindle asks its user first, each time a computer starts watching
        // (link::live_pending): the computer is answered 503 while the ask waits, and asks again in a
        // moment (Napture does every 0.4 s for 20 s). After the yes the streams start; /live's own
        // page shows "Connecting..." until they are on.
        if with(|s| s.head) {
            return respond_text(400, "GET only");
        }
        match crate::link::live_request(&peer, now_ms()) {
            crate::link::LiveGate::Asking => return respond_text(503, "waiting for the Kindle"),
            crate::link::LiveGate::Denied => {
                qlog!("link: watching was refused on the Kindle");
                return respond_text(403, "refused on the Kindle");
            }
            crate::link::LiveGate::Allowed => {}
        }
        if !live_on() {
            // (The page would find /live/stream closed until the streams are on, so it is not
            // loaded before then: the computer asks again in a moment, as Share's page does.)
            crate::link::live_ask();
            return respond_text(503, "live view is starting");
        }
        // (the link's own session, from this address only, for watching only: none of Share's phones' sessions)
        let mut tok = String::new();
        if !link_live_open(&peer, &mut tok) {
            return respond_text(503, "no session");
        }
        crate::link::live_admitted(&peer);
        qlog!("link: a live page session started");
        let mut b = Buf::default();
        buf_printf!(&mut b, "{\"path\":\"/live\",\"name\":");
        json_str(&mut b, PAIR_COOKIE_NAME.as_bytes());
        buf_printf!(&mut b, ",\"value\":\"%s\"}", tok.as_str());
        respond_json(&b);
        buf_free(&mut b);
        return;
    }
    if path == b"/link/live/stop" {
        // The computer closed its Live view: the streams go at the next tick, not when the wait for
        // a viewer runs out (a closed tab is a connection the Kindle only sees go by timeout).
        // (its session ends; the streams go only when the link turned them on, never when Share's Live view did)
        link_live_end(Some(&peer));
        crate::link::live_hang_up();
        qlog!("link: the computer closed Live view");
        let mut b = Buf::default();
        buf_puts(&mut b, "{\"ok\":true}");
        respond_json(&b);
        buf_free(&mut b);
        return;
    }
    if path == b"/link/unlink" {
        crate::link::unlink(&peer);
        let mut b = Buf::default();
        buf_printf!(&mut b, "{\"ok\":true}");
        respond_json(&b);
        buf_free(&mut b);
        return;
    }
    if let Some(rest) = path.strip_prefix(b"/link/folder/") {
        // `/link/folder/<the folder's path, percent-encoded>/face.png`: its card's icon, drawn exactly as
        // the Library draws it (the plain folder for one with no icon; a picture's preview is the
        // Library's to make, so a folder with a picture shows the plain folder here).
        // (`path` is decoded once already, as target_read reads every target: a '%' in a name stays a '%')
        if let Some(name) = rest.strip_suffix(b"/face.png") {
            let name = String::from_utf8_lossy(name).into_owned();
            // A folder path is text from the library: bounded, and with no control bytes in it.
            if name.is_empty() || name.len() > 256 || name.bytes().any(|b| b < 0x20 || b == 0x7f) {
                return respond_text(400, "bad folder");
            }
            // (a face only for a folder the Library has: the manifest's list, kept up to date by its generation)
            if !folder_known(&name) {
                return respond_text(404, "no such folder");
            }
            if !with(|s| s.child_response) {
                // (handle_request queues every face for a render child: drawing and encoding it is never the UI
                // process's work)
                return respond_text(503, "busy");
            }
            let icon = crate::store::store_folder_look(&name).icon;
            if let Some(canvas) = crate::library::folder_icon_canvas(&icon, 360, 480) {
                if let Some(png) = png_to_mem(&canvas) {
                    let mut b = Buf::default();
                    buf_append(&mut b, &png);
                    respond(200, "image/png", &b, None);
                    buf_free(&mut b);
                    return;
                }
            }
            return respond_text(500, "encode failed");
        }
    }
    if let Some(rest) = path.strip_prefix(b"/link/notebook/") {
        return link_notebook(rest);
    }
    respond_text(404, "not found");
}

/// A signed /link request's check (every route but the pairing's): its signed headers, each there once, and its
/// signature over the method, the request target as it came and the timestamp and nonce; the computer's id, or None
/// once it is answered 401 here. A render the UI process checked before it queued it (`link_peer`, httpd's
/// handle_request) is not checked again where it is answered: its nonce is spent.
pub(super) fn link_signed(req: &[u8], signed_path: &[u8], method: &[u8]) -> Option<String> {
    if let Some(peer) = with(|s| s.cl[s.cur].link_peer.clone()) {
        return Some(peer);
    }
    // (each signed header there once and short enough to read: one there twice is refused, never read as the first)
    let (Ok(Some(id)), Ok(Some(ts)), Ok(Some(nonce)), Ok(Some(sig))) = (
        header_one(req, "X-Grimoire-Id", 80),
        header_one(req, "X-Grimoire-Ts", 32),
        header_one(req, "X-Grimoire-Nonce", 129),
        header_one(req, "X-Grimoire-Sig", 129),
    ) else {
        respond_text(401, "unauthorized");
        return None;
    };
    let peer = String::from_utf8_lossy(&id).into_owned();
    if !crate::link::verify_signature(&peer, method, signed_path, &ts, &nonce, b"", &sig) {
        respond_text(401, "unauthorized");
        return None;
    }
    // (the Library's change events go to the address a paired computer's signed request came from)
    link_peer_verified(&peer);
    Some(peer)
}

/// Whether a /link request is a render, answered by a forked child with its caps as Share's renders are (httpd's
/// queue, two at a time): a page, a cover (its stored thumbnail encoded, or its first page rendered when it has
/// none) and a folder's face (drawn and encoded), each of a notebook, page or folder the Library has; one it has not
/// is answered 404 in the UI process, which costs no render. `path` is the decoded path.
pub(super) fn link_render(path: &[u8]) -> bool {
    if let Some(name) = path.strip_prefix(b"/link/folder/").and_then(|rest| rest.strip_suffix(b"/face.png")) {
        return folder_known(&String::from_utf8_lossy(name));
    }
    let Some(rest) = path.strip_prefix(b"/link/notebook/") else { return false };
    let Some(slash) = rest.iter().position(|&b| b == b'/') else { return false };
    let (id, tail) = (&rest[..slash], &rest[slash..]);
    if tail == b"/thumb.png" {
        return notebook_pages(id).is_some();
    }
    // (a page number the notebook has: 1 to its count, in plain digits)
    let Some(number) = tail.strip_prefix(b"/page/").and_then(|n| n.strip_suffix(b".png")) else { return false };
    let page = (!number.is_empty() && number.len() <= 6 && number.iter().all(u8::is_ascii_digit)).then(|| String::from_utf8_lossy(number).parse::<i32>().unwrap_or(0));
    page.is_some_and(|p| p >= 1 && notebook_pages(id).is_some_and(|n| p <= n))
}

/// What a file's stat says of it: its inode, size and times (all 0 for no file there). Two equal stamps are the
/// same file as it was.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Stamp {
    ino: u64,
    size: u64,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

fn stamp(path: &str) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    match std::fs::metadata(path) {
        Ok(m) => Stamp { ino: m.ino(), size: m.size(), mtime: (m.mtime(), m.mtime_nsec()), ctime: (m.ctime(), m.ctime_nsec()) },
        Err(_) => Stamp::default(),
    }
}

/// The manifest as last made, and what it was made from. It is made again only when the Library's generation has
/// moved on (store.rs bumps it at every change of what the Library lists) or one of the files around the notebooks
/// changed (the notebooks folder, which a notebook made by another process changes; folders.ini; folder-looks.ini),
/// and then each notebook whose notebook.ini is as it was is taken as it was read: a change reads one notebook, not
/// every one. A face and a render read its folder and notebook lists.
#[derive(Default)]
struct Manifest {
    made: bool,
    root: String,
    generation: u32,
    around: [Stamp; 3],
    /// the notebooks as read, in the Library's order (the newest first), and each one's notebook.ini as it was
    nbs: Vec<NotebookInfo>,
    stamps: Vec<Stamp>,
    folders: Vec<String>,
    json: Vec<u8>,
}

thread_local! {
    static MANIFEST: std::cell::RefCell<Manifest> = std::cell::RefCell::new(Manifest::default());
}

/// How many notebooks the manifest has read (store_load_info) since the process started: what a test counts.
#[cfg(test)]
static MANIFEST_READS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(test)]
pub(super) fn manifest_reads() -> u32 {
    MANIFEST_READS.load(std::sync::atomic::Ordering::SeqCst)
}

/// The manifest, up to date, for `f` to read.
fn manifest_with<R>(f: impl FnOnce(&Manifest) -> R) -> R {
    MANIFEST.with(|m| {
        let mut m = m.borrow_mut();
        manifest_fresh(&mut m);
        f(&m)
    })
}

fn manifest_fresh(m: &mut Manifest) {
    let root = crate::store::store_root();
    let generation = crate::store::library_generation();
    // (taken before anything is read: a change made meanwhile is seen next time)
    let around = [stamp(&format!("{root}/notebooks")), stamp(&format!("{root}/folders.ini")), stamp(&format!("{root}/folder-looks.ini"))];
    if m.made && m.root == root && m.generation == generation && m.around == around {
        return;
    }
    let mut was: Vec<(Stamp, NotebookInfo)> = if m.root == root { std::mem::take(&mut m.stamps).into_iter().zip(std::mem::take(&mut m.nbs)).collect() } else { Vec::new() };
    let mut list: Vec<(Stamp, NotebookInfo)> = Vec::new();
    if let Ok(dir) = std::fs::read_dir(format!("{root}/notebooks")) {
        for e in dir.flatten() {
            let name = e.file_name();
            let Some(id) = name.to_str() else { continue };
            if id.starts_with('.') {
                continue;
            }
            let st = stamp(&format!("{root}/notebooks/{id}/notebook.ini"));
            match was.iter().position(|(s, nb)| *s == st && st != Stamp::default() && nb.id.as_str() == id) {
                Some(i) => list.push(was.swap_remove(i)),
                None => {
                    // (store_load_info refuses a name that is no notebook's id)
                    let mut nb = NotebookInfo::default();
                    #[cfg(test)]
                    MANIFEST_READS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if crate::store::store_load_info(id, &mut nb) == 0 {
                        list.push((st, nb));
                    }
                }
            }
        }
    }
    // (store_list's order: the newest first, then by id)
    list.sort_by(|a, b| b.1.modified.cmp(&a.1.modified).then_with(|| a.1.id.as_bytes().cmp(b.1.id.as_bytes())));
    let (stamps, nbs): (Vec<Stamp>, Vec<NotebookInfo>) = list.into_iter().unzip();
    // Every folder, not only the ones a notebook names: the Kindle's home shows empty ones too, and each carries the
    // icon folder-looks.ini gives it.
    let mut folders: Vec<String> = Vec::new();
    crate::store::store_list_folders_from(&nbs, &mut folders);
    let looks = crate::store::store_folder_looks();
    let json = manifest_json(&nbs, &folders, &looks);
    *m = Manifest { made: true, root, generation, around, nbs, stamps, folders, json };
}

/// Whether the Library has a folder of exactly this path.
fn folder_known(path: &str) -> bool {
    manifest_with(|m| m.folders.iter().any(|f| f == path))
}

/// How many pages the Library's notebook of this id has, None for no such notebook.
fn notebook_pages(id: &[u8]) -> Option<i32> {
    manifest_with(|m| m.nbs.iter().find(|nb| nb.id.as_bytes() == id).map(|nb| nb.npages()))
}

/// The notebooks a paired computer may read: the same listing /api/list.json serves, with the
/// field names the computer reads, as last made (`manifest_with`).
fn link_manifest() {
    let mut b = Buf::default();
    manifest_with(|m| buf_append(&mut b, &m.json));
    respond(200, "application/json", &b, None);
    buf_free(&mut b);
}

fn manifest_json(nbs: &[NotebookInfo], folders: &[String], looks: &[(String, crate::store::FolderLook)]) -> Vec<u8> {
    let mut revision: i64 = 0;
    for nb in nbs {
        revision = revision.max(nb.modified);
    }
    let mut b = Buf::default();
    buf_printf!(
        &mut b,
        "{\"v\":%d,\"revision\":\"%d-%lld\",\"notebooks\":[",
        crate::link::PROTOCOL_VERSION,
        nbs.len(),
        revision
    );
    for (i, nb) in nbs.iter().enumerate() {
        if i > 0 {
            buf_printf!(&mut b, ",");
        }
        buf_printf!(&mut b, "{\"id\":");
        json_str(&mut b, nb.id.as_bytes());
        buf_printf!(&mut b, ",\"name\":");
        json_str(&mut b, nb.name.as_bytes());
        buf_printf!(&mut b, ",\"folder\":");
        json_str(&mut b, nb.folder.as_bytes());
        buf_printf!(&mut b, ",\"pageCount\":%d,\"updatedAt\":%lld}", nb.npages(), nb.modified);
    }
    buf_printf!(&mut b, "],\"folders\":[");
    for (i, f) in folders.iter().enumerate() {
        if i > 0 {
            buf_printf!(&mut b, ",");
        }
        let look = looks.iter().find(|(path, _)| path == f).map(|(_, look)| look.clone()).unwrap_or_default();
        buf_printf!(&mut b, "{\"path\":");
        json_str(&mut b, f.as_bytes());
        buf_printf!(&mut b, ",\"icon\":");
        json_str(&mut b, look.icon.as_bytes());
        buf_printf!(&mut b, ",\"picture\":");
        json_str(&mut b, look.picture.as_bytes());
        buf_printf!(&mut b, "}");
    }
    buf_printf!(&mut b, "]}");
    let json = b.data.clone();
    buf_free(&mut b);
    json
}

/// `/link/notebook/<id>/thumb.png` and `/link/notebook/<id>/page/<n>.png`, rendered exactly as the
/// Share pages render them (same cache, same renderer).
fn link_notebook(rest: &[u8]) {
    let Some(slash) = rest.iter().position(|&b| b == b'/') else {
        return respond_text(404, "not found");
    };
    let id = String::from_utf8_lossy(&rest[..slash]).into_owned();
    let tail = &rest[slash..];
    let mut nb = Box::<NotebookInfo>::default();
    if store_load_info(&id, &mut nb) != 0 {
        return respond_text(404, "no such notebook");
    }
    if tail == b"/thumb.png" {
        if !with(|s| s.child_response) {
            // (handle_request queues every cover for a render child: encoding a stored one, or rendering the first
            // page for one with none, is never the UI process's work)
            return respond_text(503, "busy");
        }
        let mut b = Buf::default();
        let mut t = Canvas::default();
        if store_load_thumb(nb.id.as_str(), &mut t) == 0 {
            let png = png_to_mem(&t);
            canvas_free(&mut t);
            match png {
                Some(png) => {
                    buf_append(&mut b, &png);
                    respond(200, "image/png", &b, None);
                }
                None => respond_text(500, "encode failed"),
            }
        } else if export_page_png(&nb, 0, dpi(), &mut b) == 0 {
            respond(200, "image/png", &b, None);
        } else {
            respond_text(404, "no thumbnail");
        }
        buf_free(&mut b);
        return;
    }
    if let Some(number) = tail.strip_prefix(b"/page/").and_then(|n| n.strip_suffix(b".png")) {
        let page = String::from_utf8_lossy(number).parse::<i32>().unwrap_or(0);
        if page < 1 || page > nb.npages() {
            return respond_text(404, "not found");
        }
        if !with(|s| s.child_response) {
            // (handle_request queues every page for a render child: this is never the UI process's work)
            return respond_text(503, "busy");
        }
        let mut b = Buf::default();
        if export_page_png(&nb, page - 1, dpi(), &mut b) == 0 {
            respond(200, "image/png", &b, None);
        } else {
            respond_text(500, "export failed");
        }
        buf_free(&mut b);
        return;
    }
    respond_text(404, "not found");
}

/// What a `POST /link/send` whose head passed the link's checks starts: where its head ends in the
/// request, the body's length, the SHA-256 its signature covered, and the name it is kept under.
pub(super) struct SendHead {
    pub(super) hl: usize,
    pub(super) len: u64,
    pub(super) claimed: [u8; 32],
    pub(super) name: String,
    /// the paired computer that sends it
    pub(super) peer: String,
}

/// `POST /link/send`'s head, checked (the link on, the address, the signature over the body's hash, a
/// length in range): None once it is answered (refused) here. The upload itself is httpd.rs's.
pub(super) fn send_head(req: &[u8]) -> Option<SendHead> {
    use crate::sha256::unhex32;
    use crate::upload::{body_length, upload_name, PDF_MAGIC, UPLOAD_MAX};
    if owners() & HTTPD_LINK == 0 {
        respond_text(403, "Link to Napture is off.");
        return None;
    }
    let Some(hl) = head_len(req) else {
        respond_text(400, "bad request");
        return None;
    };
    let head = &req[..hl];
    if !host_ok(head) {
        respond_text(400, "use the address shown on the Kindle");
        return None;
    }
    // (every header this route reads there once and short enough to read: one there twice is refused, never read
    // as the first, as Share's upload has it)
    let (Ok(Some(id)), Ok(Some(ts)), Ok(Some(nonce)), Ok(Some(sig)), Ok(Some(body_hash))) = (
        header_one(head, "X-Grimoire-Id", 80),
        header_one(head, "X-Grimoire-Ts", 32),
        header_one(head, "X-Grimoire-Nonce", 129),
        header_one(head, "X-Grimoire-Sig", 129),
        header_one(head, "X-Grimoire-Body-Sha256", 80),
    ) else {
        respond_text(401, "unauthorized");
        return None;
    };
    let peer = String::from_utf8_lossy(&id).into_owned();
    let Some(claimed) = unhex32(&String::from_utf8_lossy(&body_hash)) else {
        respond_text(400, "bad body hash");
        return None;
    };
    if !crate::link::verify_signature_hash(&peer, b"POST", b"/link/send", &ts, &nonce, &body_hash, &sig) {
        respond_text(401, "unauthorized");
        return None;
    }
    link_peer_verified(&peer);
    if !header_all(head, "Transfer-Encoding").is_empty() {
        respond_text(411, "length required");
        return None;
    }
    let Some(len) = header_one(head, "Content-Length", 32).ok().flatten().and_then(|v| body_length(Some(&v))) else {
        respond_text(411, "length required");
        return None;
    };
    if len < PDF_MAGIC.len() as u64 {
        respond_text(415, "not a PDF");
        return None;
    }
    if len > UPLOAD_MAX {
        respond_text(413, "too big");
        return None;
    }
    let Ok(name) = header_one(head, "X-Grimoire-Name", 1024) else {
        respond_text(400, "bad request");
        return None;
    };
    let name = upload_name(name.as_deref());
    Some(SendHead { hl, len, claimed, name, peer })
}
