//! Windows browser stand-in. Read the actual inherited handles after
//! CreateProcessW, including when both the app name and profile have spaces.
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::{BorrowedHandle, RawHandle};
use std::path::Path;

#[path = "../../../client/tests/support/console.rs"]
mod console;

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
    console::assert_hidden();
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
    for (name, leaf) in [("APPDATA", "Roaming"), ("LOCALAPPDATA", "Local")] {
        let home = std::env::var_os(name).unwrap();
        let path = Path::new(&home).canonicalize().unwrap();
        assert_eq!(path, dir.join("AppData").join(leaf));
        assert!(path.is_dir());
    }
    // A browser has to be able to resolve CSIDL_LOCAL_APPDATA in order to
    // distinguish the private preview profile from the default profile.
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetFolderPathW(window: usize, id: i32, token: usize, kind: u32, dest: *mut u16)
        -> i32;
    }
    let mut buffer = [0u16; 260];
    // SAFETY: the documented MAX_PATH buffer lives through the call.
    assert_eq!(
        unsafe { SHGetFolderPathW(0, 0x1c, 0, 0, buffer.as_mut_ptr()) },
        0
    );
    let (read, mut write) = (pipe(3), pipe(4));
    let mut line = Vec::new();
    BufReader::new(read).read_until(0, &mut line).unwrap();
    assert!(line.ends_with(&[0]));
    write.write_all(&line).unwrap();
}
