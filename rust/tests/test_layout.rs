// test_layout.rs: the Custom layout model (#493): civil dates, the `grimoire-layout 1` parser and canonical writer,
// their caps and refusals, what a newer version wrote, tokens and the names baked in a language, the builder's
// edits, the geometry every page size solves to, a page's identity, and the store helpers the lanes start from.
#![allow(clippy::needless_range_loop)]
mod testlib;
use grimoire::prelude::*;
use testlib::*;

fn srand(seed: u32) {
    // SAFETY: srand only sets the C library's generator state.
    unsafe { libc::srand(seed) }
}
fn rand() -> usize {
    // SAFETY: rand has no preconditions.
    unsafe { libc::rand() as usize }
}

fn day(y: i32, m: u8, d: u8) -> CivilDate {
    CivilDate { y, m, d }
}
fn parse(t: &str) -> LytDoc {
    match lyt_parse(t.as_bytes()) {
        Ok(d) => d,
        Err(e) => panic!("{e:?} for\n{t}"),
    }
}
fn dated(d: &str) -> LytVars {
    let mut v = LytVars::default();
    v.set("date", d);
    v
}

/// DESIGN 2.2's example (the "Week + notes" preset, abridged), in the order it is shown there (not canonical)
const WEEK: &str = "grimoire-layout 1
fmt.day={weekday} {d} {month} {year}
lang=en
name=Week + notes
root=1
n.1=down
n.1.kids=2,3,4
n.1.lines=1
n.1.sizes=1000,*3,*2
n.2=heading
n.2.text={fmt.weekname}
n.3=repeat
n.3.count=7
n.3.each=day
n.3.from=week
n.3.kids=5
n.3.link=1
n.5=heading
n.5.size=s
n.5.text={wd} {d}
n.5.frame=thin
n.4=paper
n.4.kind=10
";

/// Unknown things a newer version may write, already canonical: a head key, a block word with an `else`, a key on a
/// known block, and an orphan subtree no known key reaches.
const MIXED: &str = "grimoire-layout 1
lang=en
name=Mixed
root=1
zz.future=1
n.1=across
n.1.kids=2,3
n.1.sizes=*1,*2
n.2=sticker
n.2.else=heading
n.2.future=x
n.3=paper
n.3.kind=10
n.3.shade=3
n.9=spiral
n.9.kids=10
n.10=blank
";

// ---- calendar ----

// Civil dates: leap years, every day from 0001-01-01 to 9999-12-31 round trips through its day number in order,
// ISO weeks across the year's end, Sunday-start week numbers, weeks' first days, months added both ways and clamped,
// strict text, and GRIMOIRE_SIM_TODAY in sim builds.
fn calendar_rules() {
    check!(!civil_is_leap(1900) && civil_is_leap(2000) && civil_is_leap(2024) && !civil_is_leap(2023));
    check!(civil_days_in_month(2024, 2) == 29 && civil_days_in_month(1900, 2) == 28 && civil_days_in_month(2027, 13) == 0);
    check!(civil_days(day(1970, 1, 1)) == 0 && civil_weekday(day(1970, 1, 1)) == 3);
    let (a, b) = (civil_days(day(1, 1, 1)), civil_days(day(9999, 12, 31)));
    let mut prev = civil_from_days(a);
    let mut ok = prev == day(1, 1, 1);
    for n in a + 1..=b {
        let d = civil_from_days(n);
        ok &= civil_days(d) == n && civil_valid(d.y, d.m as u32, d.d as u32) && d > prev;
        ok &= civil_weekday(d) == (civil_weekday(prev) + 1) % 7;
        prev = d;
    }
    check!(ok && prev == day(9999, 12, 31));
    // (outside the years: clamped)
    check!(civil_from_days(a - 1) == day(1, 1, 1) && civil_from_days(b + 1) == day(9999, 12, 31));
    check!(civil_add_days(day(9999, 12, 31), 5) == day(9999, 12, 31));
    check!(civil_add_days(day(2028, 2, 28), 1) == day(2028, 2, 29) && civil_add_days(day(2027, 3, 1), -1) == day(2027, 2, 28));
    check!(civil_iso_week(day(2020, 12, 31)) == (2020, 53) && civil_iso_week(day(2021, 1, 3)) == (2020, 53));
    check!(civil_iso_week(day(2027, 1, 4)) == (2027, 1) && civil_iso_week(day(2026, 12, 31)) == (2026, 53));
    check!(civil_week_number(day(2021, 1, 3), CAL_MONDAY) == 53 && civil_week_number(day(2027, 1, 4), CAL_MONDAY) == 1);
    // Sunday weeks: the week holding 1 January is week 1 (2027-01-01 is a Friday)
    check!(civil_week_number(day(2026, 12, 27), CAL_SUNDAY) == 1 && civil_week_number(day(2027, 1, 2), CAL_SUNDAY) == 1);
    check!(civil_week_number(day(2027, 1, 3), CAL_SUNDAY) == 2);
    check!(civil_week_number(day(2027, 12, 25), CAL_SUNDAY) == 52 && civil_week_number(day(2027, 12, 26), CAL_SUNDAY) == 1);
    check!(civil_week_start(day(2027, 1, 6), CAL_MONDAY) == day(2027, 1, 4));
    check!(civil_week_start(day(2027, 1, 6), CAL_SUNDAY) == day(2027, 1, 3));
    check!(civil_week_start(day(2027, 1, 3), CAL_SUNDAY) == day(2027, 1, 3));
    check!(civil_add_months(2027, 11, 3) == (2028, 2) && civil_add_months(2027, 1, -1) == (2026, 12));
    check!(civil_add_months(2027, 1, -25) == (2024, 12) && civil_add_months(2027, 6, 0) == (2027, 6));
    check!(civil_add_months(9999, 12, 1) == (9999, 12) && civil_add_months(1, 1, -1) == (1, 1));
    check!(civil_parse("2027-01-06") == Some(day(2027, 1, 6)) && civil_parse("2028-02-29") == Some(day(2028, 2, 29)));
    for bad in ["2027-1-06", "2027-01-6", "2027-02-29", " 2027-01-06", "2027-01-06 ", "0000-01-01", "+027-01-06", "2027/01/06", "", "20270106"] {
        check!(civil_parse(bad).is_none());
    }
    check!(civil_text(day(1, 1, 1)) == "0001-01-01" && civil_text(day(2027, 12, 9)) == "2027-12-09");
    check!(civil_parse_month("2027-01") == Some((2027, 1)) && civil_parse_month("2027-13").is_none());
    check!(civil_parse_month("2027-1").is_none() && civil_parse_month("2027-01-01").is_none());
    check!(civil_month_text(2027, 1) == "2027-01");
    let t = calendar_today();
    check!(civil_valid(t.y, t.m as u32, t.d as u32));
    #[cfg(feature = "sim")]
    {
        std::env::set_var("GRIMOIRE_SIM_TODAY", "2027-01-06");
        check!(calendar_today() == day(2027, 1, 6));
        std::env::set_var("GRIMOIRE_SIM_TODAY", "2027-02-30");
        let t = calendar_today();
        check!(t != day(2027, 2, 30) && civil_valid(t.y, t.m as u32, t.d as u32));
        std::env::remove_var("GRIMOIRE_SIM_TODAY");
    }
}

