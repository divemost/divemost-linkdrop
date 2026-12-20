// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(unix)]
use linkdrop_core::engine::run_process;
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

fn shell(script: &str) -> Vec<String> {
    vec!["-c".into(), script.into()]
}

#[test]
fn normal_exit_is_verified_after_group_cleanup() {
    let result = run_process(
        Path::new("/bin/sh"),
        &shell("printf 'ready\\n'"),
        &AtomicBool::new(false),
        Some(Duration::from_secs(5)),
        |_| {},
    )
    .unwrap();
    assert!(
        result.verified && result.success && !result.cancelled,
        "Normal child exit failed: {result:?}"
    );
    assert!(result.captured.iter().any(|s| s == "ready"));
}
#[test]
fn real_process_drains_both_pipes_and_preserves_failure() {
    let result = run_process(
        Path::new("/bin/sh"),
        &shell("printf 'standard output\\n'; printf 'standard error\\n' >&2; exit 7"),
        &AtomicBool::new(false),
        Some(Duration::from_secs(5)),
        |_| {},
    )
    .unwrap();
    assert!(result.verified);
    assert!(!result.success);
    assert!(result.captured.iter().any(|s| s == "standard output"));
    assert!(result.captured.iter().any(|s| s == "standard error"));
}

#[test]
fn unix_cancellation_stops_descendants() {
    let fixture = tempfile::tempdir().unwrap();
    let marker = fixture.path().join("child-survived");
    let args = vec![
        "-c".into(),
        "(sleep 2; printf leaked > \"$1\") & printf 'started\\n'; wait".into(),
        "fixture".into(),
        marker.to_string_lossy().into_owned(),
    ];
    let cancel = AtomicBool::new(false);
    let start = Instant::now();
    let result = run_process(
        Path::new("/bin/sh"),
        &args,
        &cancel,
        Some(Duration::from_secs(6)),
        |line| {
            if line == "started" {
                cancel.store(true, Ordering::Release);
            }
        },
    )
    .unwrap();
    assert!(result.cancelled && result.verified && !result.success);
    assert!(start.elapsed() < Duration::from_secs(2));
    std::thread::sleep(Duration::from_millis(2200));
    assert!(!marker.exists(), "descendant survived cancellation");
}

#[test]
fn real_process_timeout_is_not_reported_as_success() {
    let result = run_process(
        Path::new("/bin/sh"),
        &shell("sleep 10"),
        &AtomicBool::new(false),
        Some(Duration::from_millis(200)),
        |_| {},
    )
    .unwrap();
    assert!(result.verified && !result.success && !result.cancelled);
}
