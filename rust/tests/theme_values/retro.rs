// Retro's recorded values: what each element, each private piece of a screen and each face of its text draws in it, as
// three numbers by the name its test gives it: CRC-32s at 300, 212 and 331 dpi, or a test's own three. The two themes
// before it have theirs in the tables of those tests (rust/tests/test_theme.rs, test_font.rs and test_pixel_fonts.rs, and
// theme_crcs in rust/src).
//
// Every name has to be here with its values. To record them again after a wanted change of the look, with the tests' usual
// toolchain on an arm64 Mac:
//   GRIMOIRE_GOLDEN_PRINT=1 cargo test --features sim --lib --test test_theme --test test_font --test test_pixel_fonts -- --nocapture --test-threads=1 2>&1 |
//     grep -o '("[^"]*", \[0x[0-9a-f]*, 0x[0-9a-f]*, 0x[0-9a-f]*\]),' | sort -u
// and put the lines it prints between the brackets.
pub const RETRO: &[(&str, [u32; 3])] = &[
    ("a list's dots", [0x1d941572, 0x24e796c6, 0xfaefa295]),
    ("a name's tag on the map", [0x4112d7f1, 0xf2990163, 0xbfe17e35]),
    ("a strip of segments", [0x72b63ddc, 0xa8e6bafd, 0x62b2f879]),
    ("a tile's name", [0xadd2eace, 0xcd3bf0a1, 0x51a9cfdb]),
    ("an ordinary font, a Bold file", [0x5d118a8c, 0x00025bfe, 0x00000000]),
    ("an ordinary font, a weight axis", [0xa0f0f28e, 0x00025b14, 0x00000000]),
    ("an ordinary font, CFF", [0x956c9e93, 0x00025b14, 0x00000000]),
    ("an ordinary font, Literata", [0xaa74c8a8, 0x00023300, 0x00000000]),
    ("an ordinary font, overprint", [0x20faa9a8, 0x00025c4c, 0x00000000]),
    ("buttons", [0x988ab564, 0xb5ad9deb, 0xba959de3]),
    ("controls", [0xd17d9e3f, 0xaf2d743d, 0xf37c05da]),
    ("Custom layout's name and question", [0xa894c6a7, 0x8ffe8c5c, 0x8b5af81a]),
    ("frames", [0x961b6b11, 0xa554c3ff, 0x961b6b11]),
    ("kit buttons", [0x27844bd0, 0x48162d78, 0x2deeaa32]),
    ("kit menus", [0x33bbec4f, 0x1596fd40, 0x5e9c623f]),
    ("kit tiles", [0x33c2a556, 0x339e7ea6, 0xde9d6417]),
    ("leaders and seals", [0x4abd8496, 0x77f33b15, 0x4abd8496]),
    ("lists", [0xab8f9cd6, 0x20a67675, 0x83fc1901]),
    ("measures", [0xa0ed1458, 0x0c9996dc, 0xe28392e6]),
    ("New pixel art's place", [0x0c12eec8, 0x4687e8fd, 0xfe629333]),
    ("rules", [0x64d72b63, 0x3917839b, 0x3a886840]),
    ("sheets", [0xfc14803a, 0x5f7ab7bf, 0x6f741af7]),
    ("text, Bold", [0x576ba04a, 0x00000000, 0x00000000]),
    ("text, Caps", [0x576ba04a, 0x00000000, 0x00000000]),
    ("text, Fixed", [0x52b22a9a, 0x00000000, 0x00000000]),
    ("text, FixedBold", [0x9ec4bbf0, 0x00000000, 0x00000000]),
    ("text, Regular", [0x576ba04a, 0x00000000, 0x00000000]),
    ("text, Title", [0x576ba04a, 0x00000000, 0x00000000]),
    ("the pixel editor's question", [0x13287214, 0xd7aa12d0, 0x450f63c5]),
    ("the pixel editor's size", [0xf0203b58, 0x772f26b4, 0xc9cd0e79]),
    ("the pixel editor", [0xdaf196da, 0x2f4b617d, 0xd6df772a]),
    ("the Store's tags", [0xb8074a46, 0x3f547024, 0xbaedc1ce]),
    ("toasts", [0xfd4cf0a1, 0xbfc8b355, 0x1a8f12b4]),
];

/// Holds what `name` draws in Retro, its three values, to RETRO, or prints it as a line of RETRO.
/// (On the host they are recorded on alone: a smoothed edge is rounded otherwise on others.)
pub fn retro_holds(name: &str, got: [u32; 3]) {
    if !cfg!(all(target_arch = "aarch64", target_vendor = "apple")) {
        return;
    }
    if RETRO.is_empty() || std::env::var_os("GRIMOIRE_GOLDEN_PRINT").is_some() {
        println!("    (\"{name}\", [{:#010x}, {:#010x}, {:#010x}]),", got[0], got[1], got[2]);
        return;
    }
    let of = RETRO.iter().find(|r| r.0 == name).unwrap_or_else(|| panic!("rust/tests/theme_values/retro.rs has no line for \"{name}\": {got:#010x?}"));
    assert_eq!(of.1, got, "\"{name}\" in Retro: {got:#010x?}");
}
