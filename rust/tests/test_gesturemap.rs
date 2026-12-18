// test_gesturemap: the built-in gestures and gestures.ini over them (gesturemap.rs; docs/FORMAT.md):
// what a line overrides or turns off, what is refused and counted, what is carried for a later
// version, and the lookups the editor makes (the mirror rule, the gesture of an action, the names).
mod testlib;
use grimoire::prelude::*;
use testlib::*;

fn touch(fingers: u8, kind: TouchKind) -> GestureKey {
    GestureKey::Touch { fingers, kind }
}
fn pen(button: PenBtn, kind: PenKind) -> GestureKey {
    GestureKey::Pen { button, kind }
}
fn parsed(text: &str) -> (GestureMap, i32) {
    let mut m = GestureMap::default();
    gesturemap_defaults(&mut m);
    let n = gesturemap_parse(&mut m, text.as_bytes());
    (m, n)
}

fn the_built_ins() {
    let mut m = GestureMap::default();
    gesturemap_defaults(&mut m);
    check!(gesturemap_action(&m, touch(2, TouchKind::Down)) == SHORTCUT_INDEX_MAP);
    check!(gesturemap_action(&m, touch(2, TouchKind::Up)) == SHORTCUT_LINKS);
    check!(gesturemap_action(&m, touch(2, TouchKind::Left)) == SHORTCUT_NEXT_PAGE);
    check!(gesturemap_action(&m, touch(2, TouchKind::Right)) == SHORTCUT_PREV_PAGE);
    check!(gesturemap_action(&m, touch(2, TouchKind::Tap)) == 0);
    // (one finger left and right turn the page too, from 2.0.0-rc.9)
    check!(gesturemap_action(&m, touch(1, TouchKind::Left)) == SHORTCUT_NEXT_PAGE);
    check!(gesturemap_action(&m, touch(1, TouchKind::Right)) == SHORTCUT_PREV_PAGE);
    for kind in [TouchKind::Up, TouchKind::Down, TouchKind::Left, TouchKind::Right, TouchKind::Tap] {
        let one = matches!(kind, TouchKind::Left | TouchKind::Right) || gesturemap_action(&m, touch(1, kind)) == 0;
        check!(gesturemap_action(&m, touch(3, kind)) == 0 && one);
        check!(!gesturemap_is_set(&m, touch(2, kind)));
    }
    // The pen's button has no built-in (2.1.0-beta.2): its hold fired Clear page with the pen hovering.
    for &kind in &[PenKind::Tap, PenKind::Double, PenKind::Triple, PenKind::Hold, PenKind::Drag] {
        check!(gesturemap_action(&m, pen(PenBtn::Button, kind)) == 0);
        check!(gesturemap_action(&m, pen(PenBtn::Button2, kind)) == 0);
        check!(!gesturemap_is_set(&m, pen(PenBtn::Button, kind)));
    }
    check!(gesturemap_key_for(&m, SHORTCUT_CLEAR_PAGE, ActionSrc::Pen).is_none());
    check!(m.refused == 0 && gesturemap_carried(&m).is_empty());
    // The built-ins write nothing but the header, and the header names no pen gesture.
    let mut text = Vec::new();
    check!(gesturemap_format(&m, &mut text));
    let text = String::from_utf8_lossy(&text).to_string();
    check!(text.lines().all(|l| l.starts_with('#')) && !text.contains("pen."));
    // The retired Index list's name loads as the Graph's, and is written as index-map.
    let (m, n) = parsed("touch.3.up=index\n");
    check!(n == 0 && gesturemap_action(&m, touch(3, TouchKind::Up)) == SHORTCUT_INDEX_MAP);
    let mut text = Vec::new();
    check!(gesturemap_format(&m, &mut text) && String::from_utf8_lossy(&text).contains("\ntouch.3.up=index-map\n"));
}

fn a_line_overrides_and_nothing_turns_off() {
    let (m, n) = parsed(
        "# Grimoire: gestures\n; a comment too\n\n  touch.2.tap = undo  \ntouch.2.LEFT=previous-page\nTOUCH.3.Up=redo\n\
         touch.2.up=nothing\ntouch.2.down=index\ntouch.2.down=pages\n",
    );
    check!(n == 0 && m.refused == 0);
    check!(gesturemap_action(&m, touch(2, TouchKind::Tap)) == SHORTCUT_UNDO);
    check!(gesturemap_action(&m, touch(2, TouchKind::Left)) == SHORTCUT_PREV_PAGE);
    check!(gesturemap_action(&m, touch(3, TouchKind::Up)) == SHORTCUT_REDO);
    check!(gesturemap_action(&m, touch(2, TouchKind::Up)) == 0); // nothing: the built-in is off
    check!(gesturemap_action(&m, touch(2, TouchKind::Down)) == SHORTCUT_PAGES); // a later line wins
    check!(gesturemap_action(&m, touch(2, TouchKind::Right)) == 0); // the action moved to the left gesture
    check!(gesturemap_is_set(&m, touch(2, TouchKind::Up)) && gesturemap_is_set(&m, touch(2, TouchKind::Tap)));
    check!(gesturemap_is_set(&m, touch(2, TouchKind::Right))); // moving its action writes an explicit nothing
    check!(gesturemap_key_for(&m, SHORTCUT_LINKS, ActionSrc::Touch).is_none());
}

// One-finger taps remain reserved; directions load, and newer shape versions (3 and up) are carried.
fn refused_lines_are_counted() {
    let (m, n) = parsed(
        "touch.1.tap=undo\ntouch.1.left=undo\ntouch.4.up=undo\ntouch.2.sideways=undo\ntouch.2=undo\n\
         touch.2.up.more=undo\nfoo.bar=undo\nno equals sign\ntouch.2.up=frobnicate\ntouch.2.up=\n\
         shape.undo=3,3,ab\nshape.undo.x=1,2\npen.Button.tap=un do\ntouch.2.tap=redo\n",
    );
    check!(n == 11 && m.refused == 11);
    check!(gesturemap_action(&m, touch(2, TouchKind::Tap)) == SHORTCUT_REDO);
    check!(gesturemap_action(&m, touch(2, TouchKind::Up)) == SHORTCUT_LINKS);
    check!(gesturemap_carried(&m) == b"shape.undo=3,3,ab\n");
    check!(gesturemap_action(&m, touch(1, TouchKind::Left)) == SHORTCUT_UNDO);
}

