# Linkdrop Rust — 0.25.0-alpha.1

Experimental Rust/Iced port, initially targeting Windows x64 only. The WinForms 0.24.0 prerelease remains the reference. The Rust executable is a separate preview and does not migrate or overwrite the Windows settings.

## Build
Install stable Rust with MSVC build tools. From the repository root:
- cargo test --manifest-path rust/linkdrop-core/Cargo.toml
- cargo build --release --manifest-path rust/linkdrop-desktop/Cargo.toml
- Run rust/linkdrop-desktop/target/release/Linkdrop.exe.

## Implemented in source
HTTP(S) URL validation and sequential batches, typed video/audio options, yt-dlp process execution, cancellation, bounded event/log queues, anonymous-first direct YouTube sign-in retries, temporary cookie preparation, Windows dependency discovery and WinGet install/update, live package status, settings persistence and instance locking. Iced UI uses the existing logo, theme colours, compact progress/action row, General settings description/control rows, sign-in and advanced pages, and dependency notifications.

## Release gates / known limitations
- Windows compilation, regression tests and live GUI/download/setup tests are required before advertising parity.
- Settings and notifications currently use in-window pages, not separate native dialogs. System theme sampled at startup. Single-instance guard prevents another Rust instance but does not activate the first or coordinate with WinForms.
- Dependency updates use WinGet on Windows; other OS installers are not implemented. Progress depends on available output. No automatic application replacement or signed update verification yet; the app opens GitHub releases.
- Process-tree termination is best effort, not a Windows Job Object. Validate cancellation, inherited pipes and credential cleanup before distribution.
- Firefox/LibreWolf profile selection is manual. No automated profile discovery. No cookie data is persisted by settings.
- No code signing or resolved dependency license audit yet; do not treat as production-ready. Only ship Windows x64 as a clearly marked alpha after build/tests and review. Linux/macOS distribution remains future work.