// ---- text ----

// Every block and container through lyt_write and lyt_parse unchanged (every parameter of each written), canonical
// text a fixed point, the same key for the same layout written in another order (with comments, blank lines and CRLF),
// another key for another layout, and the recipe of DESIGN 2.2's example.
fn round_trip_every_block_and_container() {
    let mut words: Vec<&str> = lyt_blocks().iter().map(|b| b.word).collect();
    words.extend(["down", "across", "repeat"]);
    for w in words {
        let mut d = lyt_new(w);
        let root = d.root;
        let defs: Vec<&LytParamDef> = match w {
            "down" | "across" => lyt_split_params().iter().collect(),
            "repeat" => lyt_repeat_params().iter().collect(),
            _ => lyt_block(w).map_or(vec![], |b| b.params.iter().collect()),
        };
        let n = d.node_mut(root).unwrap();
        for p in defs {
            n.set_param(p.key, p.default);
        }
        n.set_param("frame", "thin");
        n.set_param("caption", "Caption {date}");
        n.set_param("pad", "100");
        check!(lyt_check(&d).is_ok());
        let t = lyt_write(&d);
        let back = lyt_parse(t.as_bytes());
        check!(back.as_ref() == Ok(&d));
        check!(back.is_ok_and(|b| lyt_write(&b) == t));
        check!(lyt_key(&d) == lyt_key(&parse(&t)));
    }
    let week = parse(WEEK);
    let canon = lyt_write(&week);
    check!(canon != WEEK && lyt_write(&parse(&canon)) == canon && parse(&canon) == week);
    check!(canon.starts_with("grimoire-layout 1\nfmt.day=") && canon.ends_with("n.5.text={wd} {d}\n"));
    check!(canon.contains("n.3.count=7\nn.3.each=day\nn.3.from=week\nn.3.kids=5\nn.3.link=1\nn.4=paper\n"));
    // (the same lines in another order, with comments, blank lines and CRLF)
    let mut lines: Vec<&str> = WEEK.lines().skip(1).collect();
    lines.reverse();
    let mut other = String::from("grimoire-layout 1\r\n# reordered\r\n\r\n");
    for l in lines {
        other.push_str(l);
        other.push_str("\r\n   \n");
    }
    let o = parse(&other);
    check!(o == week && lyt_key(&o) == lyt_key(&week));
    let mut changed = week.clone();
    changed.node_mut(4).unwrap().set_param("kind", "11");
    check!(lyt_key(&changed) != lyt_key(&week));
    check!(lyt_recipe(&week) == "down[heading 10mm | repeat(7 day)[heading] *3 | paper:10 *2]");
    let mut s = week.clone();
    s.node_mut(1).unwrap().sizes = vec![LytSize::Mm(1234), LytSize::Auto, LytSize::Mm(5)];
    check!(lyt_recipe(&s) == "down[heading 12.3mm | repeat(7 day)[heading] | paper:10 0.1mm]");
    check!(week.name() == "Week + notes" && week.head("lang") == Some("en") && week.root == 1);
}

fn err(t: &str) -> Option<LytErr> {
    lyt_parse(t.as_bytes()).err()
}

