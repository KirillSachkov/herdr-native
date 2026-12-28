//! Windows browser stand-in. Read the actual inherited handles after
//! CreateProcessW, including when both the app name and profile have spaces.
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::Path;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let value = |key: &str| args.iter().find_map(|s| s.strip_prefix(key)).unwrap();
    let (read, write) = value("--remote-debugging-io-pipes=")
        .split_once(',')
        .unwrap();
    assert!(args.iter().any(|s| s == "--remote-debugging-pipe"));
    assert!(
        !args
            .iter()
            .any(|s| s.starts_with("--remote-debugging-port"))
    );
    let dir = std::env::current_dir().unwrap().canonicalize().unwrap();
    let profile = Path::new(value("--user-data-dir=")).canonicalize().unwrap();
    assert_eq!(profile, dir.join("data"));
    assert_eq!(std::env::temp_dir().canonicalize().unwrap(), dir);
    // SAFETY: the parent grants the two ends of its anonymous pipes to
    // this child. Each handle is adopted exactly once.
    let (read, mut write) = unsafe {
        (
            File::from_raw_handle(read.parse::<usize>().unwrap() as RawHandle),
            File::from_raw_handle(write.parse::<usize>().unwrap() as RawHandle),
        )
    };
    let mut line = Vec::new();
    BufReader::new(read).read_until(0, &mut line).unwrap();
    assert!(line.ends_with(&[0]));
    write.write_all(&line).unwrap();
}
