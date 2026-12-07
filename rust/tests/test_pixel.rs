// Not a port of a C test: pixel art (issue #406), its stored form and its editor's pure parts.
//
// A cell stroke (the ballpoint's tip variant 1, TIP_BALLPOINT_CELLS) fills whole cells of the page's one grid: side
// n x 0.625 mm from the page's origin, a pixel in the cell its centre lies in, each cell the panel's gray of the
// stroke's level (255 - 17 x level), darker only. pixel_group makes a piece's strokes (a run of same-valued cells in a
// row each; white cells as white ink laid first; nothing for empty cells), and the page draws the piece cell for cell
// wherever it is put. Ink edges at Solid leaves its grays; white cells cover the ink under them where empty cells let
// it show; Apply pen changes their gray alone; a resize steps in whole cells; a sticker keeps them.
mod testlib;
use grimoire::prelude::*;
use testlib::*;

const DPI: f32 = 300.0;

fn page(w: i32, h: i32, strokes: Vec<Box<Stroke>>) -> Box<Page> {
    let mut p = page_new(w, h, PAPER_BLANK);
    for s in strokes {
        page_add(&mut p, s);
    }
    p
}

fn render(p: &Page) -> Canvas {
    let mut c = Canvas::default();
    assert!(canvas_init(&mut c, p.w, p.h) == 0);
    page_render(&mut c, p, Rect { x: 0, y: 0, w: p.w, h: p.h }, DPI);
    c
}

fn px(c: &Canvas, x: i32, y: i32) -> u8 {
    c.px[(y * c.stride + x) as usize]
}

fn pitch(n: i32) -> f64 {
    n as f64 * mm_to_px(CELL_MM, DPI) as f64
}

// The cell a pixel column or row lies in: its centre's (x + 0.5) floor-divided by the pitch.
fn cell_of_px(x: i32, n: i32) -> i64 {
    ((x as f64 + 0.5) / pitch(n)).floor() as i64
}

// A middle pixel of cell (i, j) (its centre's pixel).
fn mid_px(i: i64, j: i64, n: i32) -> (i32, i32) {
    let p = pitch(n);
    (((i as f64 + 0.5) * p).floor() as i32, ((j as f64 + 0.5) * p).floor() as i32)
}

// A cell stroke of level l (or white ink with l = 16), n steps, through the given page points.
fn cells(n: i32, l: u8, pts: &[(f32, f32)]) -> Box<Stroke> {
    let mut p = ToolParams::default();
    tool_params_default(TOOL_BALLPOINT, &mut p);
    let w = n as f32 * CELL_MM;
    (p.size_min_mm, p.size_max_mm) = (w, w);
    let o = if l == PIX_WHITE { 1.0 } else { l as f32 / 15.0 };
    (p.opacity_min, p.opacity_max) = (o, o);
    let mut s = if l == PIX_WHITE { stroke_new(TOOL_ERASER, &p, erase_seed(TOOL_BALLPOINT, 7)) } else { stroke_new(TOOL_BALLPOINT, &p, 99) };
    s.ext[2] = TIP_BALLPOINT_CELLS;
    for &(x, y) in pts {
        stroke_append(&mut s, &PenSample { x, y, pressure: 1.0, ..Default::default() }, DPI);
    }
    s
}

// s moved by (dx, dy), as a move puts its points.
fn moved(s: &Stroke, dx: f32, dy: f32) -> Box<Stroke> {
    let mut c = stroke_new(s.tool, &s.params, s.seed);
    c.ext = s.ext;
    for q in &s.pts {
        stroke_append(&mut c, &PenSample { x: q.x + dx, y: q.y + dy, ..*q }, DPI);
    }
    c
}