// Every refusal of DESIGN 2.7, whole: header, a newer major, 64 KiB + 1, a 513-byte line, 2,049 lines, 257 nodes, 13
// levels, 33 keys on a node, a NUL, invalid UTF-8, a key twice, a kid that does not exist, two parents, a cycle, a
// repeat with two kids, sizes that do not match the kids, and a malformed node id; each cap's own limit is accepted.
fn every_refusal() {
    const OK: &str = "grimoire-layout 1\nroot=1\nn.1=blank\n";
    check!(lyt_parse(OK.as_bytes()).is_ok());
    for h in ["", "\n", "grimoire-layout\nroot=1\n", "grimoire-layout 01\n", "grimoire-layout 0\n", "Grimoire-layout 1\n", "grimoire-layout  1\n", "grimoire-layout 1 \n"] {
        check!(err(h) == Some(LytErr::Header));
    }
    check!(err("grimoire-layout 2\nroot=1\nn.1=blank\n") == Some(LytErr::Major(2)));
    // 64 KiB: comments to exactly the cap, then one byte more
    let mut big = String::from(OK);
    while big.len() + 101 <= LYT_FILE_MAX {
        big.push_str(&format!("#{}\n", "x".repeat(99)));
    }
    big.push('#');
    while big.len() < LYT_FILE_MAX - 1 {
        big.push('y');
    }
    big.push('\n');
    check!(big.len() == LYT_FILE_MAX && lyt_parse(big.as_bytes()).is_ok());
    big.push('\n');
    check!(err(&big) == Some(LytErr::TooBig));
    let line = |n: usize| format!("{OK}name={}\n", "a".repeat(n - 5));
    check!(lyt_parse(line(512).as_bytes()).is_ok());
    check!(err(&line(513)) == Some(LytErr::Line(4)));
    let lines = |n: usize| format!("{OK}{}", "#\n".repeat(n - 3));
    check!(lyt_parse(lines(2048).as_bytes()).is_ok());
    check!(err(&lines(2049)) == Some(LytErr::Caps));
    let nodes = |n: u16| {
        let mut t = String::from("grimoire-layout 1\nroot=1\n");
        for i in 1..=n {
            t.push_str(&format!("n.{i}=blank\n"));
        }
        t
    };
    check!(lyt_parse(nodes(256).as_bytes()).is_ok());
    check!(err(&nodes(257)) == Some(LytErr::Caps));
    let chain = |levels: u16| {
        let mut t = String::from("grimoire-layout 1\nroot=1\n");
        for i in 1..levels {
            t.push_str(&format!("n.{i}=down\nn.{i}.kids={}\n", i + 1));
        }
        t.push_str(&format!("n.{levels}=blank\n"));
        t
    };
    check!(lyt_parse(chain(12).as_bytes()).is_ok());
    check!(err(&chain(13)) == Some(LytErr::Caps));
    let keys = |n: usize| {
        let mut t = String::from(OK);
        for i in 0..n {
            t.push_str(&format!("n.1.k{i}=v\n"));
        }
        t
    };
    check!(lyt_parse(keys(32).as_bytes()).is_ok());
    check!(err(&keys(33)) == Some(LytErr::Caps));
    check!(err(&format!("{OK}name=a\0b\n")) == Some(LytErr::Text(4)));
    check!(lyt_parse(&[OK.as_bytes(), b"name=\xff\xfe\n"].concat()).err() == Some(LytErr::Text(4)));
    check!(err(&format!("{OK}name=a\rb\n")) == Some(LytErr::Text(4)));
    check!(err(&format!("{OK}name=a\nname=b\n")) == Some(LytErr::Duplicate(5)));
    check!(err(&format!("{OK}n.1.text=a\nn.1.text=b\n")) == Some(LytErr::Duplicate(5)));
    check!(err(&format!("{OK}n.1=paper\n")) == Some(LytErr::Duplicate(4)));
    check!(err(&format!("{OK}root=1\n")) == Some(LytErr::Duplicate(4)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.2=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.2=down\nn.2.kids=4\nn.3=down\nn.3.kids=4\nn.4=blank\n") == Some(LytErr::Tree));
    check!(err("grimoire-layout 1\nroot=1\nn.1=blank\nn.5=down\nn.5.kids=6\nn.6=down\nn.6.kids=5\n") == Some(LytErr::Tree));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=1\n") == Some(LytErr::Tree));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2\nn.2=down\nn.2.kids=1\n") == Some(LytErr::Tree));
    check!(err("grimoire-layout 1\nroot=1\nn.1=repeat\nn.1.kids=2,3\nn.2=blank\nn.3=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=repeat\nn.2=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.1.sizes=*1\nn.2=blank\nn.3=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2\nn.1.sizes=*0\nn.2=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2\nn.1.sizes=0100\nn.2=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=down\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=paper\nn.1.kids=2\nn.2=blank\n") == Some(LytErr::Node(1)));
    check!(err("grimoire-layout 1\nroot=1\nn.1=blank\nn.2.text=x\n") == Some(LytErr::Node(2)));
    for bad in ["n.01=blank", "n.513=blank", "n.0=blank", "n.x=blank", "n.1.=x", "N.1=blank", "n.1=Blank", "n.1=a.b", "no equals", "=x"] {
        check!(matches!(err(&format!("{OK}{bad}\n")), Some(LytErr::Line(4) | LytErr::Duplicate(4))));
    }
    check!(err("grimoire-layout 1\nn.1=blank\n") == Some(LytErr::Tree));
    check!(err("grimoire-layout 1\nroot=2\nn.1=blank\n") == Some(LytErr::Tree));
    check!(err("grimoire-layout 1\nroot=01\nn.1=blank\n") == Some(LytErr::Line(2)));
    // (a value no line can hold, a key twice, a broken tree: lyt_check refuses what is built in memory too)
    let mut d = parse(OK);
    check!(lyt_check(&d).is_ok());
    d.head.push(("name".into(), "a\nroot=9".into()));
    check!(lyt_check(&d).is_err());
    let mut d = parse(OK);
    d.nodes[0].kids.push(1);
    check!(lyt_check(&d) == Err(LytErr::Node(1)));
    let mut d = parse(OK);
    d.major = 2;
    check!(lyt_check(&d) == Err(LytErr::Major(2)));
}

// What a newer version wrote is carried byte for byte (an unknown head key, a block word with its `else`, an unknown
// key on a known block, an orphan subtree), read as it should be (the else's block, the unknown key as written, the
// orphans no leaves), kept by edits; need= naming an unknown feature makes the layout newer (no boxes).
fn unknown_things_carried() {
    let d = parse(MIXED);
    check!(lyt_write(&d) == MIXED);
    check!(d.head("zz.future") == Some("1") && lyt_param(&d, 3, "shade") == "3");
    check!(lyt_block_of(d.node(2).unwrap()).map(|b| b.word) == Some("heading"));
    check!(lyt_block_of(d.node(9).unwrap()).is_none() && lyt_leaves(&d) == vec![2, 3]);
    check!(!lyt_newer(&d) && lyt_recipe(&d) == "across[sticker *1 | paper:10 *2]");
    let mut e = d.clone();
    check!(lyt_set_block(&mut e, 3, "checklist"));
    let t = lyt_write(&e);
    check!(t.contains("n.3=checklist\nn.3.shade=3\n") && !t.contains("n.3.kind") && t.contains("n.9=spiral\nn.9.kids=10\nn.10=blank\n"));
    check!(t.contains("zz.future=1\n") && t.contains("n.2=sticker\nn.2.else=heading\nn.2.future=x\n"));
    let g = lyt_solve(&d, &LytVars::default(), 1860, 2480, 300.0);
    check!(g.boxes.len() == 3 && !g.boxes.iter().any(|b| b.node >= 9));
    let mut n = d.clone();
    n.set_head("need", "fancy-thing");
    check!(lyt_newer(&n) && lyt_solve(&n, &LytVars::default(), 1860, 2480, 300.0).boxes.is_empty());
    n.set_head("need", "");
    check!(!lyt_newer(&n));
    // (a value out of its range reads as the default; a choice this build lacks too)
    let mut v = parse(WEEK);
    v.node_mut(3).unwrap().set_param("count", "99");
    v.node_mut(5).unwrap().set_param("size", "xl");
    check!(lyt_param(&v, 3, "count") == "7" && lyt_param(&v, 5, "size") == "m" && lyt_param(&v, 5, "align") == "left");
    check!(lyt_param(&v, 77, "size").is_empty() && lyt_param(&v, 5, "nothing").is_empty());
}

