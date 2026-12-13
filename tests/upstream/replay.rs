use forge_native::{
    netplay::{Event, read_wire, write_wire_payload},
    replay::{ReplayReader, ReplayRecorder},
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

struct TempFile(PathBuf);

impl TempFile {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "forge-replay-{}-{}.frp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::File::create_new(&path).unwrap();
        Self(path)
    }
    fn record(&self, frames: usize) {
        let mut recorder = ReplayRecorder::create(&self.0, "Alice vs Bob").unwrap();
        for _ in 0..frames {
            recorder.send(&Event::Heartbeat);
        }
        assert!(!recorder.has_failed());
        recorder.finish().unwrap();
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[test]
fn keepTheTitleAndEveryFrameInOrder() {
    let file = TempFile::new();
    file.record(3);
    let reader = ReplayReader::open(&file.0).unwrap();
    assert_eq!(reader.header.title, "Alice vs Bob".into());
    let mut last_time = -1;
    let mut count = 0;
    for frame in reader {
        assert!(frame.time_ms >= last_time);
        last_time = frame.time_ms;
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn decodeWithTheNetplayDecoderAsTheOriginalMessages() {
    let file = TempFile::new();
    file.record(2);
    let mut wire = Vec::new();
    for frame in ReplayReader::open(&file.0).unwrap() {
        write_wire_payload(&mut wire, &frame.payload).unwrap();
    }
    let mut input = wire.as_slice();
    for _ in 0..2 {
        assert_eq!(
            read_wire(&mut input, 16 * 1024 * 1024).unwrap(),
            Some(Event::Heartbeat)
        );
    }
    assert_eq!(read_wire(&mut input, 16 * 1024 * 1024).unwrap(), None);
}

#[test]
fn playUpToTheLastWholeFrameWhenTheFileIsCutShort() {
    let file = TempFile::new();
    file.record(3);
    let bytes = fs::read(&file.0).unwrap();
    fs::write(&file.0, &bytes[..bytes.len() - 3]).unwrap();
    assert_eq!(ReplayReader::open(&file.0).unwrap().count(), 2);
}

#[test]
fn refuseAFileThatIsNotAReplay() {
    let file = TempFile::new();
    fs::write(&file.0, b"definitely not a replay").unwrap();
    assert!(ReplayReader::open(&file.0).is_err());
}

#[test]
fn notWaitForAnswersBecauseNobodyIsListening() {
    let file = TempFile::new();
    let recorder = ReplayRecorder::create(&file.0, "title").unwrap();
    assert_eq!(recorder.send_and_wait(None), None);
    recorder.finish().unwrap();
    assert_eq!(ReplayReader::open(&file.0).unwrap().count(), 0);
}