// Erase while held is momentary, and a gesture has no release to end it: a touch line naming it is refused
// and counted, the slot keeps what it had (a built-in, or an earlier line), and other actions load.
fn hold_eraser_is_not_a_touch_action() {
    let (m, n) = parsed("touch.2.tap=hold-eraser\ntouch.3.up=Hold-Eraser\ntouch.2.left=undo\n");
    check!(n == 2 && m.refused == 2);
    check!(gesturemap_action(&m, touch(2, TouchKind::Tap)) == 0);
    check!(gesturemap_action(&m, touch(3, TouchKind::Up)) == 0);
    check!(!gesturemap_is_set(&m, touch(2, TouchKind::Tap)));
    check!(gesturemap_action(&m, touch(2, TouchKind::Left)) == SHORTCUT_UNDO);
    // over a built-in, or an earlier line, it changes nothing
    let (m, n) = parsed("touch.2.up=undo\ntouch.2.up=hold-eraser\ntouch.2.down=hold-eraser\n");
    check!(n == 2);
    check!(gesturemap_action(&m, touch(2, TouchKind::Up)) == SHORTCUT_UNDO);
    check!(gesturemap_action(&m, touch(2, TouchKind::Down)) == SHORTCUT_INDEX_MAP);
    // and nothing reaches it by looking for the gesture of the action either
    check!(gesturemap_key_for(&m, SHORTCUT_HOLD_ERASER, ActionSrc::Touch).is_none());
}

// Live pen slots are separate from touch. Unsupported hardware, future slots and actions carry raw lines.
fn pen_and_shape_lines_are_carried() {
    let (m, n) = parsed(
        "pen.Button.double=undo\npen.button2.TAP=nothing\npen.Eraser.drag=pan\npen.Button.drag=zoom\n\
         shape.undo=3,2,00ff,ff00\nshape.Undo=3,3,aa,bb,cc\nshape.frobnicate=3,2,00,11\n\
         pen.Button.hold=frobnicate\npen.Button3.tap=undo\n",
    );
    check!(n == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Double)) == SHORTCUT_UNDO);
    check!(gesturemap_action(&m, pen(PenBtn::Button2, PenKind::Tap)) == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Eraser, PenKind::Drag)) == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Drag)) == GESTURE_ZOOM);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == 0); // its built-in: none
    check!(
        gesturemap_carried(&m)
            == b"pen.button2.TAP=nothing\npen.Eraser.drag=pan\nshape.Undo=3,3,aa,bb,cc\nshape.frobnicate=3,2,00,11\npen.Button.hold=frobnicate\npen.Button3.tap=undo\n"
    );
    check!(gesturemap_action(&m, touch(2, TouchKind::Down)) == SHORTCUT_INDEX_MAP);
    // pan and zoom are a drag slot's alone
    let (_, n) = parsed("pen.Button.tap=pan\n");
    check!(n == 1); // known pan action is refused outside drag
    let (m, _) = parsed("pen.Button.hold=frobnicate\npen.Button.hold=undo\n");
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == SHORTCUT_UNDO && gesturemap_carried(&m).is_empty());
    // The carry's limits: a line of at most 1 KiB, 16 KiB in all.
    let long = format!("shape.undo=1,2,{}\n", "a".repeat(1100));
    let (m, n) = parsed(&long);
    check!(n == 1 && gesturemap_carried(&m).is_empty());
    let mut text = String::new();
    for i in 0..20 {
        text.push_str(&format!("shape.a{i:02}=3,2,{}\n", "b".repeat(990))); // 1005 bytes a line
    }
    let (m, n) = parsed(&text);
    check!(n == 4 && gesturemap_carried(&m).len() == 16 * 1005);
}

// A missing file is the built-ins; one that cannot be read is the built-ins too, and -1.
fn loading_the_file() {
    let dir = format!("{}/gesturemap", tl_tmp());
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut m = GestureMap::default();
    check!(gesturemap_load(&mut m, &format!("{dir}/gestures.ini")) == 0);
    check!(gesturemap_action(&m, touch(2, TouchKind::Up)) == SHORTCUT_LINKS);
    check!(gesturemap_load(&mut m, &dir) == -1); // a folder
    check!(gesturemap_action(&m, touch(2, TouchKind::Down)) == SHORTCUT_INDEX_MAP && m.refused == 0);
    let big = format!("{dir}/big.ini");
    std::fs::write(&big, vec![b'#'; 65537]).unwrap();
    check!(gesturemap_load(&mut m, &big) == -1);
    let path = format!("{dir}/gestures.ini");
    std::fs::write(&path, b"touch.2.up=nothing\ntouch.1.tap=undo\ntouch.2.tap=undo\0touch.2.left=undo\n").unwrap();
    check!(gesturemap_load(&mut m, &path) == 1); // read up to its NUL, as shortcuts.ini is
    check!(gesturemap_action(&m, touch(2, TouchKind::Up)) == 0 && gesturemap_action(&m, touch(2, TouchKind::Tap)) == SHORTCUT_UNDO);
    check!(gesturemap_action(&m, touch(2, TouchKind::Left)) == SHORTCUT_NEXT_PAGE);
    // A reload starts from the built-ins again.
    std::fs::write(&path, b"").unwrap();
    check!(gesturemap_load(&mut m, &path) == 0 && gesturemap_action(&m, touch(2, TouchKind::Up)) == SHORTCUT_LINKS);
    let _ = std::fs::remove_dir_all(&dir);
}

fn the_mirror() {
    check!(gesturemap_mirror(touch(2, TouchKind::Up)) == touch(2, TouchKind::Down));
    check!(gesturemap_mirror(touch(2, TouchKind::Down)) == touch(2, TouchKind::Up));
    check!(gesturemap_mirror(touch(3, TouchKind::Left)) == touch(3, TouchKind::Right));
    check!(gesturemap_mirror(touch(3, TouchKind::Right)) == touch(3, TouchKind::Left));
    check!(gesturemap_mirror(touch(2, TouchKind::Tap)) == touch(2, TouchKind::Tap));
    check!(gesturemap_mirror(pen(PenBtn::Button, PenKind::Drag)) == pen(PenBtn::Button, PenKind::Drag));
}

// The first gesture of an action, in the order 2.down, 2.up, 2.left, 2.right, 2.tap, then three
// fingers; the pen's for the pen; none for keys and controllers.
fn key_for_order() {
    let (m, _) = parsed("touch.2.tap=undo\ntouch.3.down=undo\ntouch.2.right=undo\n");
    check!(gesturemap_key_for(&m, SHORTCUT_UNDO, ActionSrc::Touch) == Some(touch(2, TouchKind::Right)));
    check!(gesturemap_key_for(&m, SHORTCUT_INDEX_MAP, ActionSrc::Touch) == Some(touch(2, TouchKind::Down)));
    check!(gesturemap_key_for(&m, SHORTCUT_REDO, ActionSrc::Touch).is_none());
    check!(gesturemap_key_for(&m, SHORTCUT_NONE, ActionSrc::Touch).is_none());
    check!(gesturemap_key_for(&m, SHORTCUT_INDEX_MAP, ActionSrc::Key).is_none() && gesturemap_key_for(&m, SHORTCUT_INDEX_MAP, ActionSrc::Pad).is_none());
    check!(gesturemap_key_for(&m, SHORTCUT_CLEAR_PAGE, ActionSrc::Pen).is_none());
    let (m, _) = parsed("pen.Button.hold=clear-page\n");
    check!(gesturemap_key_for(&m, SHORTCUT_CLEAR_PAGE, ActionSrc::Pen) == Some(pen(PenBtn::Button, PenKind::Hold)));
    let (m, _) = parsed("touch.3.left=undo\ntouch.3.up=undo\n");
    check!(gesturemap_key_for(&m, SHORTCUT_UNDO, ActionSrc::Touch) == Some(touch(3, TouchKind::Up)));
}

