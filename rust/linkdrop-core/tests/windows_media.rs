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
    let target = path("LINKDROP_TEST_OUTPUT");
    for (index, media) in [
        Media::default(),
        Media {
            content: Content::AudioOnly,
            format: Format::Mp3,
            bitrate: Some(192),
            ..Media::default()
        },
        Media {
            format: Format::Mkv,
            ..Media::default()
        },
        Media::default(), // Repeat the MP4 to exercise existing-file detection.
    ]
    .into_iter()
    .enumerate()
    {
        let request = Request {
            batch: Batch::from_input(&url).unwrap(),
            target: target.clone(),
            media,
            tools: Tools {
                ytdlp: path("LINKDROP_TEST_YTDLP"),
                ffmpeg: path("LINKDROP_TEST_FFMPEG"),
                // An optional runtime may disappear after the startup scan.
                runtime: (index == 0).then(|| JsRuntime::Deno(target.join("missing-deno"))),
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
        for event in rx {
            match event {
                Event::Log(line) => println!("{line}"),
                Event::Finished(message, ok) => {
                    assert!(ok, "Download failed: {message}");
                    let expected = if index == 3 {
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
    }
    let names = std::fs::read_dir(&target)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect::<Vec<_>>();
    for extension in ["mp4", "mp3", "mkv"] {
        assert_eq!(
            names
                .iter()
                .filter(|p| p.extension().is_some_and(|ext| ext == extension))
                .count(),
            1,
            "Expected one completed {extension} file"
        );
    }
}
