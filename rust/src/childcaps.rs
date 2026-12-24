//! The caps every background child carries (DESIGN.md 4 and 7, lane L9): `oom_score_adj` 500, so the
//! kernel takes background work before the UI, and `RLIMIT_AS` at the child's address space as it was
//! forked (the UI's, copy-on-write) plus a margin for its kind, so a child that grows without bound
//! fails by itself instead of taking the Kindle with it. The bgjob children, the detached child and
//! the share server's render children and Live view's viewer children all take them. They are a Linux
//! kernel's: on Linux, and in a build with the `linux-kernel` feature (a Linux kernel under another
//! system's name, PORTING.md); elsewhere (the host build on macOS) nothing is applied, and the plan says
//! so (`child_caps_plan`'s `as_bytes` is None). A child that cannot read its own size is capped on Linux
//! at CHILD_VM_UNREAD plus its margin, and left without the address-space cap in a `linux-kernel` build
//! (`child_vm_base`).

use crate::prelude::*;

/// What every background child's `oom_score_adj` is: above the UI's (0), below the PDF worker's (1000).
pub const CHILD_OOM_ADJ: i32 = 500;

/// How much address space beyond its size at fork a child of this kind may take. The mirror streams
/// (one page's canvases, its picture and its compressed stream): measured at the Scribe's page size
/// (rust/tests/test_pdf_colour_memory.rs, 2026-11-09), a colour page on a near-incompressible photo-like
/// picture takes 51 MiB, 69 when the next page shares the picture (a kept copy); 128 MiB leaves about
/// 60 MiB for the allocator, dense ink and the address space beyond the live bytes. A picture job has its
/// own tighter cap around the decode (bgwork_template.rs), which this one stays above.
pub fn child_margin(kind: BgKind) -> u64 {
    const MIB: u64 = 1 << 20;
    match kind {
        BgKind::MirrorPdf => 128 * MIB,
        BgKind::GraphLayout | BgKind::GraphLayoutAll | BgKind::PagePreviews => 128 * MIB,
        BgKind::Template | BgKind::ImportFolder => 512 * MIB,
        // the PDF import's writer: one page (4.6 MB gray, 13.8 MB RGB) and its PNG buffers. The worker it
        // execs sets its own RLIMIT_AS (sandbox.rs, sized to the PDF), which this soft limit never bounds.
        BgKind::PdfImport => 256 * MIB,
        // the font check's writer: one font file read whole (24 MB at most), a second copy of it beside the first
        // (48 MB), the preview, and room for the allocator. The worker it execs sets its own RLIMIT_AS (sandbox.rs).
        BgKind::FontCheck => 128 * MIB,
        // a file copy: one buffer of 64 KiB (bgwork_copy.rs), nothing decoded
        BgKind::CopyFile => 64 * MIB,
        // a file's preview (bgwork_previews.rs): a picture read whole (64 MB at most) or a font (24 MB), handed to the
        // worker, and a 300 x 400 picture back. The worker it execs sets its own RLIMIT_AS (sandbox.rs).
        BgKind::FilePreviews => 128 * MIB,
        // a package's picture (pkgpics.rs): an icon file (256 KiB at most) or a screenshot's (8 MiB), handed to the
        // worker, a gray picture of at most 2560 x 2560 back and its cache file's bytes beside it. The worker it
        // execs sets its own RLIMIT_AS (sandbox.rs).
        BgKind::PackagePictures => 64 * MIB,
        // Empty trash (bgwork_empty.rs): the names it was given (5,000 at most) and one folder's names at a time for
        // each level it is inside, nothing read from a file
        BgKind::EmptyTrash => 64 * MIB,
        // handwriting's reading (hwrindex.rs): a recognizer's network as f32 (22 MB for the largest the Store would
        // carry) and its language model with its cache, one page and its features
        BgKind::ReadInk | BgKind::ReadSelection => 192 * MIB,
        _ => 256 * MIB,
    }
}