fn the_names() {
    let mut s = String::new();
    gesturemap_key_name(touch(2, TouchKind::Down), &mut s);
    check!(s == "touch.2.down");
    gesturemap_key_name(touch(3, TouchKind::Tap), &mut s);
    check!(s == "touch.3.tap");
    gesturemap_key_name(pen(PenBtn::Button2, PenKind::Triple), &mut s);
    check!(s == "pen.Button2.triple");
    gesturemap_key_name(pen(PenBtn::Eraser, PenKind::Drag), &mut s);
    check!(s == "pen.Eraser.drag");
    // touchgest's ids
    check!(gesturemap_key_of_id(G_2_UP) == Some(touch(2, TouchKind::Up)));
    check!(gesturemap_key_of_id(G_2_DOWN) == Some(touch(2, TouchKind::Down)));
    check!(gesturemap_key_of_id(G_2_LEFT) == Some(touch(2, TouchKind::Left)));
    check!(gesturemap_key_of_id(G_2_RIGHT) == Some(touch(2, TouchKind::Right)));
    check!(gesturemap_key_of_id(G_2_TAP) == Some(touch(2, TouchKind::Tap)));
    check!(gesturemap_key_of_id(G_3_UP) == Some(touch(3, TouchKind::Up)));
    check!(gesturemap_key_of_id(G_3_TAP) == Some(touch(3, TouchKind::Tap)));
    check!(gesturemap_key_of_id(0).is_none() && gesturemap_key_of_id(11).is_none());
    for id in G_2_UP..=G_3_TAP {
        let mut name = String::new();
        gesturemap_key_name(gesturemap_key_of_id(id).unwrap(), &mut name);
        check!(name == format!("touch.{}", touchgest_gesture_name(id)));
    }
}

/// A spiral for Undo and its mirror image for Redo (issue #602): kept side by side, as a pair the
/// reader finds again at load and after every change, never stored.
fn pairs_follow_the_set() {
    use grimoire::fingershape_synth::*;
    let d = Draw::default();
    let spiral = ideal("spiral", &d);
    let mirrored = ideal("spiral", &Draw { aspect: -100, ..d });
    let pair = |m: &GestureMap, action: i32| gesturemap_shape_of(m, action).and_then(|g| g.pair);
    let (mut m, _) = parsed("");
    check!(gesturemap_shape_set(&mut m, SHORTCUT_UNDO, &[spiral, spiral], FS_SLIP_FAR) == 0);
    check!(pair(&m, SHORTCUT_UNDO).is_none());
    // kept beside the spiral, not moved from Undo
    check!(gesturemap_shape_set(&mut m, SHORTCUT_REDO, &[mirrored, mirrored], FS_SLIP_FAR) == 0);
    let p = pair(&m, SHORTCUT_UNDO);
    check!(p.is_some() && pair(&m, SHORTCUT_REDO) == p);
    // written as two format 1 lines and read back: the pair is found at load
    let mut text = Vec::new();
    check!(gesturemap_format(&m, &mut text));
    let written = String::from_utf8(text).unwrap();
    check!(written.contains("shape.undo=1,2,") && written.contains("shape.redo=1,2,"));
    let (mut back, n) = parsed(&written);
    check!(n == 0 && pair(&back, SHORTCUT_UNDO) == p && pair(&back, SHORTCUT_REDO) == p);
    // clearing one leaves the other unpaired: it fires drawn either way again
    gesturemap_clear_action(&mut back, SHORTCUT_REDO);
    check!(gesturemap_shape_of(&back, SHORTCUT_REDO).is_none() && pair(&back, SHORTCUT_UNDO).is_none());
    // the mirror image drawn backward turns the spiral's way: it is Undo's shape, and moves, and
    // pairs with Redo's in its place
    let mirrored_back = ideal("spiral", &Draw { aspect: -100, reverse: true, ..d });
    check!(gesturemap_shape_set(&mut m, SHORTCUT_NEXT_PAGE, &[mirrored_back, mirrored_back], FS_SLIP_FAR) == SHORTCUT_UNDO);
    check!(gesturemap_shape_of(&m, SHORTCUT_UNDO).is_none());
    let moved = pair(&m, SHORTCUT_NEXT_PAGE);
    check!(moved.is_some() && pair(&m, SHORTCUT_REDO) == moved);
}

fn recorded_samples(name: &str) -> [FsSample; 2] {
    let s = grimoire::fingershape_synth::ideal(name, &grimoire::fingershape_synth::Draw::default());
    [s, s]
}

fn writing_patterns_and_shapes() {
    let (mut m, _) = parsed("");
    let mut text = Vec::new();
    check!(gesturemap_format(&m, &mut text) && text.starts_with(b"# Grimoire: gestures (Settings > Gestures)."));
    let z = recorded_samples("Z");
    check!(gesturemap_shape_set(&mut m, SHORTCUT_UNDO, &z, FS_SLIP_FAR) == 0);
    check!(gesturemap_set(&mut m, touch(1, TouchKind::Left), SHORTCUT_UNDO) == SHORTCUT_NEXT_PAGE);
    check!(gesturemap_set(&mut m, touch(2, TouchKind::Tap), SHORTCUT_REDO) == 0);
    check!(gesturemap_set(&mut m, touch(2, TouchKind::Tap), SHORTCUT_UNDO) == SHORTCUT_REDO);
    check!(gesturemap_action(&m, touch(1, TouchKind::Left)) == 0);
    check!(gesturemap_shape_of(&m, SHORTCUT_UNDO).is_some()); // a pattern does not clear its shape
    check!(gesturemap_set(&mut m, touch(2, TouchKind::Down), 0) == SHORTCUT_INDEX_MAP);
    check!(gesturemap_format(&m, &mut text));
    let formatted = String::from_utf8(text.clone()).unwrap();
    check!(formatted.contains("touch.2.down=nothing\n") && formatted.contains("touch.2.tap=undo\nshape.undo=1,2,"));
    let (mut back, n) = parsed(&formatted);
    check!(n == 0 && gesturemap_shape_of(&back, SHORTCUT_UNDO).unwrap().samples[..2] == z);
    let mut again = Vec::new();
    check!(gesturemap_format(&back, &mut again) && again == text);
    check!(gesturemap_shape_set(&mut back, SHORTCUT_REDO, &z, FS_SLIP_FAR) == SHORTCUT_UNDO);
    check!(gesturemap_shape_of(&back, SHORTCUT_UNDO).is_none() && gesturemap_shape_of(&back, SHORTCUT_REDO).is_some());
    check!(gesturemap_action(&back, touch(2, TouchKind::Tap)) == SHORTCUT_UNDO);
    gesturemap_clear_action(&mut back, SHORTCUT_REDO);
    check!(gesturemap_shape_of(&back, SHORTCUT_REDO).is_none());
    check!(gesturemap_set(&mut back, touch(1, TouchKind::Tap), SHORTCUT_UNDO) == -1);
    check!(gesturemap_set(&mut back, touch(2, TouchKind::Tap), SHORTCUT_HOLD_ERASER) == -1);
    check!(gesturemap_shape_set(&mut back, SHORTCUT_HOLD_ERASER, &z, FS_SLIP_FAR) == -1);
    let (mut newer, refused) = parsed("shape.undo=9,opaque,newer,data\ntouch.1.up=redo\n");
    check!(refused == 0 && gesturemap_shape_newer(&newer, SHORTCUT_UNDO));
    check!(gesturemap_format(&newer, &mut text) && String::from_utf8_lossy(&text).ends_with("shape.undo=9,opaque,newer,data\n"));
    check!(gesturemap_shape_set(&mut newer, SHORTCUT_UNDO, &z, FS_SLIP_FAR) == 0 && !gesturemap_shape_newer(&newer, SHORTCUT_UNDO));
    let (_, refused) = parsed("shape.undo=1,2,ab,cd\nshape.hold-eraser=9,opaque\ntouch.1.tap=redo\n");
    check!(refused == 3);
    // Valid known shapes have a 32-record cap even when every line uses a different action.
    let mut encoded = [0; FS_VALUE_MAX];
    let mut zg = FsGesture::default();
    fs_prepare(&mut zg, &z);
    let value = fs_encode(&zg, &mut encoded).unwrap();
    let names: Vec<_> = (1..=SHORTCUT_LAST).filter(|&a| action_sources(a) & SRC_SHAPE != 0).take(FS_SHAPES_MAX + 1).collect();
    check!(names.len() == FS_SHAPES_MAX + 1);
    let mut input = String::new();
    for a in names { input.push_str(&format!("shape.{}={value}\n", shortcut_action_name(a).unwrap())); }
    let (capped, refused) = parsed(&input);
    check!(refused == 1 && gesturemap_shapes(&capped).len() == FS_SHAPES_MAX);
}

