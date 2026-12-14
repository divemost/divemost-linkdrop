// SPDX-License-Identifier: GPL-3.0-or-later
//! Native fixture: the test executable can act as a parent or grandchild.
//! No external command interpreters or real user files.
use linkdrop_core::engine::run_process;
use std::{
    io::{self, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    #[cfg(windows)]
    if args.get(1).is_some_and(|s| s == "fixture-hidden-startup") {
        use windows_sys::Win32::System::Threading::{
            GetStartupInfoW, STARTF_USESHOWWINDOW, STARTUPINFOW,
        };
        let mut info: STARTUPINFOW = unsafe { std::mem::zeroed() };
        unsafe { GetStartupInfoW(&mut info) };
        assert_ne!(info.dwFlags & STARTF_USESHOWWINDOW, 0);
        assert_eq!(info.wShowWindow, 0);
        let window = unsafe { windows_sys::Win32::System::Console::GetConsoleWindow() };
        assert!(
            window.is_null()
                || unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(window) }
                    == 0,
            "The console window is visible"
        );
        println!("hidden-startup-verified");
        return;
    }
    if args.get(1).is_some_and(|s| s == "fixture-grandchild") {
        thread::sleep(Duration::from_secs(8));
        std::fs::write(PathBuf::from(&args[2]), b"survived").unwrap();
        return;
    }
    if args.get(1).is_some_and(|s| s == "fixture-parent") {
        // The exit fixture deliberately leaves its grandchild running so
        // run_process must clean up the process tree after the parent exits.
        #[allow(clippy::zombie_processes)]
        let mut child = Command::new(std::env::current_exe().unwrap())
            .arg("fixture-grandchild")
            .arg(&args[2])
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        println!("fixture-started");
        io::stdout().flush().unwrap();
        if args.get(3).is_some_and(|s| s == "wait") {
            let _ = child.wait();
        }
        return;
    }
    let exe = std::env::current_exe().unwrap();
    #[cfg(windows)]
    {
        let args = ["fixture-hidden-startup".into()];
        let result = run_process(
            &exe,
            &args,
            &AtomicBool::new(false),
            Some(Duration::from_secs(5)),
            |_| {},
        )
        .unwrap();
        assert!(
            result.success
                && result
                    .captured
                    .iter()
                    .any(|line| line == "hidden-startup-verified")
        );
        let result = linkdrop_core::engine::run_package_process(&exe, &args, |_| {}).unwrap();
        assert!(
            result.success
                && result
                    .captured
                    .iter()
                    .any(|line| line == "hidden-startup-verified")
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("survived");
    let arguments = |wait: bool| {
        vec![
            "fixture-parent".into(),
            marker.to_string_lossy().into_owned(),
            if wait { "wait" } else { "exit" }.into(),
        ]
    };
    let cancel = AtomicBool::new(false);
    let began = Instant::now();
    let result = run_process(
        &exe,
        &arguments(true),
        &cancel,
        Some(Duration::from_secs(5)),
        |line| {
            if line == "fixture-started" {
                cancel.store(true, Ordering::Release);
            }
        },
    )
    .unwrap();
    assert!(
        result.cancelled && !result.success && result.verified,
        "Cancellation was not verified: {result:?}"
    );
    assert!(began.elapsed() < Duration::from_secs(7));
    thread::sleep(Duration::from_secs(8));
    assert!(!marker.exists(), "Grandchild outlived cancellation");
    // Root exits, but a grandchild retains its stdout/stderr. A bounded
    // operation must terminate the tree rather than report success.
    let result = run_process(
        &exe,
        &arguments(false),
        &AtomicBool::new(false),
        Some(Duration::from_secs(5)),
        |_| {},
    )
    .unwrap();
    assert!(!result.success, "Parent-only success is incorrect");
    thread::sleep(Duration::from_secs(8));
    assert!(
        !marker.exists(),
        "Grandchild outlived the parent exit and drain deadline"
    );
    println!("Native process-tree containment tests passed.");
}
