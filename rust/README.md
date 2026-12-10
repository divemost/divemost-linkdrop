# Rust port (0.24.0-dev)

This is the experimental branch, not a release. The root WinForms implementation remains the behavioral reference. The first core crate implements bounded mixed-site URL parsing, YouTube eligibility boundaries, deduplication and sequential queue accounting. It does not execute downloads or read browser credentials yet.

Run `cargo test --manifest-path rust/linkdrop-core/Cargo.toml`.

Next milestones: port typed media arguments, process lifecycle and cancellation, bounded telemetry and private opt-in authentication; implement per-user single-instance activation and dependency discovery/installation on each OS; recreate the approved interface in Iced using DESIGN.md; implement secure update verification and packaging. Commit the resolved Cargo.lock and audit licenses before distributing an application. Do not publish the port until behavior and visual parity have been tested on Windows, macOS and Linux.
