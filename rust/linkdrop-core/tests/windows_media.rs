// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in cross-platform integration test with real media tools and loopback fixtures.
use linkdrop_core::{
    engine::{self, Content, Event, Format, JsRuntime, Media, Purpose, Request, Tools},
    Batch,
};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc},
};

#[test]
#[ignore = "requires local media fixture and installed yt-dlp/FFmpeg; run rust/tests/windows_media_smoke.py"]
fn real_media_pipeline() {
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let url = std::env::var("LINKDROP_TEST_URL").unwrap();
    let dash = std::env::var("LINKDROP_TEST_DASH").unwrap();
    let target = path("LINKDROP_TEST_OUTPUT");
    // Listing formats should work with just yt-dlp and no output directory.
    let inspect = Request {
        batch: Batch::from_input(&dash).unwrap(),
        target: PathBuf::new(),
        media: Media::default(),
        tools: Tools {
            ytdlp: path("LINKDROP_TEST_YTDLP"),
            ffmpeg: None,
            runtime: None,
        },
        auth: None,
        alternative_clients: false,
        diagnostics: false,
        client: "default".into(),
        purpose: Purpose::Inspect,
    };
    let (tx, rx) = mpsc::sync_channel(1024);
    engine::run_batch(inspect, tx, Arc::new(AtomicBool::new(false)));
    let events: Vec<_> = rx.into_iter().collect();
    assert!(
        matches!(events.last(), Some(Event::Finished(_, true))),
        "{events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Log(line) if line.contains("640x360"))),
        "{events:?}"
    );
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 0);

    for (source, media, existing) in [
        (&url, Media::default(), false),
        (
            &url,
            Media {
                content: Content::AudioOnly,
                format: Format::Mp3,
                bitrate: Some(192),
                ..Media::default()
            },
            false,
        ),
        (
            &url,
            Media {
                format: Format::Mkv,
                ..Media::default()
            },
            false,
        ),
        (&url, Media::default(), true),
        (
            &dash,
            Media {
                resolution: Some(360),
                ..Media::default()
            },
            false,
        ),
    ] {
        let request = Request {
            batch: Batch::from_input(source).unwrap(),
            target: target.clone(),
            media,
            tools: Tools {
                ytdlp: path("LINKDROP_TEST_YTDLP"),
                ffmpeg: Some(path("LINKDROP_TEST_FFMPEG")),
                // An optional runtime may disappear after the startup scan.
                runtime: existing.then(|| JsRuntime::Deno(target.join("missing-deno"))),
            },
            auth: None,
            alternative_clients: false,
            diagnostics: false,
            client: "default".into(),
            purpose: Purpose::Download,
        };
        let (tx, rx) = mpsc::sync_channel(1024);
        let worker = std::thread::spawn(move || {
            engine::run_batch(request, tx, Arc::new(AtomicBool::new(false)));
        });
        let mut finished = false;
        let mut progress = false;
        for event in rx {
            match event {
                Event::Log(line) => println!("{line}"),
                Event::Progress(percent, detail) => {
                    assert!((0.0..=100.0).contains(&percent));
                    // e.g. "12.3 MB of 45.6 MB · 2.1 MB/s · about 30 s left"
                    progress |= detail.contains(" of ") && detail.contains('B');
                }
                Event::Finished(message, ok) => {
                    assert!(ok, "Download failed: {message}");
                    let expected = if existing {
                        "0 downloaded, 1 already existed"
                    } else {
                        "1 downloaded, 0 already existed"
                    };
                    assert!(message.starts_with(expected), "{message}");
                    finished = true;
                }
                _ => {}
            }
        }
        worker.join().unwrap();
        assert!(finished);
        assert!(existing || progress, "Missing download progress");
    }
    let names = std::fs::read_dir(&target)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    for (extension, count) in [("mp4", 2), ("mp3", 1), ("mkv", 1)] {
        assert_eq!(
            names
                .iter()
                .filter(|p| p.extension().is_some_and(|ext| ext == extension))
                .count(),
            count,
            "Unexpected number of completed {extension} files"
        );
    }
}