// 20,000 seeded mutations of good descriptions (bytes flipped, inserted and dropped, lines doubled, swapped and cut):
// no panic anywhere (parse, check, write, recipe, solve), and whatever parses is written to a fixed point.
fn fuzz_parse() {
    let seeds: Vec<String> = vec![
        WEEK.to_string(),
        MIXED.to_string(),
        lyt_write(&lyt_new("schedule")),
        "grimoire-layout 1\nroot=1\nn.1=repeat\nn.1.count=62\nn.1.kids=2\nn.2=repeat\nn.2.cols=8\nn.2.kids=3\nn.3=tracker\n".to_string(),
    ];
    const ALPHABET: &[u8] = b"0123456789=,.*#\n\rabcdekn{}-_ \x00\xff";
    srand(493);
    let mut parsed = 0;
    let mut ok = true;
    for i in 0..20_000 {
        let mut t: Vec<u8> = seeds[i % seeds.len()].clone().into_bytes();
        for _ in 0..1 + rand() % 4 {
            let n = t.len().max(1);
            match rand() % 7 {
                0 => {
                    let at = rand() % n;
                    if at < t.len() {
                        t[at] = ALPHABET[rand() % ALPHABET.len()];
                    }
                }
                1 => t.insert(rand() % (t.len() + 1), ALPHABET[rand() % ALPHABET.len()]),
                2 => {
                    if !t.is_empty() {
                        t.remove(rand() % t.len());
                    }
                }
                3 => {
                    let ls: Vec<&[u8]> = t.split(|&c| c == b'\n').collect();
                    let k = rand() % ls.len();
                    let mut o = Vec::new();
                    for (j, l) in ls.iter().enumerate() {
                        o.extend_from_slice(l);
                        o.push(b'\n');
                        if j == k {
                            o.extend_from_slice(l);
                            o.push(b'\n');
                        }
                    }
                    t = o;
                }
                4 => {
                    let mut ls: Vec<Vec<u8>> = t.split(|&c| c == b'\n').map(|l| l.to_vec()).collect();
                    let (a, b) = (1 + rand() % ls.len().max(2), 1 + rand() % ls.len().max(2));
                    if a < ls.len() && b < ls.len() {
                        ls.swap(a, b);
                    }
                    t = ls.join(&b'\n');
                }
                5 => t.truncate(rand() % n),
                _ => {
                    // a digit changed in place (ids, sizes and counts)
                    let ds: Vec<usize> = (0..t.len()).filter(|&j| t[j].is_ascii_digit()).collect();
                    if !ds.is_empty() {
                        let j = ds[rand() % ds.len()];
                        t[j] = b'0' + (rand() % 10) as u8;
                    }
                }
            }
        }
        let Ok(d) = lyt_parse(&t) else { continue };
        parsed += 1;
        let w = lyt_write(&d);
        let back = lyt_parse(w.as_bytes());
        ok &= back.as_ref() == Ok(&d) && back.is_ok_and(|b| lyt_write(&b) == w) && lyt_check(&d).is_ok();
        let _ = lyt_recipe(&d);
        if i % 4 == 0 {
            let g = lyt_solve(&d, &dated("2027-01-06"), 1404, 1872, 227.0);
            ok &= g.boxes.len() <= LYT_CELLS_MAX;
        }
    }
    check!(ok);
    check!(parsed > 2_000);
}

// ---- tokens and names ----

// Tokens fill in from a page's bindings ({date}, {wd}, {w1}, {dd}, {week}, {fmt.*}, {{ as a brace, unknown tokens and
// unbound dates as nothing, at most 95 bytes, a format naming itself not looping); names baked in English and in
// Spanish ("lunes", "enero", narrow L M X J V S D) stay with the layout whatever the language later.
fn tokens_and_baked_names() {
    i18n_set("en");
    let d = lyt_new("heading");
    check!(d.head("lang") == Some("en") && d.head("made") == Some(GRIMOIRE_VERSION));
    check!(d.head("names.w1") == Some("M,T,W,T,F,S,S") && d.head("names.wd") == Some("Mon,Tue,Wed,Thu,Fri,Sat,Sun"));
    check!(d.head("names.month").is_some_and(|m| m.starts_with("January,February,") && m.ends_with(",December")));
    check!(d.head("names.index") == Some("Index") && d.head("fmt.week") == Some("Week {week}"));
    let v = dated("2027-01-04");
    check!(lyt_expand(&d, &v, "{date}") == "Monday 4 January 2027");
    check!(lyt_expand(&d, &v, "{wd} {d}|{w1}|{dd}/{m}/{year}|{mon}|{week}") == "Mon 4|M|04/1/2027|Jan|1");
    check!(lyt_expand(&d, &v, "{fmt.weekname}") == "Week 1, 2027" && lyt_format(&d, &v, "fmt.month") == "January 2027");
    check!(lyt_expand(&d, &v, "{{date} {nope}x {date") == "{date} x {date");
    check!(lyt_expand(&d, &LytVars::default(), "{date}|{weekday}|{d}|{week}|{fmt.weekname}") == "||||");
    check!(lyt_format(&d, &LytVars::default(), "fmt.day").is_empty());
    let mut t = v.clone();
    t.set("title", "Plans");
    t.set("i", "3");
    check!(lyt_expand(&d, &t, "{title} {i}") == "Plans 3");
    let long = lyt_expand(&d, &v, &"{date}".repeat(20));
    check!(long.len() <= LYT_TEXT_MAX && long.starts_with("Monday 4 January 2027Monday"));
    let mut selfish = d.clone();
    selfish.set_head("fmt.day", "{date}{fmt.day}!");
    check!(lyt_expand(&selfish, &v, "{date}") == "!");
    let mut sun = d.clone();
    sun.set_head("weekstart", "6");
    check!(lyt_expand(&sun, &dated("2027-01-03"), "{week}") == "2" && lyt_expand(&d, &dated("2027-01-03"), "{week}") == "53");
    // a week's name carries the year its week belongs to, not its first day's (integration, #493): the Sunday week
    // from 2026-12-27 is week 1 of 2027, the Monday week from 2029-12-31 week 1 of 2030, the Monday week from
    // 2026-12-28 week 53 of 2026; a plain {year} is still the date's
    check!(lyt_format(&sun, &dated("2026-12-27"), "fmt.weekname") == "Week 1, 2027");
    check!(lyt_expand(&sun, &dated("2026-12-27"), "{fmt.weekname}|{year}") == "Week 1, 2027|2026");
    check!(lyt_format(&d, &dated("2029-12-31"), "fmt.weekname") == "Week 1, 2030");
    check!(lyt_format(&d, &dated("2026-12-28"), "fmt.weekname") == "Week 53, 2026");
    check!(lyt_format(&sun, &dated("2027-12-26"), "fmt.weekname") == "Week 1, 2028");
    check!(civil_week_year(day(2027, 1, 1), CAL_MONDAY) == 2026 && civil_week_year(day(2027, 1, 1), CAL_SUNDAY) == 2027);
    // (names a head list lacks or miscounts: English)
    let mut odd = d.clone();
    odd.set_head("names.wd", "a,b");
    check!(lyt_expand(&odd, &v, "{wd}") == "Mon");
    check!(i18n_set("es"));
    let e = lyt_new("heading");
    check!(e.head("lang") == Some("es"));
    check!(e.head("names.weekday").is_some_and(|w| w.starts_with("lunes,martes,")));
    check!(e.head("names.month").is_some_and(|m| m.starts_with("enero,febrero,")));
    check!(e.head("names.w1") == Some("L,M,X,J,V,S,D") && e.head("names.index") == Some("\u{cd}ndice"));
    check!(lyt_expand(&e, &v, "{date}") == "lunes, 4 de enero de 2027");
    check!(lyt_format(&e, &v, "fmt.weekname") == "Semana 1, 2027");
    i18n_set("en");
    check!(lyt_expand(&e, &v, "{date}") == "lunes, 4 de enero de 2027");
}