// A grid of w x h with a pattern of every value (empty, the grays, white) in runs and lone cells.
fn pattern(w: i32, h: i32, seed: u32) -> PixGrid {
    let mut g = PixGrid::new(w, h);
    let mut r = seed;
    for y in 0..h {
        for x in 0..w {
            r = r.wrapping_mul(1_103_515_245).wrapping_add(12345);
            // (runs: a value kept for a while)
            if (r >> 16) % 3 != 0 || x == 0 {
                r = r.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let v = ((r >> 16) % 18) as u8;
                g.set(x, y, if v == 17 { 0 } else { v });
            } else {
                let prev = g.get(x - 1, y);
                g.set(x, y, prev);
            }
        }
    }
    g
}

// What cell (x, y) of piece g put at cell offset (ox, oy) shows on canvas c over paper `under` (that cell's gray
// before the piece).
fn expect_cell(v: u8, under: u8) -> u8 {
    match v {
        0 => under,
        PIX_WHITE => 255,
        l => under.min(brush_cell_gray(l as i32)),
    }
}

// ---- the renderer ----

fn a_cell_fills_its_cell_exactly() {
    for n in [1, 2, 5, 19] {
        for l in [1u8, 7, 15] {
            let p = pitch(n);
            let (i, j) = (3i64, 2i64);
            let s = cells(n, l, &[(((i as f64 + 0.5) * p) as f32, ((j as f64 + 0.5) * p) as f32)]);
            // (the page holds the largest cell whole: 19 steps at 300 dpi, cell 3 ends at 561)
            let pg = page(600, 600, vec![s.clone()]);
            let c = render(&pg);
            let mut bad = 0;
            let mut b = RECT_EMPTY;
            for y in 0..600 {
                for x in 0..600 {
                    let inside = cell_of_px(x, n) == i && cell_of_px(y, n) == j;
                    let want = if inside { brush_cell_gray(l as i32) } else { 255 };
                    bad += (px(&c, x, y) != want) as i32;
                    if inside {
                        b = rect_union(b, Rect { x, y, w: 1, h: 1 });
                    }
                }
            }
            check!(bad == 0);
            // its box is its cell
            check!(s.bbox == b);
        }
    }
}

fn a_run_and_a_slant_fill_the_cells_walked() {
    let n = 2;
    let p = pitch(n) as f32;
    let at = |i: i32| (i as f32 + 0.5) * p;
    // a run of cells 2 to 9 in row 4, and a slant from (1, 10) to (7, 13)
    let run = cells(n, 9, &[(at(2), at(4)), (at(9), at(4))]);
    let slant = cells(n, 15, &[(at(1), at(10)), (at(7), at(13))]);
    let walked = pix_walk((1, 10), (7, 13));
    let pg = page(300, 300, vec![run, slant]);
    let c = render(&pg);
    let mut bad = 0;
    for j in 0..20i64 {
        for i in 0..20i64 {
            let (x, y) = mid_px(i, j, n);
            let want = if j == 4 && (2..=9).contains(&i) {
                brush_cell_gray(9)
            } else if (i, j) == (1, 10) || walked.contains(&(i as i32, j as i32)) {
                0
            } else {
                255
            };
            bad += (px(&c, x, y) != want) as i32;
        }
    }
    check!(bad == 0);
    // the walk is 8-connected, one cell a step, and ends where it was going
    check!(walked.len() == 6 && walked.last() == Some(&(7, 13)));
    let mut last = (1, 10);
    for &q in &walked {
        check!((q.0 - last.0).abs() <= 1 && (q.1 - last.1).abs() <= 1 && q != last);
        last = q;
    }
}

// A piece drawn on a page, read back cell by cell (each cell's middle pixel), at cell offset (ox, oy) of the page's
// grid, n steps a cell.
fn read_cells(c: &Canvas, g: &PixGrid, n: i32, ox: i64, oy: i64) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..g.h as i64 {
        for x in 0..g.w as i64 {
            let (px_, py_) = mid_px(x + ox, y + oy, n);
            out.push(px(c, px_, py_));
        }
    }
    out
}