/// A shape recorded the way the record card records it: three recording-like draws through the
/// real capture and gates, then fs_prepare (test_fingershape's rec).
fn rec(name: &str, seed: u32) -> FsGesture {
    use grimoire::fingershape_synth::*;
    let mut r = Rng::new(seed);
    let mut ss = Vec::new();
    for k in 0..3 {
        let dv = vary_record(&mut r, seed * 10 + k);
        let mut s = FsSample::default();
        check!(capture(&shape_frames(name, &dv), 1000, FsMode::Record, &mut s) == FsLift::Shape);
        ss.push(s);
    }
    let mut g = FsGesture::default();
    fs_prepare(&mut g, &ss);
    g
}

// Format 2 (issue #534) carries the slip distance of a shape a slip comes near; any other shape is
// written in format 1, as before. Both load and write back byte for byte, and a SLIP out of range
// is refused and counted.
fn shape_formats_load_and_write_back() {
    let v = rec("V", 90);
    let z = rec("Z", 99);
    check!(v.thr == 82 && z.thr == 85);
    let (mut m, _) = parsed("");
    check!(gesturemap_shape_set(&mut m, SHORTCUT_UNDO, &v.samples, 30) == 0);
    check!(gesturemap_shape_set(&mut m, SHORTCUT_REDO, &z.samples, 104) == 0);
    // only what the reader takes back is set
    check!(gesturemap_shape_set(&mut m, SHORTCUT_PAGES, &z.samples, FS_SLIP_FAR + 1) == -1);
    check!(gesturemap_shape_set(&mut m, SHORTCUT_PAGES, &z.samples, -1) == -1);
    check!(gesturemap_shape_of(&m, SHORTCUT_PAGES).is_none());
    let mut text = Vec::new();
    check!(gesturemap_format(&m, &mut text));
    let t = String::from_utf8(text.clone()).unwrap();
    check!(t.contains("# shape.ACTION=1,N,S1,S2[,S3] or 2,N,SLIP,S1,S2[,S3]: a finger shape you drew;"));
    let undo = t.lines().find(|l| l.starts_with("shape.undo=")).unwrap().to_string();
    let redo = t.lines().find(|l| l.starts_with("shape.redo=")).unwrap().to_string();
    check!(undo.starts_with("shape.undo=2,3,30,") && undo.len() == 11 + 3 + 3 + 3 * 129);
    check!(redo.starts_with("shape.redo=1,3,") && redo.len() == 11 + 3 + 3 * 129);
    let (back, n) = parsed(&t);
    check!(n == 0 && back.refused == 0);
    let gu = *gesturemap_shape_of(&back, SHORTCUT_UNDO).unwrap();
    let gr = *gesturemap_shape_of(&back, SHORTCUT_REDO).unwrap();
    check!(gu.slip == 30 && gu.samples == v.samples && gu.thr == 82 && gu.turn == v.turn && fs_cap(&gu) == FS_STRICT_T);
    check!(gr.slip == FS_SLIP_FAR && gr.samples == z.samples && gr.thr == 85 && fs_cap(&gr) == 85);
    let mut again = Vec::new();
    check!(gesturemap_format(&back, &mut again) && again == text);
    // a SLIP past 106, or none: refused and counted, not carried
    for bad in [undo.replacen("=2,3,30,", "=2,3,107,", 1), undo.replacen("=2,3,30,", "=2,3,", 1)] {
        let (m2, n) = parsed(&format!("{bad}\n"));
        check!(n == 1 && m2.refused == 1 && gesturemap_shape_of(&m2, SHORTCUT_UNDO).is_none() && gesturemap_carried(&m2).is_empty());
    }
}

// A format 1 line as 2.4 and earlier wrote it loads with the slip not known (the cap is T_g), fires
// its action as it did, and writes back unchanged; the same shape with a slip in format 2 fires too.
fn owners_format_1_lines_load_and_fire() {
    let z = rec("Z", 5);
    let mut line = String::from("shape.undo=1,3");
    for smp in &z.samples {
        line.push(',');
        for b in smp.xy {
            line.push_str(&format!("{b:02x}"));
        }
    }
    let file = format!("touch.2.tap=redo\n{line}\n");
    let (m, n) = parsed(&file);
    check!(n == 0 && m.refused == 0 && gesturemap_carried(&m).is_empty());
    let g = *gesturemap_shape_of(&m, SHORTCUT_UNDO).unwrap();
    check!(g.slip == FS_SLIP_FAR && g.samples == z.samples && g.thr == z.thr && fs_cap(&g) == g.thr);
    let shapes = gesturemap_shapes(&m);
    let gs: Vec<FsGesture> = shapes.iter().map(|(_, g)| *g).collect();
    let d = grimoire::fingershape_synth::Draw::default();
    let fired = fs_match(&grimoire::fingershape_synth::ideal("Z", &d), &gs, &mut || {});
    check!(fired.fired.map(|i| shapes[i].0) == Some(SHORTCUT_UNDO));
    check!(fs_match(&grimoire::fingershape_synth::ideal("circle", &d), &gs, &mut || {}).fired.is_none());
    let mut text = Vec::new();
    check!(gesturemap_format(&m, &mut text));
    let t = String::from_utf8(text).unwrap();
    check!(t.contains(&format!("\n{line}\n")) && t.contains("touch.2.tap=redo\n"));
}

