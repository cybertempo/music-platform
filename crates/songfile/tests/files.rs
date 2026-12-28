//! Real files: the audio must come through every step bit for bit.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{Accessor, ItemKey, TagExt};
use music_songfile::*;

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn all_tags() -> Tags {
    // Bigger than one Ogg page (64 KB), as real covers are.
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xe0];
    jpeg.extend((0..300_000u32).map(|i| (i % 251) as u8));
    Tags {
        info: Some(InfoTags {
            title: "മലരേ".into(),
            artist: "Vijay Yesudas".into(),
            album: Some("Premam".into()),
            year: Some(2015),
            track_number: Some(3),
        }),
        cover: Cover::new(jpeg),
        lyrics: Some("[00:01.00] one\n[00:02.00] two".into()),
        credits: Some(CreditTags {
            composers: vec!["Rajesh Murugesan".into()],
            lyricists: vec!["Shabareesh Varma".into()],
            others: vec!["A (mixer)".into()],
            ..CreditTags::default()
        }),
    }
}

fn check_tags(path: &Path) {
    let f = lofty::read_from_path(path).unwrap();
    let t = f.primary_tag().unwrap();
    assert_eq!(t.title().unwrap(), "മലരേ");
    assert_eq!(t.artist().unwrap(), "Vijay Yesudas");
    assert_eq!(t.album().unwrap(), "Premam");
    assert_eq!(t.date().unwrap().year, 2015);
    assert_eq!(t.track(), Some(3));
    assert_eq!(t.get_string(ItemKey::Composer), Some("Rajesh Murugesan"));
    assert_eq!(t.get_string(ItemKey::Lyricist), Some("Shabareesh Varma"));
    assert!(
        t.get_string(ItemKey::Lyrics)
            .unwrap()
            .contains("[00:02.00]")
    );
    assert_eq!(t.pictures()[0].data().len(), 300_004);
}

#[test]
fn webm_becomes_opus_with_the_same_audio_and_takes_tags() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.opus");
    webm_to_opus(&data("tone.webm"), &out).unwrap();
    let before = audio_digest(&data("tone.webm")).unwrap();
    assert_eq!(audio_digest(&out).unwrap(), before);

    write_tags(&out, &all_tags()).unwrap();
    assert_eq!(audio_digest(&out).unwrap(), before);
    check_tags(&out);
    let length = lofty::read_from_path(&out).unwrap().properties().duration();
    assert!((3280..3340).contains(&length.as_millis()));
    // What was read back writes the same tags.
    let read = music_songfile::read_tags(&out).unwrap();
    assert_eq!(read.cover, all_tags().cover);
    assert_eq!(read.lyrics, all_tags().lyrics);
    let info = all_tags().info;
    write_tags(&out, &Tags { info, ..read }).unwrap();
    check_tags(&out);
    // Again, and then without anything: old tags don't stay behind.
    write_tags(&out, &all_tags()).unwrap();
    check_tags(&out);
    write_tags(&out, &Tags::default()).unwrap();
    let t = lofty::read_from_path(&out).unwrap();
    assert!(t.primary_tag().is_none_or(|t| t.is_empty()));
    assert_eq!(audio_digest(&out).unwrap(), before);
}

#[test]
fn m4a_takes_tags_and_keeps_its_audio() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.m4a");
    std::fs::copy(data("tone.m4a"), &out).unwrap();
    let before = audio_digest(&out).unwrap();
    write_tags(&out, &all_tags()).unwrap();
    assert_eq!(audio_digest(&out).unwrap(), before);
    check_tags(&out);
}

#[test]
fn other_files_are_refused_not_mangled() {
    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("x.webm");
    std::fs::write(&junk, vec![7u8; 5000]).unwrap();
    assert!(webm_to_opus(&junk, &dir.path().join("x.opus")).is_err());
    assert!(audio_digest(&junk).is_err());
    assert!(webm_to_opus(&data("tone.m4a"), &dir.path().join("y.opus")).is_err());
    assert!(Cover::new(b"<html>".to_vec()).is_none());
}

/// `KEEP=/tmp/out cargo test -p music-songfile -- --ignored` leaves tagged files to
/// check with another program.
#[test]
#[ignore = "writes files to look at"]
fn leave_files_to_inspect() {
    let dir = PathBuf::from(std::env::var("KEEP").unwrap());
    let opus = dir.join("a.opus");
    webm_to_opus(&data("tone.webm"), &opus).unwrap();
    write_tags(&opus, &all_tags()).unwrap();
    let m4a = dir.join("a.m4a");
    std::fs::copy(data("tone.m4a"), &m4a).unwrap();
    write_tags(&m4a, &all_tags()).unwrap();
}