fn a_piece_reads_back_cell_for_cell() {
    for (n, seed) in [(1, 1u32), (3, 2), (6, 3)] {
        let g = pattern(24, 17, seed);
        let grp = pixel_group(&g, n, DPI);
        // one stroke a run, white runs first, every one a cell stroke with its gray
        let runs: usize = (0..g.h)
            .map(|y| (0..g.w).filter(|&x| g.get(x, y) != 0 && (x == 0 || g.get(x - 1, y) != g.get(x, y))).count())
            .sum();
        check!(grp.strokes.len() == runs && grp.ink + grp.carried == runs);
        let first_ink = grp.strokes.iter().position(|s| stroke_is_ink(s)).unwrap_or(grp.strokes.len());
        check!(grp.strokes[..first_ink].iter().all(|s| stroke_is_erase(s) && s.ext[1] == 0));
        check!(grp.strokes[first_ink..].iter().all(|s| stroke_is_ink(s)));
        check!(grp.strokes.iter().all(|s| stroke_tip(s) == TIP_BALLPOINT_CELLS && brush_cell_steps(&s.params) == n && s.pts.len() <= 2));
        let pg = page(grp.w + 40, grp.h + 40, grp.strokes.clone());
        let c = render(&pg);
        let want: Vec<u8> = g.cells.iter().map(|&v| expect_cell(v, 255)).collect();
        check!(read_cells(&c, &g, n, 0, 0) == want);
    }
}

// The piece moved by whole pixels, any number of them (its points no longer on its cells' middles), still draws its
// cells, each where the piece's first cell went; and put by a spot that cells_spot snapped, its points back on
// middles.
fn a_piece_keeps_its_shape_wherever_it_is_moved() {
    let g = pattern(20, 14, 9);
    for n in [1, 2, 4] {
        let grp = pixel_group(&g, n, DPI);
        let want: Vec<u8> = g.cells.iter().map(|&v| expect_cell(v, 255)).collect();
        let mut bad = 0;
        let mut snapped_bad = 0;
        for k in 0..60 {
            let (dx, dy) = ((k * 37 % 431) as f32, (k * 53 % 389) as f32);
            let strokes: Vec<Box<Stroke>> = grp.strokes.iter().map(|s| moved(s, dx, dy)).collect();
            let pg = page(grp.w + 460, grp.h + 420, strokes);
            let c = render(&pg);
            let p = pitch(n);
            let (ox, oy) = (((0.5 * p + dx as f64) / p).floor() as i64, ((0.5 * p + dy as f64) / p).floor() as i64);
            bad += (read_cells(&c, &g, n, ox, oy) != want) as i32;
            // snapped: the first point on a middle
            let first = grp.strokes.iter().find(|s| !s.pts.is_empty()).unwrap();
            let sp = cells_spot(first, Turn::IDENT, Spot { dx, dy, scale: 1.0 }, DPI);
            check!((sp.dx - dx).abs() <= (0.5 * p) as f32 + 0.01 && (sp.dy - dy).abs() <= (0.5 * p) as f32 + 0.01);
            let q = first.pts[0].x + sp.dx;
            let frac = (q as f64 / p).fract();
            snapped_bad += ((frac - 0.5).abs() > 1e-3) as i32;
        }
        check!(bad == 0);
        check!(snapped_bad == 0);
    }
}

// ---- over ink, and the settings ----

