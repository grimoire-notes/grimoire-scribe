// test_pair.c: invitations, browser sessions, the lockout, the wait after a wrong code, the address a session is
// bound to, Share's kept browsers and the Cookie header (issue #422).
// (the C's index loops, kept: rust/src/lib.rs says why)
#![allow(clippy::needless_range_loop)]
mod testlib;
use grimoire::prelude::*;
use testlib::*;

/// The addresses the tests' browsers come from (host order): 192.168.0.10, .11, ...
const A: u32 = 0xc0a8_000a;
const B: u32 = 0xc0a8_000b;

fn cookie(tok: &str) -> String {
    format!("{}={}", PAIR_COOKIE_NAME, tok)
}

fn share_cookie(tok: &str) -> String {
    format!("{}={}", PAIR_SHARE_COOKIE_NAME, tok)
}

/// pair_redeem from address A at `now`, wall time 1000.
fn redeem(credential: &str, want: u32, now: i64, tok: &mut String) -> i32 {
    pair_redeem(credential, want, A, now, 1000, tok)
}

fn invitation_is_single_use_and_scoped() {
    pair_reset();
    check!(pair_code().is_empty() && pair_qr_token().is_empty());
    check!(pair_begin(PAIR_LIVE, 100) == 0);
    check!(pair_scopes() == PAIR_LIVE);
    check!(pair_code().len() == 6 && pair_code().bytes().all(|b| b.is_ascii_digit()));
    check!(pair_qr_token().len() == PAIR_TOKEN_LEN);
    let code = pair_code();
    let qr = pair_qr_token();
    let mut tok = String::new();
    // an invitation for Live view pairs nothing else
    check!(redeem(&code, PAIR_SEND, 101, &mut tok) == PAIR_WRONG && tok.is_empty());
    check!(redeem(&code, PAIR_LIVE, 104, &mut tok) == PAIR_OK);
    check!(tok.len() == PAIR_TOKEN_LEN && tok != qr);
    let hdr = cookie(&tok);
    check!(pair_session(&hdr, A, 1000) == PAIR_LIVE);
    check!(pair_cookie_scopes(&hdr) == PAIR_LIVE);
    check!(pair_code().is_empty() && pair_qr_token().is_empty() && pair_scopes() == 0);
    check!(redeem(&code, PAIR_LIVE, 200, &mut tok) == PAIR_WRONG && tok.is_empty());
    check!(pair_redeem(&qr, PAIR_LIVE, B, 200, 1000, &mut tok) == PAIR_WRONG && tok.is_empty());
    // Share's invitation: its QR token pairs a browser, kept under Share's own cookie
    check!(pair_begin(PAIR_SEND, 300) == 0);
    let qr = pair_qr_token();
    check!(pair_redeem(&qr, PAIR_SEND, B, 301, 1000, &mut tok) == PAIR_OK);
    check!(pair_session(&hdr, A, 1000) == PAIR_LIVE); // starting another invitation keeps sessions
    let share = share_cookie(&tok);
    check!(pair_session(&share, B, 1000) == PAIR_SEND);
    // Live view's cookie name with Share's token is nothing, and the other way round
    check!(pair_session(&cookie(&tok), B, 1000) == 0);
    pair_forget(PAIR_LIVE);
    check!(pair_session(&hdr, A, 1000) == 0);
    check!(pair_session(&share, B, 1000) == PAIR_SEND);
    pair_reset();
    check!(pair_session(&share, B, 1000) == 0);
}