// ---- edits ----

// The builder's edits on known shapes: a split nests then inserts siblings with their shares, a fixed size splits in
// mm, merge joins sizes, remove collapses a split of one, a graft mixes another layout in (renumbered, its head left),
// set_block keeps frame and unknown keys; refused edits change nothing.
fn edits_on_known_shapes() {
    let mut d = lyt_new("paper");
    check!(lyt_split(&mut d, 1, LytAxis::Down, 5000) == Some(2));
    check!(lyt_recipe(&d) == "down[paper:10 *1 | paper:10 *1]" && d.root == 3);
    check!(lyt_split(&mut d, 1, LytAxis::Down, 2500) == Some(4));
    check!(lyt_recipe(&d) == "down[paper:10 *1 | paper:10 *3 | paper:10 *4]");
    check!(lyt_merge(&mut d, 4) == Some(4));
    check!(lyt_recipe(&d) == "down[paper:10 *1 | paper:10 *7]");
    check!(lyt_remove(&mut d, 1) == Some(4));
    check!(lyt_recipe(&d) == "paper:10" && d.root == 4 && d.nodes.len() == 1);
    let before = d.clone();
    check!(lyt_remove(&mut d, 4).is_none() && lyt_merge(&mut d, 4).is_none() && d == before);
    check!(lyt_split(&mut d, 4, LytAxis::Across, 0).is_none() && lyt_split(&mut d, 4, LytAxis::Across, 10_000).is_none() && d == before);
    check!(!lyt_set_block(&mut d, 4, "down") && !lyt_set_block(&mut d, 4, "sticker") && d == before);
    // fixed sizes split in mm
    let mut a = lyt_new("across");
    check!(lyt_set_sizes(&mut a, 1, &[LytSize::Mm(3000), LytSize::Share(1)]));
    check!(lyt_split(&mut a, 2, LytAxis::Across, 5000).is_some());
    check!(lyt_recipe(&a) == "across[blank 15mm | blank 15mm | blank *1]");
    check!(!lyt_set_sizes(&mut a, 1, &[LytSize::Share(1)]) && !lyt_set_size(&mut a, 1, LytSize::Share(0)));
    check!(lyt_set_size(&mut a, 3, LytSize::Auto) && lyt_recipe(&a) == "across[blank 15mm | blank 15mm | blank]");
    // a graft mixes another layout in place of a region
    let week = parse(WEEK);
    let mut g = lyt_new("across");
    g.set_head("name", "Mine");
    let r = lyt_graft(&mut g, 2, &week);
    check!(r == Some(2) && lyt_check(&g).is_ok() && g.name() == "Mine");
    check!(lyt_recipe(&g) == "across[down[heading 10mm | repeat(7 day)[heading] *3 | paper:10 *2] | blank]");
    check!(lyt_set_block(&mut g, 3, "checklist"));
    check!(lyt_recipe(&g) == "across[down[heading 10mm | repeat(7 day)[heading] *3 | paper:10 *2] | checklist]");
    // set_block keeps a region's frame and caption, drops the old block's own keys and its kids
    let mut b = parse(WEEK);
    check!(lyt_set_block(&mut b, 3, "schedule"));
    check!(lyt_recipe(&b) == "down[heading 10mm | schedule *3 | paper:10 *2]" && b.node(5).is_none());
    check!(b.node(3).is_some_and(|n| n.params.is_empty()));
    let mut f = parse(WEEK);
    check!(lyt_set_block(&mut f, 5, "checklist") && f.node(5).is_some_and(|n| n.param("frame") == Some("thin") && n.param("text").is_none()));
    // removing a repeat's template takes the repeat
    let mut t = parse(WEEK);
    check!(lyt_remove(&mut t, 5).is_some() && t.node(3).is_none() && lyt_recipe(&t) == "down[heading 10mm | paper:10 *2]");
    check!(lyt_leaves(&parse(WEEK)) == vec![2, 5, 4]);
    check!(lyt_parent(&parse(WEEK), 5) == Some((3, 0)) && lyt_parent(&parse(WEEK), 1).is_none());
    // a graft of a newer or broken layout changes nothing
    let mut n = parse(WEEK);
    let mut newer = lyt_new("paper");
    newer.set_head("need", "fancy");
    let was = n.clone();
    check!(lyt_graft(&mut n, 4, &newer).is_none() && n == was);
}

