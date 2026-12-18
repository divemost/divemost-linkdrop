// SPDX-License-Identifier: GPL-3.0-or-later
//! Live check against GitHub. Run with: cargo test -p linkdrop-core --test release_check_live -- --ignored
use linkdrop_core::release_check::check;

#[test]
#[ignore = "contacts api.github.com"]
fn finds_beta_1_from_an_older_beta() {
    let found = check("0.25.0-beta.0")
        .expect("GitHub reachable")
        .expect("a newer release");
    assert!(found.version.starts_with("0.25.0-beta."), "{found:?}");
    assert!(found
        .url
        .starts_with("https://github.com/divemost/divemost-linkdrop/releases/tag/v"));
    // Nothing is newer than a far-future version.
    assert_eq!(check("9.0.0").expect("GitHub reachable"), None);
}