/// tests/fixtures/gestures/format2/gestures.ini, which s_shape_12_format2 loads: a V for Undo in
/// format 2 (slip 30), a Z for Redo in format 1, and a format 2 line for Pages whose SLIP is out of
/// range (refused). This test holds the file to what the encoder writes; with
/// GRIMOIRE_WRITE_FIXTURES=1 it writes the file instead.
fn format2_fixture_is_current() {
    let v = rec("V", 90);
    let z = rec("Z", 99);
    let mut buf = [0u8; FS_VALUE_MAX];
    let mut vg = v;
    vg.slip = 30;
    let undo = fs_encode(&vg, &mut buf).unwrap().to_string();
    let redo = fs_encode(&z, &mut buf).unwrap().to_string();
    check!(undo.starts_with("2,3,30,") && redo.starts_with("1,3,"));
    let pages = undo.replacen("2,3,30,", "2,3,107,", 1);
    let text = format!(
        "# Format 2 shapes (issue #534); written by test_gesturemap's format2_fixture_is_current.\n\
         shape.undo={undo}\nshape.redo={redo}\nshape.{}={pages}\n",
        shortcut_action_name(SHORTCUT_PAGES).unwrap()
    );
    let (m, n) = parsed(&text);
    check!(n == 1 && gesturemap_shapes(&m).len() == 2);
    let path = format!("{}/../tests/fixtures/gestures/format2/gestures.ini", env!("CARGO_MANIFEST_DIR"));
    if std::env::var("GRIMOIRE_WRITE_FIXTURES").as_deref() == Ok("1") {
        std::fs::create_dir_all(std::path::Path::new(&path).parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
    }
    check!(std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()));
}

/// The shapes of the committed fixtures (made without the record checks) under the rules of issue
/// #534: format 1 lines, so the slip is not known and each keeps its threshold. None reads as one
/// turn. The Z (Undo) is open and every loop closed, so a Z drawn is compared with the Z alone, and
/// a loop drawn with the loops alone.
fn fixture_shapes_under_the_new_rules() {
    let mut got = Vec::new();
    for dir in ["stress8", "match32", "onefinger"] {
        let path = format!("{}/../tests/fixtures/gestures/{dir}/gestures.ini", env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(&path).unwrap();
        let (m, n) = parsed(&text);
        check!(n == 0);
        let (mut one_turn, mut closed, mut mixed) = (0, 0, 0);
        for (action, g) in gesturemap_shapes(&m) {
            eprintln!("  {dir} {}: thr {} turn {} closure {} cap {} slip {}", shortcut_action_name(*action).unwrap_or("?"), g.thr, g.turn, g.closure, fs_cap(g), g.slip);
            check!(g.slip == FS_SLIP_FAR);
            // (a format 1 line keeps its threshold, one turn or not)
            check!(fs_cap(g) == g.thr);
            one_turn += (g.turn > 0) as i32;
            closed += (g.closure == FS_CLOSED) as i32;
            mixed += (g.closure == FS_MIXED) as i32;
        }
        got.push((dir, gesturemap_shapes(&m).len(), one_turn, closed, mixed));
    }
    eprintln!("  (fixture, shapes, one-turn, closed, mixed): {got:?}");
    check!(got == FIXTURE_CLASSES);
}
const FIXTURE_CLASSES: [(&str, usize, i32, i32, i32); 3] = [("stress8", 8, 0, 7, 0), ("match32", 32, 0, 31, 0), ("onefinger", 0, 0, 0, 0)];

fn atomic_saves_and_read_protection() {
    let dir = format!("{}/gesturemap-write-{}", tl_tmp(), std::process::id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/gestures.ini");
    let mut m = GestureMap::default();
    check!(gesturemap_load(&mut m, &path) == 0);
    check!(gesturemap_save(&m, &path) == 1 && !std::path::Path::new(&path).exists());
    check!(gesturemap_set(&mut m, touch(2, TouchKind::Tap), SHORTCUT_UNDO) == 0);
    check!(gesturemap_save(&m, &path) == 0);
    let saved = std::fs::read(&path).unwrap();
    let original = m.clone();
    check!(gesturemap_set(&mut m, touch(2, TouchKind::Tap), SHORTCUT_REDO) == SHORTCUT_UNDO);
    std::fs::create_dir(format!("{path}.tmp")).unwrap();
    check!(gesturemap_save(&m, &path) == -1 && std::fs::read(&path).unwrap() == saved);
    check!(gesturemap_action(&original, touch(2, TouchKind::Tap)) == SHORTCUT_UNDO);
    std::fs::remove_dir(format!("{path}.tmp")).unwrap();
    std::fs::write(&path, vec![b'#'; GESTURES_CAP as usize + 1]).unwrap();
    check!(gesturemap_load(&mut m, &path) == -1 && !m.writable);
    check!(gesturemap_set(&mut m, touch(2, TouchKind::Tap), SHORTCUT_UNDO) == -1);
    check!(gesturemap_shape_set(&mut m, SHORTCUT_UNDO, &recorded_samples("Z"), FS_SLIP_FAR) == -1);
    check!(gesturemap_save(&m, &path) == -1 && std::fs::metadata(&path).unwrap().len() == GESTURES_CAP + 1);
    check!(gesturemap_reset(&mut m, &path) == 0 && m.writable && !std::path::Path::new(&path).exists());
    check!(gesturemap_action(&m, touch(2, TouchKind::Down)) == SHORTCUT_INDEX_MAP);
    std::fs::remove_dir_all(dir).unwrap();
}

fn pen_slots_write_clear_and_move() {
    let (mut m, n) = parsed("pen.Button.triple=clear-page\npen.Button.hold=clear-page\npen.Button.tap=undo\n");
    check!(n == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Triple)) == SHORTCUT_CLEAR_PAGE);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == SHORTCUT_CLEAR_PAGE);
    check!(gesturemap_set(&mut m, pen(PenBtn::Button, PenKind::Double), SHORTCUT_UNDO) == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Tap)) == 0);
    check!(gesturemap_key_for(&m, SHORTCUT_UNDO, ActionSrc::Pen) == Some(pen(PenBtn::Button, PenKind::Double)));
    gesturemap_clear_action(&mut m, SHORTCUT_CLEAR_PAGE);
    let mut bytes = Vec::new();
    check!(gesturemap_format(&m, &mut bytes));
    let text = String::from_utf8(bytes).unwrap();
    check!(text.contains("pen.Button.triple=nothing\n") && text.contains("pen.Button.hold=nothing\n"));
    check!(text.contains("pen.Button.tap=nothing\n") && text.contains("pen.Button.double=undo\n"));
    let (mut back, n) = parsed(&text);
    check!(n == 0 && gesturemap_key_for(&back, SHORTCUT_CLEAR_PAGE, ActionSrc::Pen).is_none());
    check!(gesturemap_pen_config(&back).waits == [true, false, false]);
    gesturemap_clear_action(&mut back, SHORTCUT_UNDO);
    check!(gesturemap_pen_config(&back).waits == [false; 3]);
    let (mut m, n) = parsed("pen.Button.tap=clear-page\npen.Button.double=clear-page\n");
    check!(n == 0 && gesturemap_key_for(&m, SHORTCUT_CLEAR_PAGE, ActionSrc::Pen) == Some(pen(PenBtn::Button, PenKind::Double)));
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Triple)) == 0 && gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == 0);
    check!(gesturemap_set(&mut m, pen(PenBtn::Button, PenKind::Hold), SHORTCUT_CLEAR_PAGE) == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Double)) == 0);
}