/// The processor time a child of this kind may take, in seconds (RLIMIT_CPU, 2.4): far past what its work takes
/// on the Kindle (a notebook's previews or its PDF, page by page, each page bounded by page.rs PAGE_COST_MAX), so
/// it never ends a job that is getting somewhere, and a child that spins on a hostile file is ended instead of
/// keeping the queue for hours. What a killed job had finished stays (previews, the mirror's pages); the job fails
/// and the queue moves on. A worker a child starts (PDF, font, picture) is a process of its own: it inherits these
/// limits and sets its own, lower ones (sandbox.rs), never above this hard limit (each budget is at least every
/// worker's).
pub fn child_cpu_budget(kind: BgKind) -> u64 {
    const MIN: u64 = 60;
    match kind {
        BgKind::MirrorPdf => 60 * MIN,
        BgKind::PagePreviews | BgKind::CompactPages | BgKind::PdfImport | BgKind::InkLedger => 30 * MIN,
        BgKind::GraphLayout | BgKind::GraphLayoutAll => 10 * MIN,
        // (a worker these exec sets its own, lower: a picture's 300 s, a slice's 60; under this hard limit, never above)
        BgKind::Template | BgKind::ImportFolder | BgKind::FontCheck | BgKind::FilePreviews | BgKind::CopyFile | BgKind::EmptyTrash | BgKind::PackagePictures => 10 * MIN,
        BgKind::PageTemplate => 30 * MIN,
        // (a slice of 20 s by the clock; on the Kindle the processor's share of it, a little more with the reader)
        BgKind::ReadInk | BgKind::ReadSelection => 10 * MIN,
    }
}
/// A share render child's processor time (one page's PNG, a zip of raw pages, a picture): seconds.
pub const SHARE_CHILD_CPU: u64 = 5 * 60;

/// Puts RLIMIT_CPU on this process (in a child, right after the fork): `secs` soft, which ends it, and a few
/// seconds more hard, never above a hard limit already set nor over a lower one. Live view's viewers take none:
/// they serve a session as long as it is open, and their work is the UI's frame, which they only read. Returns
/// the soft limit that took, None where none did.
pub fn child_cpu_apply(secs: u64) -> Option<u64> {
    #[cfg(any(target_os = "linux", feature = "linux-kernel"))]
    {
        let mut was = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        // SAFETY: getrlimit writes one rlimit into was, which we own.
        if unsafe { libc::getrlimit(libc::RLIMIT_CPU, &mut was) } != 0 {
            return None;
        }
        let soft = secs as libc::rlim_t;
        if was.rlim_cur != libc::RLIM_INFINITY && was.rlim_cur <= soft {
            return Some(was.rlim_cur as u64); // (as low already)
        }
        let hard = if was.rlim_max == libc::RLIM_INFINITY { soft + 5 } else { (soft + 5).min(was.rlim_max) };
        if soft > hard {
            return None;
        }
        let r = libc::rlimit { rlim_cur: soft, rlim_max: hard };
        // SAFETY: setrlimit reads one rlimit from r.
        if unsafe { libc::setrlimit(libc::RLIMIT_CPU, &r) } == 0 {
            return Some(secs);
        }
        None
    }
    #[cfg(not(any(target_os = "linux", feature = "linux-kernel")))]
    {
        let _ = secs;
        None
    }
}

/// The share server's render children: a page's PNG, a raw page in a zip, a picture, the spool's blocks.
pub const SHARE_CHILD_MARGIN: u64 = 128 << 20;
/// Live view's viewer children: the frame they read is the UI's (shared, there at the fork); their own is a
/// row buffer, a page of tiles and the PNG of a tile at a time.
pub const VIEWER_CHILD_MARGIN: u64 = 64 << 20;

/// The caps a child gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChildCaps {
    pub oom_adj: i32,
    /// the `RLIMIT_AS` soft limit; None where the address space is not known (not a Linux kernel, or a
    /// `linux-kernel` build whose child cannot read its own size)
    pub as_bytes: Option<u64>,
}

/// The caps for a child whose address space is `vm` bytes now and whose kind's margin is `margin`.
pub fn child_caps_plan(vm: Option<u64>, margin: u64) -> ChildCaps {
    ChildCaps { oom_adj: CHILD_OOM_ADJ, as_bytes: vm.map(|v| v + margin) }
}

/// The size a child takes its cap from when its own cannot be read (Linux, /proc/self/statm unreadable):
/// 1 GiB, above any address space the UI has at a fork, so the child is still capped (not left without a
/// limit) and never starved by a guess too low.
pub const CHILD_VM_UNREAD: u64 = 1 << 30;

/// The size a child's cap is taken from: its own address space, or on Linux CHILD_VM_UNREAD when that
/// cannot be read (`read` is child_vm_bytes's answer). Elsewhere `read` as it is: None where nothing is
/// applied, and None in a build with the `linux-kernel` feature whose child cannot read its size, which then
/// goes without the address-space cap. A guess is no good there: an allocator may reserve gigabytes when a
/// program starts (PORTING.md), more than CHILD_VM_UNREAD, and a cap below what the child already holds would
/// starve it.
pub fn child_vm_base(read: Option<u64>) -> Option<u64> {
    if cfg!(target_os = "linux") {
        Some(read.unwrap_or(CHILD_VM_UNREAD))
    } else {
        read
    }
}