// 500 random edits (split, merge, remove, set_block, sizes, grafts) from one region: each leaves lyt_check Ok and the
// text a fixed point, and a refused edit changes nothing.
fn random_edits_keep_the_rules() {
    srand(4930);
    let week = parse(WEEK);
    let mut d = lyt_new("paper");
    let mut done = 0;
    let words: Vec<&str> = lyt_blocks().iter().map(|b| b.word).collect();
    let mut ok = true;
    for _ in 0..500 {
        let ids: Vec<u16> = d.nodes.iter().map(|n| n.id).collect();
        let node = ids[rand() % ids.len()];
        let before = d.clone();
        let axis = if rand().is_multiple_of(2) { LytAxis::Down } else { LytAxis::Across };
        let size = match rand() % 3 {
            0 => LytSize::Mm((rand() % 6000) as u32),
            1 => LytSize::Share(1 + (rand() % 9) as u32),
            _ => LytSize::Auto,
        };
        let changed = match rand() % 8 {
            0 | 1 => lyt_split(&mut d, node, axis, 1 + (rand() % 9999) as u32).is_some(),
            2 => lyt_merge(&mut d, node).is_some(),
            3 => d.nodes.len() > 6 && lyt_remove(&mut d, node).is_some(),
            4 => lyt_set_block(&mut d, node, words[rand() % words.len()]),
            5 => lyt_set_size(&mut d, node, size),
            6 => {
                let k = d.node(node).map_or(0, |n| n.kids.len());
                lyt_set_sizes(&mut d, node, &vec![size; k])
            }
            _ => d.nodes.len() < 120 && lyt_graft(&mut d, node, &week).is_some(),
        };
        if changed {
            done += 1;
        } else {
            ok &= d == before;
        }
        ok &= lyt_check(&d).is_ok();
        let w = lyt_write(&d);
        ok &= lyt_parse(w.as_bytes()).as_ref() == Ok(&d);
        let g = lyt_solve(&d, &dated("2027-01-06"), 1404, 1872, 227.0);
        ok &= !g.boxes.is_empty();
    }
    check!(ok);
    check!(done > 150);
}

// ---- geometry ----

const SIZES: [(i32, i32, f32); 5] = [(1860, 2480, 300.0), (1986, 2648, 300.0), (1920, 2560, 300.0), (1404, 1872, 227.0), (2480, 1860, 300.0)];

/// fixed mm, shares and an auto, a repeat of 6 in 3 columns, nested splits: no gaps, pads, frames or captions
const TILE: &str = "grimoire-layout 1
root=1
n.1=down
n.1.kids=2,3,4
n.1.sizes=1200,*3,=
n.2=heading
n.3=across
n.3.kids=5,6
n.3.sizes=*2,*1
n.4=tracker
n.5=repeat
n.5.count=6
n.5.cols=3
n.5.kids=7
n.6=down
n.6.kids=8,9
n.6.sizes=*1,4000
n.7=checklist
n.8=month
n.9=paper
";

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

// At every page size the leaves tile the page with no gap and no overlap; fixed sizes are their mm exactly; shares
// split deterministically (largest remainder, ties to the earlier kid); the margins are the head's; mirroring
// reverses across splits only; px are DESIGN 2.4's formula.
fn geometry_tiles_every_page() {
    check!(lyt_mm_px(2540, 100.0) == 100 && lyt_mm_px(0, 300.0) == 0 && lyt_mm_px(-2540, 100.0) == -100);
    check!(lyt_mm_px(1200, 300.0) == 142 && lyt_mm_px(500, 300.0) == 59 && lyt_mm_px(1200, 227.0) == 107);
    let d = parse(TILE);
    for (w, h, dpi) in SIZES {
        let g = lyt_solve(&d, &LytVars::default(), w, h, dpi);
        check!(g.page == Rect { x: lyt_mm_px(500, dpi), y: lyt_mm_px(1200, dpi), w: w - 2 * lyt_mm_px(500, dpi), h: h - lyt_mm_px(1200, dpi) - lyt_mm_px(500, dpi) });
        let leaves: Vec<&LytBox> = g.boxes.iter().filter(|b| !d.node(b.node).unwrap().is_container()).collect();
        check!(leaves.len() == 1 + 6 + 2 + 1 && g.boxes.len() == 4 + leaves.len());
        let area: i64 = leaves.iter().map(|b| b.rect.w as i64 * b.rect.h as i64).sum();
        check!(area == g.page.w as i64 * g.page.h as i64);
        let mut ok = true;
        for i in 0..leaves.len() {
            ok &= rect_contains_rect(g.page, leaves[i].rect) && leaves[i].rect.w > 0 && leaves[i].rect.h > 0;
            for j in i + 1..leaves.len() {
                ok &= !overlap(leaves[i].rect, leaves[j].rect);
            }
        }
        check!(ok);
        let bx = |n: u16| *g.boxes.iter().find(|b| b.node == n).unwrap();
        check!(bx(2).rect.h == lyt_mm_px(1200, dpi) && bx(9).rect.h == lyt_mm_px(4000, dpi));
        let (a, b) = (bx(5).rect.w, bx(6).rect.w);
        check!(a + b == bx(3).rect.w && (a - 2 * b).abs() <= 2);
        check!(g.boxes.iter().filter(|b| b.node == 7).map(|b| b.cell).collect::<Vec<_>>() == vec![1, 2, 3, 4, 5, 6]);
        check!(lyt_solve(&d, &LytVars::default(), w, h, dpi) == g);
        check!(g.dividers.iter().filter(|v| v.parent == 1).count() == 2 && g.dividers.iter().filter(|v| v.parent == 3).count() == 1);
    }
    // ties to the earlier kid; no margins
    let t = parse("grimoire-layout 1\nroot=1\ntop=0\nside=0\nbottom=0\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=*1,*1,*1\nn.2=blank\nn.3=blank\nn.4=blank\n");
    let g = lyt_solve(&t, &LytVars::default(), 50, 100, 300.0);
    check!(g.page == Rect { x: 0, y: 0, w: 50, h: 100 });
    check!(g.boxes.iter().skip(1).map(|b| b.rect.h).collect::<Vec<_>>() == vec![34, 33, 33]);
    check!(g.boxes.iter().skip(1).map(|b| b.rect.y).collect::<Vec<_>>() == vec![0, 34, 67]);
    // fixed sizes that do not fit shrink in proportion and are cramped
    let s = parse("grimoire-layout 1\nroot=1\ntop=0\nside=0\nbottom=0\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=20000,20000,*1\nn.2=blank\nn.3=blank\nn.4=blank\n");
    let g = lyt_solve(&s, &LytVars::default(), 1000, 1000, 300.0);
    check!(g.boxes.iter().skip(1).map(|b| b.rect.h).collect::<Vec<_>>() == vec![500, 500, 0]);
    check!(g.cramped == vec![2, 3, 4]);
    // mirror: the across split's kids right to left (the divider's index stays the logical one); downs unchanged
    let m = "grimoire-layout 1\nroot=1\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*1,*2\nn.2=down\nn.2.kids=4,5\nn.2.sizes=*1,*3\nn.3=blank\nn.4=blank\nn.5=blank\n";
    let plain = lyt_solve(&parse(m), &LytVars::default(), 1860, 2480, 300.0);
    let mut md = parse(m);
    md.set_head("mirror", "1");
    let mirrored = lyt_solve(&md, &LytVars::default(), 1860, 2480, 300.0);
    let at = |g: &LytGeom, n: u16| g.boxes.iter().find(|b| b.node == n).unwrap().rect;
    check!(at(&plain, 2).x == plain.page.x && at(&mirrored, 3).x == mirrored.page.x);
    check!(at(&mirrored, 2).x + at(&mirrored, 2).w == mirrored.page.x + mirrored.page.w);
    check!(at(&plain, 2).w == at(&mirrored, 2).w && at(&plain, 4).h == at(&mirrored, 4).h && at(&plain, 4).y == at(&mirrored, 4).y);
    check!(mirrored.dividers.iter().any(|v| v.parent == 1 && v.index == 0 && v.at == at(&mirrored, 3).x + at(&mirrored, 3).w));
    // frame, pad and caption come off the content; a gap separates kids
    let c = "grimoire-layout 1\nroot=1\nn.1=down\nn.1.caption=Notes\nn.1.frame=heavy\nn.1.gap=200\nn.1.kids=2,3\nn.1.pad=100\nn.2=blank\nn.3=blank\n";
    let g = lyt_solve(&parse(c), &LytVars::default(), 1860, 2480, 300.0);
    let (r, ct) = (g.boxes[0].rect, g.boxes[0].content);
    let inset = lyt_mm_px(100, 300.0) + 5;
    check!(ct.x == r.x + inset && ct.w == r.w - 2 * inset && ct.y == r.y + inset + lyt_mm_px(600, 300.0));
    check!(ct.y + ct.h == r.y + r.h - inset);
    let (k1, k2) = (g.boxes[1].rect, g.boxes[2].rect);
    check!(k1.y == ct.y && k2.y == k1.y + k1.h + lyt_mm_px(200, 300.0) && k2.y + k2.h == ct.y + ct.h);
}