// Ink under the piece: white cells paint the paper's white over it, empty cells let it show, gray cells darken it
// only.
fn white_covers_and_empty_shows_through() {
    let n = 3;
    let mut g = PixGrid::new(8, 8);
    for x in 0..8 {
        g.set(x, 2, PIX_WHITE);
        g.set(x, 5, 4);
    }
    let grp = pixel_group(&g, n, DPI);
    // a black bar across every cell under the piece, drawn first
    let p = pitch(n) as f32;
    let mut prm = ToolParams::default();
    tool_params_default(TOOL_BALLPOINT, &mut prm);
    (prm.size_min_mm, prm.size_max_mm, prm.opacity_min, prm.opacity_max) = (12.0, 12.0, 1.0, 1.0);
    let mut strokes = Vec::new();
    for y in 0..8 {
        let mut bar = stroke_new(TOOL_BALLPOINT, &prm, 5 + y as u32);
        stroke_append(&mut bar, &PenSample { x: -40.0, y: (y as f32 + 0.5) * p, pressure: 1.0, ..Default::default() }, DPI);
        stroke_append(&mut bar, &PenSample { x: 9.0 * p + 40.0, y: (y as f32 + 0.5) * p, pressure: 1.0, ..Default::default() }, DPI);
        strokes.push(bar);
    }
    let under = render(&page(300, 300, strokes.clone()));
    strokes.extend(grp.strokes.iter().cloned());
    let c = render(&page(300, 300, strokes));
    let mut bad = 0;
    for y in 0..8 {
        for x in 0..8 {
            let (mx, my) = mid_px(x as i64, y as i64, n);
            bad += (px(&c, mx, my) != expect_cell(g.get(x, y), px(&under, mx, my))) as i32;
        }
    }
    check!(bad == 0);
    // (the bars are dark there: white is what covered them, not the paper showing)
    let (mx, my) = mid_px(3, 2, n);
    check!(px(&under, mx, my) < 60 && px(&c, mx, my) == 255);
    let (mx, my) = mid_px(3, 3, n);
    check!(px(&c, mx, my) == px(&under, mx, my) && px(&c, mx, my) < 60);
}

// Ink edges at Solid: a cell's gray stays its gray (a dark one is not made black), while plain ballpoint ink of the
// same darkness turns solid.
fn solid_ink_edges_keep_the_grays() {
    let g = {
        let mut g = PixGrid::new(16, 1);
        for x in 0..16 {
            g.set(x, 0, x as u8);
        }
        g
    };
    let grp = pixel_group(&g, 2, DPI);
    check!(grp.strokes.iter().all(|s| !stroke_may_be_solid(s)));
    let mut plain = ToolParams::default();
    tool_params_default(TOOL_BALLPOINT, &mut plain);
    check!(brush_ink_solid(TOOL_BALLPOINT, TIP_FIRST, &plain, 0));
    for s in &grp.strokes {
        check!(!brush_ink_solid(TOOL_BALLPOINT, TIP_BALLPOINT_CELLS, &s.params, 0));
    }
    let was = ink_edges();
    ink_edges_set(InkEdges::Solid);
    let c = render(&page(grp.w + 20, grp.h + 20, grp.strokes.clone()));
    ink_edges_set(was);
    let want: Vec<u8> = g.cells.iter().map(|&v| expect_cell(v, 255)).collect();
    check!(read_cells(&c, &g, 2, 0, 0) == want);
}

// ---- the lasso ----

// Apply pen: a cell stroke keeps its tool, tip, cells and size and takes the pen's darkness; white cells stay as
// they are; a piece already the pen's gray is no change.
fn apply_pen_changes_the_gray_alone() {
    let mut g = PixGrid::new(6, 2);
    g.set(0, 0, 3);
    g.set(1, 0, 3);
    g.set(4, 1, PIX_WHITE);
    let grp = pixel_group(&g, 4, DPI);
    let mut pen = ToolParams::default();
    tool_params_default(TOOL_FINELINER, &mut pen);
    let lvl = brush_pen_level(TOOL_FINELINER, &pen);
    check!((1..=15).contains(&lvl));
    let r = lasso_restyled(&grp, TOOL_FINELINER, &pen, DPI);
    check!(r.strokes.len() == grp.strokes.len());
    for (a, b) in grp.strokes.iter().zip(&r.strokes) {
        check!(a.tool == b.tool && a.ext == b.ext && a.pts.len() == b.pts.len() && a.bbox == b.bbox);
        check!(a.params.size_max_mm == b.params.size_max_mm && a.params.size_min_mm == b.params.size_min_mm);
        if stroke_is_ink(a) {
            check!(brush_cell_level(&b.params) == lvl && restyle_changes(a, TOOL_FINELINER, &pen) == (lvl != 3));
            check!(!restyle_changes(b, TOOL_FINELINER, &pen));
        } else {
            check!(a.params.opacity_max == b.params.opacity_max && !restyle_changes(a, TOOL_FINELINER, &pen));
        }
    }
    // the exact-area lasso judges them whole
    check!(grp.strokes.iter().filter(|s| stroke_is_ink(s)).all(|s| !stroke_cuttable(s)));
}