fn expiry_clock_and_invalid_input() {
    pair_reset();
    let mut tok = String::new();
    check!(pair_begin(0, 0) != 0 && pair_code().is_empty());
    check!(pair_begin(4, 0) != 0 && pair_code().is_empty());
    check!(pair_begin(PAIR_LIVE, -1) != 0);
    check!(pair_begin(PAIR_LIVE, i64::MAX) != 0);
    check!(pair_begin(PAIR_LIVE, 1000) == 0);
    let code = pair_code();
    // before it was made, after it ran out (PAIR_LIFETIME_S), at the end of time: each from an address of its own
    check!(pair_redeem(&code, PAIR_LIVE, 1, 999, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    check!(pair_redeem(&code, PAIR_LIVE, 2, 1000 + PAIR_LIFETIME_S, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    check!(pair_redeem(&code, PAIR_LIVE, 3, i64::MAX, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    check!(pair_begin(PAIR_LIVE, 1400) == 0);
    let code = pair_code();
    check!(pair_redeem(&code, PAIR_LIVE, 4, 1400 + PAIR_LIFETIME_S - 1, 0, &mut tok) == PAIR_OK);
    // (The C also passes NULL as the credential and as the token: Rust has no NULL string, so the
    // missing credential is the empty one, and there is no missing token to refuse.)
    check!(pair_redeem("", PAIR_LIVE, 5, 1699, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    // a scope that is not one
    check!(pair_begin(PAIR_LIVE | PAIR_SEND, 1800) == 0);
    check!(pair_redeem(&pair_code(), PAIR_LIVE | PAIR_SEND, 6, 1801, 0, &mut tok) == PAIR_WRONG);
    check!(pair_redeem(&pair_code(), 0, 7, 1801, 0, &mut tok) == PAIR_WRONG);
}

fn five_misses_rotate_and_lock_the_code_not_the_qr_code() {
    pair_reset();
    check!(pair_begin(PAIR_LIVE, 100) == 0);
    let mut tok = String::new();
    let mut code = pair_code();
    let qr = pair_qr_token();
    // five wrong codes from five addresses (each address waits after its own: a_wrong_code_costs_time)
    for i in 0..4 {
        check!(pair_redeem("bad", PAIR_LIVE, 10 + i as u32, 101 + i, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    }
    check!(pair_redeem("bad", PAIR_LIVE, 14, 105, 0, &mut tok) == PAIR_LOCKED && tok.is_empty());
    check!(code != pair_code() && qr != pair_qr_token());
    check!(pair_redeem(&pair_code(), PAIR_LIVE, 15, 134, 0, &mut tok) == PAIR_LOCKED && tok.is_empty());
    // A refresh of the pairing card must not bypass the lockout.
    code = pair_code();
    check!(pair_begin(PAIR_LIVE, 110) == 0);
    check!(pair_redeem(&pair_code(), PAIR_LIVE, 16, 134, 0, &mut tok) == PAIR_LOCKED && tok.is_empty());
    // the old code and token are no longer the invitation's
    check!(pair_redeem(&code, PAIR_LIVE, 17, 135, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    check!(pair_redeem(&qr, PAIR_LIVE, 18, 135, 0, &mut tok) == PAIR_WRONG && tok.is_empty());
    let fresh = pair_code();
    check!(pair_redeem(&fresh, PAIR_LIVE, 19, 135, 0, &mut tok) == PAIR_OK);
    check!(pair_session(&cookie(&tok), 19, 0) == PAIR_LIVE);
    // while the code is locked, the QR code's 128-bit token still pairs
    check!(pair_begin(PAIR_LIVE, 200) == 0);
    for i in 0..5 {
        pair_redeem("bad", PAIR_LIVE, 30 + i as u32, 201, 0, &mut tok);
    }
    check!(pair_redeem(&pair_code(), PAIR_LIVE, 40, 202, 0, &mut tok) == PAIR_LOCKED);
    check!(pair_redeem(&pair_qr_token(), PAIR_LIVE, 41, 202, 0, &mut tok) == PAIR_OK);
}

fn a_wrong_code_costs_time() {
    pair_reset();
    check!(pair_begin(PAIR_SEND, 100) == 0);
    let mut tok = String::new();
    check!(redeem("123", PAIR_SEND, 100, &mut tok) == PAIR_WRONG);
    check!(pair_wait_s(A, 100) == 2);
    // nothing from A is looked at while it waits: the right code too
    check!(redeem(&pair_code(), PAIR_SEND, 101, &mut tok) == PAIR_WAIT && tok.is_empty());
    check!(pair_wait_s(B, 101) == 0);
    // each wrong one doubles the wait, up to PAIR_WAIT_MAX_S
    let mut t = 102;
    let mut last = 2;
    for _ in 0..8 {
        let wait = pair_wait_s(A, t);
        t += wait;
        check!(redeem("123", PAIR_SEND, t, &mut tok) == PAIR_WRONG || pair_scopes() == PAIR_SEND);
        let now = pair_wait_s(A, t);
        check!(now >= last.min(PAIR_WAIT_MAX_S) && now <= PAIR_WAIT_MAX_S);
        last = now;
    }
    check!(last == PAIR_WAIT_MAX_S);
    // the code (a new one: five wrong ones locked the last) pairs once the wait is over, and forgets the wait
    check!(pair_begin(PAIR_SEND, t) == 0);
    t += pair_wait_s(A, t).max(PAIR_LOCK_S);
    check!(pair_begin(PAIR_SEND, t) == 0);
    check!(redeem(&pair_code(), PAIR_SEND, t, &mut tok) == PAIR_OK);
    check!(pair_wait_s(A, t) == 0);
}

fn a_session_counts_only_from_its_own_address() {
    pair_reset();
    let mut tok = String::new();
    check!(pair_begin(PAIR_LIVE, 0) == 0);
    check!(redeem(&pair_code(), PAIR_LIVE, 1, &mut tok) == PAIR_OK);
    let live = cookie(&tok);
    check!(pair_begin(PAIR_SEND, 2) == 0);
    check!(redeem(&pair_code(), PAIR_SEND, 3, &mut tok) == PAIR_OK);
    let share = share_cookie(&tok);
    check!(pair_session(&live, A, 1000) == PAIR_LIVE && pair_session(&share, A, 1000) == PAIR_SEND);
    // the same cookies from another computer on the network are no session
    check!(pair_session(&live, B, 1000) == 0 && pair_session(&share, B, 1000) == 0);
    check!(pair_session(&format!("{live}; {share}"), A, 1000) == (PAIR_LIVE | PAIR_SEND));
    check!(pair_session(&format!("{live}; {share}"), B, 1000) == 0);
    // (Live view's keys look a session up again from any address: it was admitted from its own at the request)
    check!(pair_cookie_scopes(&live) == PAIR_LIVE);
}

fn cookies_are_exact_and_unambiguous() {
    pair_reset();
    check!(pair_begin(PAIR_LIVE, 0) == 0);
    let mut tok = String::new();
    let code = pair_code();
    check!(redeem(&code, PAIR_LIVE, 1, &mut tok) == PAIR_OK);
    let hdr = cookie(&tok);
    let scopes = |c: &str| pair_session(c, A, 1000);
    check!(scopes(&hdr) == PAIR_LIVE);
    let mut input = format!("other=a;\t{}; another=b", hdr);
    check!(scopes(&input) == PAIR_LIVE);
    input = format!("{}  ;", hdr);
    check!(scopes(&input) == PAIR_LIVE);
    input = format!("{}; {}", hdr, hdr);
    check!(scopes(&input) == 0);
    input = format!("{}; {}=bad", hdr, PAIR_COOKIE_NAME);
    check!(scopes(&input) == 0);
    input = format!("x{}", hdr);
    check!(scopes(&input) == 0);
    input = format!("{}x", hdr);
    check!(scopes(&input) == 0);
    input = format!("{}\r\nX-Extra: bad", hdr);
    check!(scopes(&input) == 0);
    // (The C also asks with NULL: Rust has no NULL string.)
    check!(scopes("") == 0);
    // A mismatch at every position must refuse authentication.
    for i in 0..PAIR_TOKEN_LEN {
        let mut changed = tok.clone().into_bytes();
        changed[i] = if changed[i] == b'0' { b'1' } else { b'0' };
        input = cookie(&String::from_utf8(changed).unwrap());
        check!(scopes(&input) == 0);
    }
    let large = "x".repeat(4199);
    check!(scopes(&large) == 0);
    check!(pair_cookie_header(&tok, &mut input, 512) == 0);
    check!(input.contains("HttpOnly") && input.contains("SameSite=Strict") && input.contains("Path=/"));
    check!(!input.contains("Max-Age")); // (Live view's goes with the browser)
    check!(pair_cookie_header(&tok, &mut input, 10) != 0 && input.is_empty());
    check!(pair_cookie_header("bad", &mut input, 512) != 0 && input.is_empty());
    check!(pair_share_cookie_header(&tok, &mut input, 512) == 0);
    check!(input.starts_with("grimoire_share=") && input.contains("HttpOnly") && input.contains("SameSite=Strict"));
    check!(input.contains("Max-Age="));
    check!(pair_share_cookie_header("x\r\nSet-Cookie: a=b", &mut input, 512) != 0 && input.is_empty());
    pair_forget(PAIR_SEND);
    check!(scopes(&hdr) == PAIR_LIVE);
    pair_forget(PAIR_LIVE);
    check!(scopes(&hdr) == 0);
}

fn session_limit_and_revocation() {
    pair_reset();
    let mut saved = vec![String::new(); PAIR_SESSIONS + 1];
    for i in 0..=PAIR_SESSIONS {
        check!(pair_begin(PAIR_LIVE, i as i64 * 2) == 0);
        let code = pair_code();
        check!(redeem(&code, PAIR_LIVE, i as i64 * 2 + 1, &mut saved[i]) == PAIR_OK);
    }
    let mut hdr = cookie(&saved[0]);
    check!(pair_session(&hdr, A, 0) == 0);
    for i in 1..=PAIR_SESSIONS {
        hdr = cookie(&saved[i]);
        check!(pair_session(&hdr, A, 0) == PAIR_LIVE);
    }
    check!(pair_begin(PAIR_LIVE, 20) == 0);
    pair_forget(PAIR_LIVE);
    check!(pair_code().is_empty() && pair_qr_token().is_empty());
    check!(pair_session(&hdr, A, 0) == 0);
}

fn share_browsers_are_kept_retired_and_forgotten() {
    pair_reset();
    let mut toks = vec![String::new(); PAIR_BROWSERS + 1];
    // nine browsers pair, each from its own address, a day apart: the ninth replaces the one unused longest
    for i in 0..=PAIR_BROWSERS {
        check!(pair_begin(PAIR_SEND, i as i64 * 10) == 0);
        let wall = 1_000_000 + i as i64 * 86400;
        check!(pair_redeem(&pair_code(), PAIR_SEND, 100 + i as u32, i as i64 * 10 + 1, wall, &mut toks[i]) == PAIR_OK);
    }
    let now = 1_000_000 + PAIR_BROWSERS as i64 * 86400;
    check!(pair_browsers().len() == PAIR_BROWSERS);
    check!(pair_session(&share_cookie(&toks[0]), 100, now) == 0);
    for i in 1..=PAIR_BROWSERS {
        check!(pair_session(&share_cookie(&toks[i]), 100 + i as u32, now) == PAIR_SEND);
    }
    check!(pair_browsers_dirty());
    // written and read back: the same browsers, by a digest of each cookie (never the cookie)
    let text = pair_browsers_text();
    check!(!pair_browsers_dirty());
    for t in &toks {
        check!(!text.contains(t.as_str()));
    }
    check!(text.lines().filter(|l| l.starts_with("browser ")).count() == PAIR_BROWSERS);
    pair_reset();
    pair_browsers_parse(&text, now);
    check!(pair_browsers().len() == PAIR_BROWSERS);
    check!(pair_session(&share_cookie(&toks[3]), 103, now) == PAIR_SEND);
    check!(pair_browsers().iter().any(|b| b.peer == 103 && b.paired == 1_000_000 + 3 * 86400));
    // a browser unused for PAIR_BROWSER_IDLE_S must pair again; on reading the file it is left out
    let later = now + 10 * 86400;
    check!(pair_session(&share_cookie(&toks[3]), 103, later) == PAIR_SEND); // (seen again: its time moves on)
    let late = now + PAIR_BROWSER_IDLE_S + 1;
    check!(pair_session(&share_cookie(&toks[1]), 101, late) == 0);
    check!(pair_session(&share_cookie(&toks[3]), 103, late) == PAIR_SEND);
    let kept = pair_browsers_text();
    pair_browsers_parse(&kept, late);
    check!(pair_browsers().len() == 1 && pair_browsers()[0].peer == 103);
    // lines that are not a browser are left out, and so is a second line of the same browser
    let mut odd = String::from("browser zz 1.2.3.4 1 1\nbrowser\nnonsense line\n");
    odd.push_str(&text);
    odd.push_str(&text);
    pair_browsers_parse(&odd, now);
    check!(pair_browsers().len() == PAIR_BROWSERS);
    // Forget: every browser must pair again
    pair_forget(PAIR_SEND);
    check!(pair_browsers().is_empty() && pair_browsers_dirty());
    check!(pair_session(&share_cookie(&toks[4]), 104, now) == 0);
    check!(!pair_browsers_text().contains("browser "));
}

#[test]
fn test_pair() {
    run!(invitation_is_single_use_and_scoped);
    run!(expiry_clock_and_invalid_input);
    run!(five_misses_rotate_and_lock_the_code_not_the_qr_code);
    run!(a_wrong_code_costs_time);
    run!(a_session_counts_only_from_its_own_address);
    run!(cookies_are_exact_and_unambiguous);
    run!(session_limit_and_revocation);
    run!(share_browsers_are_kept_retired_and_forgotten);
    done();
}