fn pen_slot_validation() {
    for action in [SHORTCUT_PEN_PAN, SHORTCUT_PEN_ZOOM, SHORTCUT_HOLD_ERASER] {
        let name = shortcut_action_name(action).unwrap();
        for &kind in &[PenKind::Tap, PenKind::Double, PenKind::Triple, PenKind::Hold, PenKind::Drag] {
            let mut m = GestureMap::default(); gesturemap_defaults(&mut m);
            let k = pen(PenBtn::Button, kind);
            let before = gesturemap_action(&m, k);
            let mut key = String::new(); gesturemap_key_name(k, &mut key);
            let valid = kind == PenKind::Drag || (action == SHORTCUT_HOLD_ERASER && kind == PenKind::Hold);
            check!((gesturemap_parse(&mut m, format!("{key}={name}\n").as_bytes()) == 0) == valid);
            if valid {
                check!(gesturemap_action(&m, k) == action);
            } else {
                check!(gesturemap_action(&m, k) == before && !gesturemap_is_set(&m, k));
                check!(gesturemap_set(&mut m, k, action) == -1);
            }
        }
    }
    let (mut m, _) = parsed("");
    check!(gesturemap_set(&mut m, pen(PenBtn::Button, PenKind::Drag), GESTURE_PAN) == 0);
    check!(gesturemap_set(&mut m, pen(PenBtn::Button, PenKind::Drag), GESTURE_ZOOM) == GESTURE_PAN);
    check!(gesturemap_set(&mut m, pen(PenBtn::Button, PenKind::Tap), 9999) == -1);
    check!(gesturemap_set(&mut m, pen(PenBtn::Button2, PenKind::Tap), SHORTCUT_UNDO) == -1);
    check!(gesturemap_set(&mut m, pen(PenBtn::Eraser, PenKind::Drag), GESTURE_PAN) == -1);
    let (_, n) = parsed("touch.2.tap=pan\ntouch.1.left=zoom\nshape.pan=9,opaque\n");
    check!(n == 3);
}

fn pen_hardware_capability_and_raw_carry() {
    let raw = b"  PeN.Button2.DOUBLE = undo  \r\npen.Eraser.hold=clear-page\npen.Button.future=future-action\n";
    let (mut m, _) = parsed("");
    check!(gesturemap_parse(&mut m, raw) == 0 && gesturemap_carried(&m) == raw);
    check!(gesturemap_key_for(&m, SHORTCUT_UNDO, ActionSrc::Pen).is_none());
    gesturemap_clear_action(&mut m, SHORTCUT_UNDO);
    gesturemap_clear_action(&mut m, SHORTCUT_CLEAR_PAGE);
    check!(gesturemap_carried(&m) == raw);
    let mut text = Vec::new(); check!(gesturemap_format(&m, &mut text) && text.ends_with(raw));
    let mut live = GestureMap::default();
    gesturemap_pen_button2(&mut live, true); gesturemap_defaults(&mut live);
    check!(gesturemap_parse(&mut live, raw) == 0);
    check!(gesturemap_action(&live, pen(PenBtn::Button2, PenKind::Double)) == SHORTCUT_UNDO);
    check!(gesturemap_action(&live, pen(PenBtn::Eraser, PenKind::Hold)) == 0);
    check!(gesturemap_key_for(&live, SHORTCUT_UNDO, ActionSrc::Pen) == Some(pen(PenBtn::Button2, PenKind::Double)));
    check!(gesturemap_pen_config(&live).waits == [false, true, false]);
    let c = gesturemap_pen_config(&live);
    check!(c.gap_ms == 350 && c.press_ms == 450 && c.hold_ms == 1200);
    check!(gesturemap_set(&mut live, pen(PenBtn::Button, PenKind::Tap), SHORTCUT_UNDO) == 0);
    check!(gesturemap_action(&live, pen(PenBtn::Button2, PenKind::Double)) == 0);
    check!(gesturemap_format(&live, &mut text));
    check!(String::from_utf8_lossy(&text).contains("pen.Button2.double=nothing\n"));
    let dir = format!("{}/gesturemap-pen-{}", tl_tmp(), std::process::id());
    std::fs::create_dir_all(&dir).unwrap();
    let path = format!("{dir}/gestures.ini");
    std::fs::write(&path, raw).unwrap();
    check!(gesturemap_load(&mut live, &path) == 0);
    check!(gesturemap_action(&live, pen(PenBtn::Button2, PenKind::Double)) == SHORTCUT_UNDO);
    check!(gesturemap_save(&live, &path) == 0);
    check!(gesturemap_reset(&mut live, &path) == 0);
    check!(gesturemap_set(&mut live, pen(PenBtn::Button2, PenKind::Drag), SHORTCUT_PEN_PAN) == 0);
    // A failed read also preserves capability but blocks every edit and write until Reset.
    std::fs::write(&path, vec![b'#'; GESTURES_CAP as usize + 1]).unwrap();
    check!(gesturemap_load(&mut live, &path) == -1);
    check!(gesturemap_set(&mut live, pen(PenBtn::Button2, PenKind::Drag), GESTURE_ZOOM) == -1);
    gesturemap_clear_action(&mut live, SHORTCUT_CLEAR_PAGE);
    check!(gesturemap_action(&live, pen(PenBtn::Button, PenKind::Triple)) == 0);
    check!(gesturemap_save(&live, &path) == -1);
    check!(gesturemap_reset(&mut live, &path) == 0);
    check!(gesturemap_set(&mut live, pen(PenBtn::Button2, PenKind::Tap), SHORTCUT_REDO) == 0);
    std::fs::remove_dir_all(dir).unwrap();
}

fn pen_forward_carry_refusal_is_atomic() {
    let (mut m, _) = parsed("pen.Button.hold=undo\n");
    let line = format!("pen.Button.hold={}\n", "x".repeat(1024));
    check!(gesturemap_parse(&mut m, line.as_bytes()) == 1);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == SHORTCUT_UNDO);
    check!(gesturemap_is_set(&m, pen(PenBtn::Button, PenKind::Hold)) && gesturemap_carried(&m).is_empty());
    check!(gesturemap_parse(&mut m, b"  pen.Button.hold = future-action  \n") == 0);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == 0); // (its built-in: none)
    check!(gesturemap_carried(&m) == b"  pen.Button.hold = future-action  \n");
    check!(gesturemap_set(&mut m, pen(PenBtn::Button, PenKind::Hold), SHORTCUT_REDO) == 0);
    check!(gesturemap_carried(&m).is_empty());
}

