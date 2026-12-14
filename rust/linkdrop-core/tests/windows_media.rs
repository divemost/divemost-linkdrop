// SPDX-License-Identifier: GPL-3.0-or-later
//! Opt-in Windows integration test with real media tools and loopback fixtures.
#![cfg(windows)]
use linkdrop_core::{
    engine::{self, Content, Event, Format, Media, Purpose, Request, Tools},
    Batch,
};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc},
};

#[test]
#[ignore = "requires local media fixture and installed yt-dlp/FFmpeg; run by Windows preview CI"]
fn real_windows_media_pipeline() {
    let path = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let url = std::env::var("LINKDROP_TEST_URL").unwrap();
    let target = path("LINKDROP_TEST_OUTPUT");
    for media in [
        Media::default(),
        Media {
            content: Content::AudioOnly,
            format: Format::Mp3,
            ..Media::default()
        },
    ] {
        let request = Request {
            batch: Batch::from_input(&url).unwrap(),
            target: target.clone(),
            media,
            tools: Tools {
                ytdlp: path("LINKDROP_TEST_YTDLP"),
                ffmpeg: path("LINKDROP_TEST_FFMPEG"),
                runtime: None,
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
                    assert!(ok, "Windows download failed: {message}");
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
    for extension in ["mp4", "mp3"] {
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