// A resize steps in whole cells: the scale to the nearest cell size (or the largest no more than the room), and
// the widths a resize scales give back that cell size.
fn a_resize_steps_in_whole_cells() {
    check!(cells_scale(2, 1.4, false) == 1.5);
    check!(cells_scale(2, 1.2, false) == 1.0);
    check!(cells_scale(4, 0.3, false) == 0.25);
    check!(cells_scale(4, 0.1, false) == 0.25); // (one step at the least)
    check!(cells_scale(3, 0.9, true) == 2.0 / 3.0);
    check!(cells_scale(1, 40.0, false) == CELL_STEPS_MAX as f32);
    let mut g = PixGrid::new(4, 4);
    g.set(1, 1, 8);
    let mut grp = pixel_group(&g, 2, DPI);
    check!(cells_steps(grp.strokes.iter().map(|b| &**b)) == Some(2));
    lasso_scale_widths(&mut grp, 2.5);
    check!(cells_steps(grp.strokes.iter().map(|b| &**b)) == Some(5));
    // mixed sizes: no one step suits both
    let other = pixel_group(&g, 3, DPI);
    let both: Vec<&Stroke> = grp.strokes.iter().chain(other.strokes.iter()).map(|b| &**b).collect();
    check!(cells_steps(both) == Some(0));
    check!(cells_steps(std::iter::empty()) == None);
    // the grid's own resize: around the centre, a crop counted
    let mut h = PixGrid::new(16, 16);
    h.set(0, 0, 5);
    h.set(8, 8, 9);
    check!(pix_resize_loses(&h, 8, 8) == 1);
    let s = pix_resized(&h, 8, 8);
    check!(s.w == 8 && s.h == 8 && s.get(4, 4) == 9 && s.count() == 1);
    let b = pix_resized(&s, 32, 20);
    check!(b.w == 32 && b.h == 20 && b.get(4 + 12, 4 + 6) == 9 && pix_resize_loses(&s, 32, 20) == 0);
    check!(PixGrid::new(4, 500).w == PIX_MIN && PixGrid::new(4, 500).h == PIX_MAX);
}

// ---- the editor's grid ----

fn fill_is_four_connected() {
    let mut g = PixGrid::new(8, 8);
    // a diagonal wall of 15: a fill of the empty cells above it does not cross it
    for k in 0..8 {
        g.set(k, k, 15);
    }
    let changed = pix_fill(&mut g, 7, 0, 4);
    check!(changed.len() == 28 && g.get(0, 7) == 0 && g.get(7, 0) == 4 && g.get(3, 3) == 15);
    check!(pix_fill(&mut g, 7, 0, 4).is_empty());
    check!(pix_fill(&mut g, -1, 0, 4).is_empty());
}

fn the_fit_size_fills_most_of_the_view() {
    let g = PixGrid::new(32, 32);
    let n = pixel_fit_steps(&g, 1860, 2480, DPI);
    let side = 32.0 * n as f32 * mm_to_px(CELL_MM, DPI);
    check!(side <= 0.8 * 1860.0 && 32.0 * (n + 1) as f32 * mm_to_px(CELL_MM, DPI) > 0.8 * 1860.0);
    check!(pixel_fit_steps(&PixGrid::new(128, 128), 300, 300, DPI) == 1);
    check!(pixel_fit_steps(&PixGrid::new(8, 8), 4000, 4000, DPI) == CELL_STEPS_MAX);
}

// ---- stored ----