fn pen_carry_limits_and_read_failures() {
    let (mut m, _) = parsed("pen.Button.hold=undo\n");
    let mut full = String::new();
    for i in 0..16 {
        let key = format!("pen.Future{i:02}.tap=");
        full.push_str(&key);
        full.push_str(&"x".repeat(1023 - key.len()));
        full.push('\n');
    }
    check!(gesturemap_parse(&mut m, full.as_bytes()) == 0);
    check!(gesturemap_carried(&m).len() == 16384);
    check!(gesturemap_parse(&mut m, b"pen.Button.hold=future-action\n") == 1);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == SHORTCUT_UNDO);
    // Replacement first frees the old key's bytes, retaining the later raw spelling.
    check!(gesturemap_parse(&mut m, b" PeN.Future00.Tap = replacement  \n") == 0);
    check!(gesturemap_carried(&m).ends_with(b" PeN.Future00.Tap = replacement  \n"));
    let line = format!("pen.Button2.tap={}", "x".repeat(1024 - "pen.Button2.tap=".len()));
    let (m, n) = parsed(&line);
    check!(n == 0 && gesturemap_carried(&m).len() == 1025); // cap excludes the added LF
    let (_, n) = parsed(&(line + "x"));
    check!(n == 1);
    #[cfg(unix)] {
        let dir = format!("{}/gesturemap-dangling-{}", tl_tmp(), std::process::id());
        std::fs::create_dir_all(&dir).unwrap();
        let path = format!("{dir}/gestures.ini");
        std::os::unix::fs::symlink("missing-target", &path).unwrap();
        let mut m = GestureMap::default();
        check!(gesturemap_load(&mut m, &path) == -1 && !m.writable);
        check!(gesturemap_parse(&mut m, b"pen.Button.hold=undo\n") == 1);
        check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == 0);
        check!(gesturemap_save(&m, &path) == -1 && std::fs::symlink_metadata(&path).unwrap().file_type().is_symlink());
        check!(gesturemap_reset(&mut m, &path) == 0 && m.writable);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

