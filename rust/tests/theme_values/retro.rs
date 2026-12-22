// Retro's recorded values: what each element, each private piece of a screen and each face of its text draws in it, as
// three numbers by the name its test gives it: CRC-32s at 300, 212 and 331 dpi, or a test's own three. The two themes
// before it have theirs in the tables of those tests (rust/tests/test_theme.rs, test_font.rs and test_pixel_fonts.rs, and
// theme_crcs in rust/src).
//
// THE PLACE TO FILL. RETRO is empty until Retro's pictures are approved, and while it is empty nothing here is compared.
// To record it, with the tests' usual toolchain on an arm64 Mac:
//   GRIMOIRE_GOLDEN_PRINT=1 cargo test --features sim --lib --test test_theme --test test_font --test test_pixel_fonts -- --nocapture --test-threads=1 2>&1 |
//     grep -o '("[^"]*", \[0x[0-9a-f]*, 0x[0-9a-f]*, 0x[0-9a-f]*\]),' | sort -u
// and put the lines it prints between the brackets. From then on every name has to be here with its values.
pub const RETRO: &[(&str, [u32; 3])] = &[];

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
