//! Exercise the unmodified bootstrap through stdin with no network or private
//! CLI state. Each helper records only calls made inside its own station.
#![cfg(unix)]
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

const INSTALL: &str = include_str!("../../../scripts/install-native");
const LAUNCHER: &str = "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$HOME/installed\"\n";

fn program(home: &Path, name: &str, body: &str) {
    let file = home.join(name);
    fs::write(&file, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
}
fn bootstrap(os: &str, cpu: &str, args: &[&str], case: &str) -> (bool, String, String, String) {
    let station = tempfile::tempdir().unwrap();
    let home = station.path();
    let scratch = home.join("tmp");
    fs::create_dir(&scratch).unwrap();
    program(
        home,
        "uname",
        r#"case "$1" in -s) echo "$SYSTEM" ;; -m) echo "$CPU" ;; *) exit 1 ;; esac"#,
    );
    program(
        home,
        "gh",
        r#"printf '%s\n' "$@" >> "$HOME/calls"
case "$1" in
  api)
    test "$SCENARIO" != missing
    echo "v1.2.3 sha256:$SUM" ;;
  attestation)
    test "$2" = verify && test -f "$3" && test "$SCENARIO" != untrusted ;;
  *) exit 1 ;;
esac"#,
    );
    program(
        home,
        "curl",
        r#"printf '%s\n' "$@" >> "$HOME/calls"
while [ "$1" != "--output" ]; do shift; done
cp "$HOME/ready" "$2"
if [ "$SCENARIO" = damaged ]; then echo incomplete >> "$2"; fi
test "$SCENARIO" != interrupted"#,
    );
    fs::write(home.join("ready"), LAUNCHER).unwrap();
    let start = if case == "cut" {
        INSTALL.trim_end().strip_suffix(')').unwrap()
    } else {
        INSTALL
    };
    let mut child = Command::new("/bin/sh")
        .arg("-s")
        .arg("--")
        .args(args)
        .env_clear()
        .current_dir(home)
        .env("HOME", home)
        .env("SYSTEM", os)
        .env("CPU", cpu)
        .env("TMPDIR", &scratch)
        .env("SCENARIO", case)
        .env("HERDR_APP_HOME", home.join("profile"))
        .env("HC_SESSION", "test-launcher")
        .env("SUM", format!("{:x}", Sha256::digest(LAUNCHER.as_bytes())))
        .env(
            "PATH",
            std::env::join_paths([home, Path::new("/usr/bin"), Path::new("/bin")]).unwrap(),
        )
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(start.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let get = |name| fs::read_to_string(home.join(name)).unwrap_or_default();
    assert_eq!(scratch.read_dir().unwrap().count(), 0);
    (
        output.status.success(),
        get("installed"),
        get("calls"),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn one_line_selects_a_verified_native_launcher_before_starting_it() {
    for (system, os) in [("Darwin", "macos"), ("Linux", "linux")] {
        for (cpu, arch) in [("arm64", "arm64"), ("x86_64", "x64")] {
            let (ok, args, calls, error) = bootstrap(system, cpu, &[], "good");
            assert!(ok, "{error}");
            assert_eq!(args, "install\n");
            assert!(calls.contains("releases/latest"));
            assert!(calls.contains(&format!("v1.2.3/herdr-native-{os}-{arch}-launcher")));
            assert!(calls.contains("--deny-self-hosted-runners\n--signer-workflow\nKirillSachkov/herdr-native/.github/workflows/release.yml\n--source-ref\nrefs/tags/v1.2.3"));
        }
    }
    let (ok, args, calls, error) = bootstrap(
        "Linux",
        "aarch64",
        &["--now", "--version", "v1.2.3"],
        "good",
    );
    assert!(ok, "{error}");
    assert_eq!(args, "install\n--version\n1.2.3\n--now\n");
    assert!(calls.contains("releases/tags/v1.2.3"));
}

#[test]
fn a_truncated_script_or_unverified_helper_cannot_install_anything() {
    for case in ["cut", "damaged", "interrupted", "untrusted", "missing"] {
        let (ok, args, calls, error) = bootstrap("Linux", "x86_64", &["--version", "1.2.3"], case);
        assert!(!ok && args.is_empty(), "{case} {error}");
        if case == "cut" {
            assert!(calls.is_empty());
        }
        if case == "missing" {
            assert!(error.contains("Download failed"));
        }
        if case == "damaged" {
            assert!(!calls.contains("attestation"));
        }
    }
    for args in [
        &["--version", "../1.2.3"][..],
        &["--version", "9.9.9"],
        &["--file"],
        &["--now", "--now"],
    ] {
        let (ok, installed, _, _) = bootstrap("Darwin", "arm64", args, "good");
        assert!(!ok && installed.is_empty());
    }
}
