# Iced renderer local patch

This MIT-licensed copy of iced_renderer 0.14.0 is a temporary software-only dependency patch, not a replacement GUI framework.

- Exact upstream source revision: 3997291f318a8bc06fa522f5579836fb3feb94df (renderer/).
- Original crate archive SHA-256: 250cc0802408e8c077986ec56c7d07c65f423ee658a4b9fd795a1f2aae5dac05.
- Candidate: run 48855174857, artifact 16560092430, ZIP SHA-256 2ab556310d9f517aeb6a6ede84d8151696e110bbb0534a72a5431a0e2fad209b.
- Candidate Cargo.lock SHA-256: 88e059c99a17631906fe713cae3082ce0e94a141741fcaea855c502e3eef7da0.
- The normalized manifest drops the optional iced_wgpu dependency and its feature references. src/lib.rs adds a compile-time GPU activation rejection. The original software implementation is unchanged. The standalone upstream lockfile is omitted.
- LICENSE is copied from the exact upstream revision; preserve it in source distributions and include it in distributed binary notices.
- On every Iced update, review upstream security fixes, re-evaluate whether this patch is still necessary, and prefer returning to a supported unmodified release. Do not copy this patch to a newer version without reviewing the upstream diff.
- All four native build/test jobs passed for the candidate. Strict cargo audit reports only RUSTSEC-2026-0192 (ttf-parser unmaintained). No audit exception has been added. Real GUI and Linux theme tests remain outstanding.