// A page file keeps a piece's strokes as they are (the tip, the widths, the darkness), and so does a sticker; one
// read back draws the same cells.
fn stored_in_a_page_and_a_sticker() {
    let g = pattern(16, 12, 4);
    let grp = pixel_group(&g, 2, DPI);
    let p = page(grp.w + 10, grp.h + 10, grp.strokes.clone());
    let mut buf = Vec::new();
    check!(page_serialize(&p, &mut buf) == 0);
    let mut back = None;
    check!(page_deserialize(&buf, &mut back) == 0);
    let back = back.unwrap();
    check!(back.strokes.len() == p.strokes.len());
    for (a, b) in p.strokes.iter().zip(&back.strokes) {
        check!(a.tool == b.tool && a.seed == b.seed && stroke_tip(b) == TIP_BALLPOINT_CELLS && a.params.size_max_mm == b.params.size_max_mm);
        check!(a.params.opacity_max == b.params.opacity_max && a.pts.len() == b.pts.len() && a.bbox == b.bbox);
    }
    let want: Vec<u8> = g.cells.iter().map(|&v| expect_cell(v, 255)).collect();
    check!(read_cells(&render(&back), &g, 2, 0, 0) == want);
    // a sticker: saved and read back
    let root = std::env::temp_dir().join(format!("grimoire-pixel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    check!(store_init(root.to_str().unwrap()) == 0);
    let name = pixel_sticker_name();
    check!(name.as_deref() == Some("Pixel art 1"));
    let saved = sticker_save(&grp, name.as_deref(), DPI);
    check!(saved.as_deref() == Ok("Pixel art 1"));
    check!(pixel_sticker_name().as_deref() == Some("Pixel art 2"));
    let list = stickers_list();
    check!(list.len() == 1);
    let s = sticker_read(&list[0].file);
    check!(s.is_ok());
    if let Ok(s) = s {
        check!(s.strokes.len() == grp.strokes.len());
        check!(s.strokes.iter().all(|x| stroke_tip(x) == TIP_BALLPOINT_CELLS && brush_cell_steps(&x.params) == 2));
        check!(s.strokes.iter().filter(|x| stroke_is_erase(x)).all(|x| stroke_render_tool(x) == TOOL_BALLPOINT && x.ext[1] == 0));
        // put back on the grid (its box went to the origin) by cells_spot, it draws the piece again
        let first = s.strokes.iter().find(|x| !x.pts.is_empty()).unwrap();
        let sp = cells_spot(first, Turn::IDENT, Spot { dx: 0.0, dy: 0.0, scale: 1.0 }, DPI);
        let strokes: Vec<Box<Stroke>> = s.strokes.iter().map(|x| moved(x, sp.dx, sp.dy)).collect();
        let c = render(&page(grp.w + 40, grp.h + 40, strokes));
        // (the piece's first cell is where the first stroke's first point now is)
        let p0 = pitch(2);
        let (fx, fy) = (((first.pts[0].x + sp.dx) as f64 / p0).floor() as i64, ((first.pts[0].y + sp.dy) as f64 / p0).floor() as i64);
        let (gx, gy) = (((grp.strokes[0].pts[0].x as f64) / p0).floor() as i64, ((grp.strokes[0].pts[0].y as f64) / p0).floor() as i64);
        check!(read_cells(&c, &g, 2, fx - gx, fy - gy) == want);
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn test_pixel() {
    run!(a_cell_fills_its_cell_exactly);
    run!(a_run_and_a_slant_fill_the_cells_walked);
    run!(a_piece_reads_back_cell_for_cell);
    run!(a_piece_keeps_its_shape_wherever_it_is_moved);
    run!(white_covers_and_empty_shows_through);
    run!(solid_ink_edges_keep_the_grays);
    run!(apply_pen_changes_the_gray_alone);
    run!(a_resize_steps_in_whole_cells);
    run!(fill_is_four_connected);
    run!(the_fit_size_fills_most_of_the_view);
    run!(stored_in_a_page_and_a_sticker);
    done();
}