// The old Clear page built-ins a file holds read as the new built-ins (2.1.0-beta.2: none on the pen's button):
// RC1's pair (triple and hold both clear-page) and the pair every version from rc.2 to 2.1.0-beta.1 wrote
// back after reading it (triple nothing, hold clear-page). Both slots end with nothing, unmarked, and the
// next save writes neither line; other lines stay. A hold the owner gave Clear page, alone, stays theirs,
// and stays across a save and a load (a re-recorded hold is not taken for the old pair again).
fn old_clear_page_defaults_read_as_none() {
    let dir=std::env::temp_dir().join(format!("grimoire-clear-migration-{}",std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();let path=dir.join("gestures.ini");let p=path.to_str().unwrap();
    for old in ["pen.Button.triple=clear-page\npen.Button.hold=clear-page\n",
                "pen.Button.triple=nothing\npen.Button.hold=clear-page\n",
                "pen.Button.hold=clear-page\npen.Button.triple=nothing\n"] {
        std::fs::write(&path,format!("{old}pen.Button.double=undo\ntouch.2.tap=redo\n")).unwrap();
        let mut m=GestureMap::default();
        check!(gesturemap_load(&mut m,p)==0);
        for kind in [PenKind::Triple,PenKind::Hold] {
            check!(gesturemap_action(&m,pen(PenBtn::Button,kind))==0);
            check!(!gesturemap_is_set(&m,pen(PenBtn::Button,kind)));
        }
        check!(gesturemap_key_for(&m,SHORTCUT_CLEAR_PAGE,ActionSrc::Pen).is_none());
        check!(gesturemap_action(&m,pen(PenBtn::Button,PenKind::Double))==SHORTCUT_UNDO);
        check!(gesturemap_action(&m,touch(2,TouchKind::Tap))==SHORTCUT_REDO);
        check!(gesturemap_save(&m,p)>=0);
        let text=std::fs::read_to_string(&path).unwrap();
        check!(!text.contains("pen.Button.triple") && !text.contains("pen.Button.hold"));
        check!(text.contains("pen.Button.double=undo\n") && text.contains("touch.2.tap=redo\n"));
        // the owner then records Clear page on the hold: theirs, from the next start on too
        check!(gesturemap_set(&mut m,pen(PenBtn::Button,PenKind::Hold),SHORTCUT_CLEAR_PAGE)==0);
        check!(gesturemap_save(&m,p)>=0);
        let mut back=GestureMap::default();
        check!(gesturemap_load(&mut back,p)==0);
        check!(gesturemap_action(&back,pen(PenBtn::Button,PenKind::Hold))==SHORTCUT_CLEAR_PAGE);
    }
    // A hold given Clear page alone, or beside another triple, is a choice: it stays.
    for mine in ["pen.Button.hold=clear-page\n","pen.Button.triple=undo\npen.Button.hold=clear-page\n"] {
        std::fs::write(&path,mine).unwrap();
        let mut m=GestureMap::default();
        check!(gesturemap_load(&mut m,p)==0);
        check!(gesturemap_action(&m,pen(PenBtn::Button,PenKind::Hold))==SHORTCUT_CLEAR_PAGE);
        check!(gesturemap_is_set(&m,pen(PenBtn::Button,PenKind::Hold)));
        check!(gesturemap_save(&m,p)>=0&&std::fs::read_to_string(&path).unwrap().contains("pen.Button.hold=clear-page\n"));
    }
    // A hold the owner turned off stays off; a triple given Clear page alone stays.
    std::fs::write(&path,b"pen.Button.hold=nothing\npen.Button.triple=clear-page\n").unwrap();
    let mut m=GestureMap::default();
    check!(gesturemap_load(&mut m,p)==0);
    check!(gesturemap_action(&m,pen(PenBtn::Button,PenKind::Hold))==0&&gesturemap_is_set(&m,pen(PenBtn::Button,PenKind::Hold)));
    check!(gesturemap_action(&m,pen(PenBtn::Button,PenKind::Triple))==SHORTCUT_CLEAR_PAGE);
    std::fs::remove_dir_all(dir).unwrap();
}

// ---- fingers and pen (issue #535) ----

fn formatted(m: &GestureMap) -> String {
    let mut bytes = Vec::new();
    check!(gesturemap_format(m, &mut bytes));
    String::from_utf8(bytes).unwrap()
}

fn chords_built_ins_and_round_trip() {
    // The built-ins are implicit: two fingers on the page lasso, at the edge erase an area, one finger is off.
    let (m, n) = parsed("");
    check!(n == 0 && gesturemap_chord(&m, CHORD_PAGE) == SHORTCUT_SELECT);
    check!(gesturemap_chord(&m, CHORD_EDGE) == SHORTCUT_HOLD_AREA_ERASER && gesturemap_chord(&m, CHORD_ONE) == 0);
    check!(!gesturemap_chord_right(&m) && !formatted(&m).contains("Chord"));
    // Each slot and the side set: written in the table's order after the pen slots, read back the same.
    let (mut m, _) = parsed("pen.Button.hold=hold-eraser\n");
    check!(gesturemap_chord_set(&mut m, CHORD_PAGE, SHORTCUT_TOOL_BASE + TOOL_HIGHLIGHTER.0) == 0);
    check!(gesturemap_chord_set(&mut m, CHORD_EDGE, 0) == 0);
    check!(gesturemap_chord_set(&mut m, CHORD_ONE, SHORTCUT_SELECT_EXACT) == 0);
    check!(gesturemap_chord_set_side(&mut m, true) == 0);
    let text = formatted(&m);
    check!(text.contains("pen.Button.hold=hold-eraser\npen.Chord2.page=tool:highlighter\npen.Chord2.edge=nothing\npen.Chord1.page=select-exact\npen.Chord.side=right\n"));
    let (back, n) = parsed(&text);
    check!(n == 0 && gesturemap_chord(&back, CHORD_PAGE) == SHORTCUT_TOOL_BASE + TOOL_HIGHLIGHTER.0);
    check!(gesturemap_chord(&back, CHORD_EDGE) == 0 && gesturemap_chord(&back, CHORD_ONE) == SHORTCUT_SELECT_EXACT);
    check!(gesturemap_chord_right(&back) && formatted(&back) == text);
    // Keys in any case, and left as the built-in side writes nothing.
    let (m, n) = parsed("PEN.chord2.PAGE=white\npen.chord.side=left\n");
    check!(n == 0 && gesturemap_chord(&m, CHORD_PAGE) == SHORTCUT_WHITE && !formatted(&m).contains("Chord.side"));
    // The same action on several chords, and on another gesture too.
    let (m, n) = parsed("pen.Chord2.page=hold-eraser\npen.Chord2.edge=hold-eraser\npen.Button.hold=hold-eraser\n");
    check!(n == 0 && gesturemap_chord(&m, CHORD_PAGE) == gesturemap_chord(&m, CHORD_EDGE));
    // Reset is the built-ins; clearing an action's gestures leaves the chords.
    let (mut m, _) = parsed("pen.Chord2.page=tool:marker\n");
    gesturemap_clear_action(&mut m, SHORTCUT_TOOL_BASE + TOOL_MARKER.0);
    check!(gesturemap_chord(&m, CHORD_PAGE) == SHORTCUT_TOOL_BASE + TOOL_MARKER.0);
    gesturemap_defaults(&mut m);
    check!(gesturemap_chord(&m, CHORD_PAGE) == SHORTCUT_SELECT);
}

fn chords_carry_and_refuse() {
    // An action a later version has: carried, the slot keeps its built-in.
    let (m, n) = parsed("pen.Chord2.page=tool:quill\n");
    check!(n == 0 && gesturemap_chord(&m, CHORD_PAGE) == SHORTCUT_SELECT);
    check!(gesturemap_carried(&m) == b"pen.Chord2.page=tool:quill\n" && formatted(&m).ends_with("pen.Chord2.page=tool:quill\n"));
    // A slot a later version has: carried as any pen slot it does not know.
    let (m, n) = parsed("pen.Chord3.page=select\npen.Chord2.corner=select\n");
    check!(n == 0 && gesturemap_carried(&m) == b"pen.Chord3.page=select\npen.Chord2.corner=select\n");
    // Setting the slot drops what was carried for it.
    let (mut m, _) = parsed("pen.Chord2.page=tool:quill\n");
    check!(gesturemap_chord_set(&mut m, CHORD_PAGE, SHORTCUT_WHITE) == 0 && gesturemap_carried(&m).is_empty());
    // Known but not a chord's: refused and counted; not a name: refused.
    let (m, n) = parsed("pen.Chord2.page=undo\npen.Chord.side=up!\npen.Chord1.page=\n");
    check!(n == 3 && gesturemap_chord(&m, CHORD_PAGE) == SHORTCUT_SELECT && !gesturemap_chord_right(&m));
    let (mut m, _) = parsed("");
    check!(gesturemap_chord_set(&mut m, CHORD_PAGE, SHORTCUT_UNDO) < 0 && gesturemap_chord_set(&mut m, 9, 0) < 0);
    // Every chord line this version writes is one 2.0 to 2.4 carry: three parts under pen., a name-like value.
    let (mut m, _) = parsed("");
    for (slot, act) in [(CHORD_PAGE, 0), (CHORD_EDGE, SHORTCUT_TOOL_BASE + TOOL_CALLIGRAPHY.0), (CHORD_ONE, SHORTCUT_HOLD_AREA_ERASER)] {
        gesturemap_chord_set(&mut m, slot, act);
    }
    gesturemap_chord_set_side(&mut m, true);
    for line in formatted(&m).lines().filter(|l| l.contains("Chord")) {
        let (key, value) = line.split_once('=').unwrap();
        check!(key.starts_with("pen.") && key.split('.').count() == 3 && !value.is_empty());
        check!(value.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b':' | b'_' | b'-' | b'.')));
    }
    // The pen button's hold or drag may be Erase an area while held; its tap may not.
    let (m, n) = parsed("pen.Button.hold=hold-area-eraser\npen.Button.tap=hold-area-eraser\n");
    check!(n == 1 && gesturemap_action(&m, pen(PenBtn::Button, PenKind::Hold)) == SHORTCUT_HOLD_AREA_ERASER);
    check!(gesturemap_action(&m, pen(PenBtn::Button, PenKind::Tap)) == 0);
    let (m, n) = parsed("pen.Button.drag=hold-area-eraser\n");
    check!(n == 0 && gesturemap_action(&m, pen(PenBtn::Button, PenKind::Drag)) == SHORTCUT_HOLD_AREA_ERASER);
    // The sheet's choices are all a chord's.
    check!(CHORD_CHOICES.iter().all(|&a| gesturemap_chord_valid(a)) && CHORD_CHOICES.len() == 12);
}

#[test]
fn test_gesturemap() {
    run!(the_built_ins);
    run!(old_clear_page_defaults_read_as_none);
    run!(a_line_overrides_and_nothing_turns_off);
    run!(refused_lines_are_counted);
    run!(hold_eraser_is_not_a_touch_action);
    run!(pen_and_shape_lines_are_carried);
    run!(loading_the_file);
    run!(the_mirror);
    run!(key_for_order);
    run!(the_names);
    run!(writing_patterns_and_shapes);
    run!(pairs_follow_the_set);
    run!(shape_formats_load_and_write_back);
    run!(owners_format_1_lines_load_and_fire);
    run!(format2_fixture_is_current);
    run!(fixture_shapes_under_the_new_rules);
    run!(atomic_saves_and_read_protection);
    run!(pen_slots_write_clear_and_move);
    run!(pen_slot_validation);
    run!(pen_hardware_capability_and_raw_carry);
    run!(pen_forward_carry_refusal_is_atomic);
    run!(pen_carry_limits_and_read_failures);
    run!(chords_built_ins_and_round_trip);
    run!(chords_carry_and_refuse);
    done();
}