/// This process's address space in bytes (the first number of /proc/self/statm), a Linux kernel's only.
pub fn child_vm_bytes() -> Option<u64> {
    #[cfg(any(target_os = "linux", feature = "linux-kernel"))]
    {
        let statm = std::fs::read("/proc/self/statm").ok()?;
        let digits: Vec<u8> = statm.iter().skip_while(|c| c.is_ascii_whitespace()).take_while(|c| c.is_ascii_digit()).copied().collect();
        let pages = std::str::from_utf8(&digits).ok()?.parse::<u64>().ok()?;
        // SAFETY: sysconf only reads a configuration value.
        let psz = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if psz <= 0 {
            return None;
        }
        Some(pages * psz as u64)
    }
    #[cfg(not(any(target_os = "linux", feature = "linux-kernel")))]
    {
        None
    }
}

/// Puts the caps on this process (in a child, right after the fork): best effort, each by itself, and
/// the soft limit only, never above the hard one nor over a lower one already set. Returns what took.
pub fn child_caps_apply(margin: u64) -> ChildCaps {
    // (no child keeps a copy of the link's keys: link.rs)
    crate::link::wipe_in_child(crate::link::Keep::Nothing);
    #[cfg(feature = "sim")]
    let read = if std::env::var_os("GRIMOIRE_CAPS_NO_STATM").is_some() { None } else { child_vm_bytes() };
    #[cfg(not(feature = "sim"))]
    let read = child_vm_bytes();
    let plan = child_caps_plan(child_vm_base(read), margin);
    #[allow(unused_mut)] // (only a Linux kernel takes any)
    let mut took = ChildCaps { oom_adj: 0, as_bytes: None };
    #[cfg(any(target_os = "linux", feature = "linux-kernel"))]
    {
        if std::fs::write("/proc/self/oom_score_adj", plan.oom_adj.to_string()).is_ok() {
            took.oom_adj = plan.oom_adj;
        }
        if let Some(cap) = plan.as_bytes {
            let mut was = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
            // SAFETY: getrlimit writes one rlimit into was, which we own.
            if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut was) } == 0 {
                let cap = cap as libc::rlim_t;
                let lower = was.rlim_cur != libc::RLIM_INFINITY && was.rlim_cur <= cap;
                let over = was.rlim_max != libc::RLIM_INFINITY && cap > was.rlim_max;
                if lower {
                    took.as_bytes = Some(was.rlim_cur as u64); // as low already
                } else if !over {
                    let r = libc::rlimit { rlim_cur: cap, rlim_max: was.rlim_max };
                    // SAFETY: setrlimit reads one rlimit from r.
                    if unsafe { libc::setrlimit(libc::RLIMIT_AS, &r) } == 0 {
                        took.as_bytes = Some(cap as u64);
                    }
                }
            }
        }
    }
    #[cfg(not(any(target_os = "linux", feature = "linux-kernel")))]
    {
        let _ = plan;
    }
    #[cfg(feature = "sim")]
    child_caps_probe(&took);
    took
}

/// Tests (the simulator's build): a child says what it took, one line, to the file named by
/// GRIMOIRE_CAPS_PROBE, for the test that waits for it to read.
#[cfg(feature = "sim")]
fn child_caps_probe(took: &ChildCaps) {
    use std::io::Write;
    let Some(path) = std::env::var_os("GRIMOIRE_CAPS_PROBE") else { return };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "oom={} as={}", took.oom_adj, took.as_bytes.map_or(-1, |v| v as i64));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every child's processor budget is at least each worker's own limit (a worker sets its soft limit and five
    // seconds more hard, and a hard limit is never raised), and long enough that no real job is ended by it.
    #[test]
    fn every_childs_cpu_budget_holds_each_workers_own() {
        use crate::sandbox::s1::*;
        let workers = SLICE_CPU_SECS.max(PICTURE_CPU_SECS).max(FONT_CPU_SECS);
        let kinds = [
            BgKind::MirrorPdf, BgKind::CompactPages, BgKind::Template, BgKind::ImportFolder, BgKind::GraphLayout, BgKind::PagePreviews,
            BgKind::GraphLayoutAll, BgKind::PdfImport, BgKind::FontCheck, BgKind::FilePreviews, BgKind::CopyFile, BgKind::PageTemplate,
            BgKind::PackagePictures, BgKind::EmptyTrash, BgKind::InkLedger, BgKind::ReadInk, BgKind::ReadSelection,
        ];
        for k in kinds {
            assert!(child_cpu_budget(k) >= workers && child_cpu_budget(k) >= 600, "{k:?}");
        }
        assert!(SHARE_CHILD_CPU >= workers);
    }
}
