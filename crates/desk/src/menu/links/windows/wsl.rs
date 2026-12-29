//! Exercise the real process boundaries without reaching a Windows profile.
use super::*;
use crate::pasted::host::{Paste, take};
use std::fs;

#[test]
fn wsl_windows_clipboard_distinguishes_files_from_pixels_and_reveals_the_copy() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // Written by another process. One that a parallel test is starting would
    // keep our own handle open, and Linux runs no file that is open for writing.
    let program = |name, script: &str| {
        let body = format!("#!/bin/sh\nset -eu\n{script}\n");
        let write = "printf %s \"$2\" > \"$1\" && chmod 700 \"$1\"";
        let mut writer = Command::new("/bin/sh");
        writer
            .args(["-c", write, "sh"])
            .arg(root.join(name))
            .arg(body);
        assert!(writer.status().unwrap().success());
    };
    program(
        "powershell.exe",
        r#"
[ "$1" = -NoProfile ] && [ "$2" = -NonInteractive ] && [ "$3" = -STA ] && [ "$4" = -Command ] || exit 1
case "$5" in
  *ContainsFileDropList*)
    if [ -e "$HOME/pixels" ]; then /bin/cat "$HOME/pixels"
    elif [ -e "$HOME/file" ]; then /bin/cat "$HOME/list"
    fi ;;
  *SetFileDropList*) /bin/cat >"$HOME/file" ;;
  *SetImage*) /bin/cat >"$HOME/pixels" ;;
  *Downloads*) /bin/cat "$HOME/downloads" ;;
  *) exit 1 ;;
esac
"#,
    );
    program(
        "wslpath",
        r#"
[ "$1" = "-w" ] && [ "$2" = "$(/bin/cat "$HOME/expected")" ] || exit 1
/bin/cat "$HOME/host"
"#,
    );
    program(
        "explorer.exe",
        r#"
[ "$#" = 1 ] || exit 1
printf '%s' "$1" >"$HOME/reveal"
"#,
    );
    let output = Command::new(std::env::current_exe().unwrap())
        .env_clear()
        .env("HOME", root)
        .env("PATH", root)
        .env("HERDR_APP_HOME", root.join("profile"))
        .env("HERDR_NATIVE_HOME", root.join("engine"))
        .env("HC_SESSION", "test-wsl-host")
        .env("WSL_DISTRO_NAME", "Shop")
        .env("HERDR_TEST_WSL_HOST", "1")
        .args([
            "--exact",
            "menu::links::windows::wsl::synthetic_host",
            "--ignored",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
}

#[test]
#[ignore = "the parent test supplies a private host"]
fn synthetic_host() {
    assert_eq!(std::env::var("HERDR_TEST_WSL_HOST").as_deref(), Ok("1"));
    let root = std::env::home_dir().unwrap();
    let path = root.join("Чай, мята & sugar.png");
    image::RgbImage::new(4, 3).save(&path).unwrap();
    let windows = |file: &Path| {
        format!(
            r"\\wsl.localhost\Shop{}",
            file.to_str().unwrap().replace('/', r"\")
        )
    };
    let named = windows(&path);
    fs::write(root.join("expected"), path.to_str().unwrap()).unwrap();
    fs::write(root.join("host"), &named).unwrap();
    fs::write(root.join("list"), serde_json::to_vec(&[&named]).unwrap()).unwrap();
    platform::copy_file(&path).unwrap();
    assert_eq!(fs::read_to_string(root.join("file")).unwrap(), named);
    let Some(Paste::Files(files)) = take(true, true) else {
        panic!("no file")
    };
    assert_eq!(files, [Path::new(&named)]);
    let png = fs::read(&path).unwrap();
    platform::copy_pixels(&png).unwrap();
    let Some(Paste::Picture(pixels)) = take(true, false) else {
        panic!("no pixels")
    };
    assert_eq!(pixels, png);
    let folder = root.join("Загрузки");
    fs::write(root.join("downloads"), windows(&folder)).unwrap();
    let downloaded = crate::pasted::wsl::downloads().unwrap();
    assert_eq!(downloaded, folder);
    fs::create_dir(&downloaded).unwrap();
    let copy = papers::export::copy(&path, &downloaded, None).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), png);
    fs::write(root.join("expected"), copy.to_str().unwrap()).unwrap();
    fs::write(root.join("host"), windows(&copy)).unwrap();
    reveal(&copy).unwrap();
    assert_eq!(
        fs::read_to_string(root.join("reveal")).unwrap(),
        format!("/select,{}", windows(&copy))
    );
    fs::write(root.join("host"), r"\\wsl$\Site\work\shop\cart.png").unwrap();
    assert!(reveal(&copy).is_err());
    fs::write(root.join("downloads"), "/tmp").unwrap();
    assert!(crate::pasted::wsl::downloads().is_err());
}