const DAYS: &str = "grimoire-layout 1
root=1
n.1=repeat
n.1.count=7
n.1.each=day
n.1.from=week
n.1.kids=2
n.2=heading
n.2.text={wd} {d}
";

fn cell_dates(d: &LytDoc, v: &LytVars) -> Vec<Option<CivilDate>> {
    lyt_solve(d, v, 1860, 2480, 300.0).boxes.iter().filter(|b| b.node == 2).map(|b| b.date).collect()
}

// A dated repeat's cells: the page's week from Monday or from Sunday, a leap February's 29 days, the year's months,
// the 62-cell cap and the 1,024-box cap; undated weekday cells still name their weekday; lyt_hit finds a cell's
// template and lyt_divider_at a split's divider.
fn repeat_cells_and_hits() {
    let d = parse(DAYS);
    let v = dated("2027-01-06");
    check!(cell_dates(&d, &v) == (4..=10).map(|n| Some(day(2027, 1, n))).collect::<Vec<_>>());
    let mut s = d.clone();
    s.set_head("weekstart", "6");
    check!(cell_dates(&s, &v) == (3..=9).map(|n| Some(day(2027, 1, n))).collect::<Vec<_>>());
    let mut m = d.clone();
    m.node_mut(1).unwrap().set_param("from", "month");
    m.node_mut(1).unwrap().remove_param("count");
    let feb = cell_dates(&m, &dated("2028-02-10"));
    check!(feb.len() == 29 && feb[0] == Some(day(2028, 2, 1)) && feb[28] == Some(day(2028, 2, 29)));
    m.node_mut(1).unwrap().set_param("count", "10");
    check!(cell_dates(&m, &dated("2028-02-10")).len() == 10);
    let mut y = d.clone();
    y.node_mut(1).unwrap().set_param("each", "month");
    y.node_mut(1).unwrap().set_param("from", "year");
    y.node_mut(1).unwrap().remove_param("count");
    let mut sv = dated("2027-05-02");
    check!(cell_dates(&y, &sv) == (1..=12).map(|n| Some(day(2027, n, 1))).collect::<Vec<_>>());
    sv.set("start", "2027-09");
    let ys = cell_dates(&y, &sv);
    check!(ys.len() == 12 && ys[0] == Some(day(2027, 9, 1)) && ys[11] == Some(day(2028, 8, 1)));
    let mut w = d.clone();
    w.node_mut(1).unwrap().set_param("each", "week");
    w.node_mut(1).unwrap().set_param("from", "month");
    w.node_mut(1).unwrap().remove_param("count");
    // (January 2027 touches 5 Monday weeks: 28 Dec to 31 Jan; February 2027, Monday 1 to Sunday 28, exactly 4)
    check!(cell_dates(&w, &dated("2027-01-20")).len() == 5 && cell_dates(&w, &dated("2027-02-20")).len() == 4);
    check!(cell_dates(&w, &dated("2027-05-20")).len() == 6);
    let mut cap = d.clone();
    cap.node_mut(1).unwrap().set_param("from", "year");
    cap.node_mut(1).unwrap().remove_param("count");
    check!(cell_dates(&cap, &v).len() == LYT_REPEAT_MAX as usize);
    let nest = parse("grimoire-layout 1\nroot=1\nn.1=repeat\nn.1.count=62\nn.1.kids=2\nn.2=repeat\nn.2.count=62\nn.2.kids=3\nn.3=blank\n");
    let g = lyt_solve(&nest, &LytVars::default(), 1860, 2480, 300.0);
    check!(g.boxes.len() == LYT_CELLS_MAX && g.cramped.contains(&3));
    // undated: the weekday cells still know their weekday (from the week's start)
    let u = LytVars::default();
    let g = lyt_solve(&d, &u, 1860, 2480, 300.0);
    let cells: Vec<&LytBox> = g.boxes.iter().filter(|b| b.node == 2).collect();
    check!(cells.len() == 7 && cells.iter().all(|b| b.date.is_none()));
    let names: Vec<String> = cells.iter().map(|b| lyt_expand(&d, &lyt_box_vars(&d, &u, b), "{wd}{d}")).collect();
    check!(names == ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]);
    let first = lyt_solve(&s, &u, 1860, 2480, 300.0).boxes.into_iter().find(|b| b.node == 2).unwrap();
    check!(lyt_expand(&s, &lyt_box_vars(&s, &u, &first), "{wd}") == "Sun");
    let dv = lyt_solve(&d, &v, 1860, 2480, 300.0);
    let c3 = dv.boxes.iter().find(|b| b.node == 2 && b.cell == 3).unwrap();
    check!(lyt_expand(&d, &lyt_box_vars(&d, &v, c3), "{wd} {d} {i}") == "Wed 6 3");
    check!(lyt_hit(&dv, c3.rect.x + c3.rect.w / 2, c3.rect.y + c3.rect.h / 2) == Some(2));
    check!(lyt_hit(&dv, 0, 0).is_none());
    let sp = parse("grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3\nn.2=blank\nn.3=blank\n");
    let g = lyt_solve(&sp, &u, 1860, 2480, 300.0);
    check!(g.dividers.len() == 1 && g.dividers[0].axis == LytAxis::Down && g.dividers[0].at == g.boxes[2].rect.y);
    let at = g.dividers[0].at;
    check!(lyt_divider_at(&g, g.page.x + 40, at + 3, 8) == Some(0) && lyt_divider_at(&g, g.page.x + 40, at + 30, 8).is_none());
    check!(lyt_divider_at(&g, g.page.x - 40, at, 8).is_none());
    check!(lyt_hit(&g, g.page.x + 5, at - 5) == Some(2) && lyt_hit(&g, g.page.x + 5, at + 5) == Some(3));
}

