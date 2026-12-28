//! Windows browser stand-in. Read the actual inherited handles after
//! CreateProcessW, including when both the app name and profile have spaces.
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{BorrowedHandle, RawHandle};
use std::path::Path;

fn pipe(fd: i32) -> File {
    unsafe extern "C" {
        fn _get_osfhandle(fd: i32) -> isize;
    }
    // SAFETY: the C runtime owns the descriptors inherited at startup. Keep
    // them open and give Rust a separate owner of each cloned handle.
    unsafe {
        let value = _get_osfhandle(fd);
        assert!(value > 0);
        let handle = BorrowedHandle::borrow_raw(value as RawHandle);
        File::from(handle.try_clone_to_owned().unwrap())
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let value = |key: &str| args.iter().find_map(|s| s.strip_prefix(key)).unwrap();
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
    let (read, mut write) = (pipe(3), pipe(4));
    let mut line = Vec::new();
    BufReader::new(read).read_until(0, &mut line).unwrap();
    assert!(line.ends_with(&[0]));
    write.write_all(&line).unwrap();
}
