use super::looks_final_media;
use std::path::Path;

#[test]
fn finished_media_is_accepted() {
    assert!(looks_final_media(Path::new("/tmp/Song [abc].mp4")));
    assert!(looks_final_media(Path::new("/tmp/Talk [abc].mkv")));
    assert!(looks_final_media(Path::new("/tmp/Album [abc].flac")));
}

#[test]
fn temporary_and_stream_files_are_rejected() {
    assert!(!looks_final_media(Path::new("/tmp/Song [abc].mp4.part")));
    assert!(!looks_final_media(Path::new("/tmp/Song [abc].f137.mp4")));
    assert!(!looks_final_media(Path::new("/tmp/Song [abc].f251.webm")));
    assert!(!looks_final_media(Path::new("/tmp/Song [abc].ytdl")));
}