// ---- page identity and the store ----

// A page's layout key: 0 off a layout, never 0 on one, and another for another tail or another notebook.
fn page_keys() {
    let blank = page_new(100, 100, PAPER_BLANK);
    check!(lyt_page_key(&blank) == 0);
    let mut a = page_new(100, 100, paper_layout(LYT_ROLE_REPEAT, 7));
    a.nb.set_bytes(b"0123456789abcdef");
    let k0 = lyt_page_key(&a);
    check!(k0 != 0);
    a.tail = b"lout\x04\x00\x00\x00abcd".to_vec();
    let k1 = lyt_page_key(&a);
    a.tail = b"lout\x04\x00\x00\x00abce".to_vec();
    let k2 = lyt_page_key(&a);
    check!(k1 != 0 && k2 != 0 && k1 != k2 && k0 != k1);
    let mut b = a.clone();
    check!(lyt_page_key(&b) == k2);
    b.nb.set_bytes(b"fedcba9876543210");
    check!(lyt_page_key(&b) != k2);
    b.paper = paper_layout(LYT_ROLE_FIXED, 7);
    check!(lyt_page_key(&b) != 0);
    b.paper = PaperKind(0x6300_0007);
    check!(lyt_page_key(&b) == 0);
}

// lyt_pages_using on a real notebook: pages on paper_layout(0, 7) and (1, 7) are found in order, one on another id
// is not, a missing page file counts as the notebook's paper; and store_new_page_paper keeps a repeating layout and
// gives a fixed one's follower the notebook's paper.
fn store_helpers() {
    let r = format!("{}/layout-{}", tl_tmp(), std::process::id());
    let _ = std::fs::remove_dir_all(&r);
    check!(store_init(&r) == 0);
    let mut nb = NotebookInfo::default();
    check!(store_create("Planner", "", PAPER_DOTS, &mut nb) == 0);
    while nb.page_ids.len() < 5 {
        let end = nb.npages();
        check!(store_add_page(&mut nb, end, PAPER_DOTS) == 0);
    }
    let papers = [PAPER_DOTS, paper_layout(LYT_ROLE_REPEAT, 7), paper_layout(LYT_ROLE_FIXED, 7), paper_layout(LYT_ROLE_REPEAT, 8), paper_layout(LYT_ROLE_REPEAT, 7)];
    let (mut w, mut h) = (0, 0);
    store_notebook_page_size(&nb, &mut w, &mut h);
    for (i, &k) in papers.iter().enumerate() {
        let mut p = page_new(w, h, k);
        p.nb.set_bytes(nb.id.as_bytes());
        check!(store_save_page(&nb, i as i32, &p) == 0);
        check!(store_page_paper(&nb, i as i32) == k);
    }
    let ids = nb.page_ids.clone();
    let mut dir = String::new();
    store_notebook_dir(nb.id.as_str(), &mut dir, 700);
    check!(std::fs::remove_file(format!("{dir}/p{}.qpg", ids[4])).is_ok());
    check!(lyt_pages_using(&nb, 7) == vec![ids[1], ids[2]]);
    check!(lyt_pages_using(&nb, 8) == vec![ids[3]] && lyt_pages_using(&nb, 9).is_empty());
    let mut on = nb.clone();
    on.paper = paper_layout(LYT_ROLE_REPEAT, 7);
    check!(lyt_pages_using(&on, 7) == vec![ids[1], ids[2], ids[4]]);
    check!(store_new_page_paper(&nb, paper_layout(LYT_ROLE_REPEAT, 7)) == paper_layout(LYT_ROLE_REPEAT, 7));
    check!(store_new_page_paper(&nb, paper_layout(LYT_ROLE_FIXED, 7)) == PAPER_DOTS);
    check!(store_new_page_paper(&on, paper_layout(LYT_ROLE_FIXED, 7)) == paper_layout(LYT_ROLE_REPEAT, 7));
    let _ = std::fs::remove_dir_all(&r);
}

#[test]
fn test_layout() {
    run!(calendar_rules);
    run!(round_trip_every_block_and_container);
    run!(every_refusal);
    run!(unknown_things_carried);
    run!(fuzz_parse);
    run!(tokens_and_baked_names);
    run!(edits_on_known_shapes);
    run!(random_edits_keep_the_rules);
    run!(geometry_tiles_every_page);
    run!(repeat_cells_and_hits);
    run!(page_keys);
    run!(store_helpers);
    done();
}
