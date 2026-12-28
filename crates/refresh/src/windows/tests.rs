use super::*;
use crate::{REPOSITORY, State, Target, package};
use std::process::Stdio;
use std::time::{Duration, Instant};

fn edition(layout: &Layout, n: u8) -> Result<Build> {
    let build = Build {
        digest: format!("{n:064x}"),
        tag: format!("v1.0.{n}"),
        repo: REPOSITORY.into(),
    };
    let folder = layout.place(&build)?;
    layout::mkdir(&folder)?;
    layout::mkdir(&folder.join("bin"))?;
    fs::copy(
        std::env::current_exe()?,
        folder.join("bin/herdr-native-engine.exe"),
    )?;
    Ok(build)
}

#[test]
fn launcher_and_rollback_select_other_versions_while_the_old_program_runs() -> Result<()> {
    if let Some(path) = std::env::var_os("NATIVE_TEST_ENGINE_READY") {
        fs::write(path, b"running")?;
        std::io::stdin().read_to_end(&mut Vec::new())?;
        return Ok(());
    }
    let temp = tempfile::tempdir()?;
    let root = temp.path().join("Мой проект").join("Herdr Native");
    client::private::directory(&root)?;
    let app = Layout::create(&root)?;
    let old = edition(&app, 1)?;
    let new = edition(&app, 2)?;
    app.activate(Some(&old))?;
    let executable = app.programs()?.join("herdr-native-engine.exe");
    let ready = temp.path().join("ready");
    let mut child = client::background(&mut Command::new(&executable))
        .arg("--exact")
        .arg("windows::tests::launcher_and_rollback_select_other_versions_while_the_old_program_runs")
        .env("NATIVE_TEST_ENGINE_READY", &ready)
        .env("HERDR_NATIVE_HOME", app.data().join("engine"))
        .env("HERDR_APP_HOME", app.data().join("profile"))
        .env("HC_SESSION", format!("refresh-{}",std::process::id()))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    // The test executable stays mapped until the parent closes its pipe.
    // Always reap the child, including on an error halfway through a switch.
    let result = (|| {
        let until = Instant::now() + Duration::from_secs(8);
        while !ready.exists() {
            if Instant::now() >= until || child.try_wait()?.is_some() {
                return Err(Problem::Startup);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let profile = app.data().join("profile/draft");
        fs::write(&profile, b"keep")?;
        app.activate(Some(&new))?;
        app.points_to(Some(&new))?;
        if app.programs()?.join("herdr-native-engine.exe") == executable {
            return Err(Problem::Installation);
        }
        app.activate(Some(&old))?;
        app.points_to(Some(&old))?;
        if child.try_wait()?.is_some() || !executable.exists() || fs::read(&profile)? != b"keep" {
            return Err(Problem::Startup);
        }
        Ok(())
    })();
    drop(child.stdin.take());
    let status = child.wait()?;
    result?;
    assert!(status.success());
    app.activate(None)?;
    app.points_to(None)
}

#[test]
fn installed_commands_keep_their_owner_and_the_selector_rejects_non_digests() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path().join("Тест с пробелами");
    let root = home.join(".local/share/herdr-native");
    client::private::directory(&root)?;
    let layout = Layout::create(&root)?;
    for (path, target) in links(&home) {
        client::private::directory(path.parent().unwrap())?;
        assert!(!owned(&path, &target)?);
        create_entry(&path, &target)?;
        assert!(owned(&path, &target)?);
        assert!(create_entry(&path, &target).is_err());
        fs::write(&path, "other program")?;
        assert!(owned(&path, &target).is_err());
        assert_eq!(fs::read(path)?, b"other program");
    }
    for value in ["../other", "", &"0".repeat(65), &"z".repeat(64)] {
        client::replace_private(&layout.active(), value.as_bytes())?;
        assert!(layout.selected().is_err());
        assert!(layout.recover(&State::default()).is_err());
    }
    let lock = first_lock(root.parent().unwrap())?;
    assert!(first_lock(root.parent().unwrap()).is_err());
    drop(lock);
    first_lock(root.parent().unwrap())?;
    Ok(())
}

#[test]
fn only_windows_executables_belong_in_the_package() {
    let files = package::files();
    assert_eq!(files.len(), 5);
    for name in ["herdr-native", "herdr-native-engine", "window"] {
        assert_eq!(files.get(&format!("bin/{name}.exe")), Some(&true));
        assert!(!files.contains_key(&format!("bin/{name}")));
    }
    assert!(
        Target::here()
            .unwrap()
            .file()
            .starts_with("herdr-native-windows-")
    );
}

#[test]
fn offline_windows_install_verifies_before_switching_and_never_touches_herdr() -> anyhow::Result<()>
{
    exercise_install(None)
}

#[test]
#[ignore = "scripts/test-native-updates --built target/debug supplies two local Windows packages"]
fn two_local_packages_switch_and_restore_the_installed_windows_commands() -> anyhow::Result<()> {
    let packages = std::env::var_os("HERDR_NATIVE_TEST_PACKAGES")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow::anyhow!("missing local packages"))?
        .canonicalize()?;
    assert!(packages.starts_with(std::env::temp_dir().canonicalize()?));
    exercise_install(Some(&packages))
}

fn installed_version(home: &Path, tag: &str) -> anyhow::Result<()> {
    let output = Command::new("pwsh.exe")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(home.join(".local/bin/herdr-native.ps1"))
        .arg("--version")
        .current_dir(home)
        .env("USERPROFILE", home)
        .env("HOME", home)
        .env("TEMP", home)
        .env("TMP", home)
        .env("LOCALAPPDATA", home.join("Local"))
        .env("APPDATA", home.join("Roaming"))
        .env(
            "HERDR_NATIVE_HOME",
            home.join(".local/share/herdr-native/data/engine"),
        )
        .env(
            "HERDR_APP_HOME",
            home.join(".local/share/herdr-native/data/profile"),
        )
        .env("HC_SESSION", format!("test-package-{}", std::process::id()))
        .output()?;
    assert!(
        output.status.success(),
        "installed launcher failed for {tag}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains(&format!(
        "Herdr Native {tag} (wire {})",
        talk::wire::VERSION
    )));
    Ok(())
}

fn exercise_install(packages: Option<&Path>) -> anyhow::Result<()> {
    use crate::{Action, install, network::Network};
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::io::{Cursor, Write};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let home = root.join("Мой проект");
    let other = home.join(".config/herdr-app");
    fs::create_dir_all(&other)?;
    fs::write(other.join("settings"), b"keep")?;
    let net = Network {
        curl: root.join("curl.exe"),
        gh: root.join("gh.exe"),
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/windows_peer.rs");
    assert!(
        Command::new("rustc")
            .arg(source)
            .args(["--edition", "2024", "-o"])
            .arg(&net.gh)
            .status()?
            .success()
    );
    let peer = fs::read(&net.gh)?;
    fs::copy(&net.gh, &net.curl)?;
    let target = Target::here()?.file();
    let archive_bytes = |tag: &str| -> anyhow::Result<Vec<u8>> {
        if let Some(dir) = packages {
            return Ok(fs::read(dir.join(tag).join(&target))?);
        }
        let doc = json!({"format":1,"repo":REPOSITORY,"tag":tag,"target":target,"wire":talk::wire::VERSION});
        let mut archive = ZipWriter::new(Cursor::new(vec![]));
        for (name, exe) in package::files() {
            archive.start_file(&name, SimpleFileOptions::default())?;
            if exe {
                archive.write_all(&peer)?
            } else if name == "build.json" {
                serde_json::to_writer(&mut archive, &doc)?
            } else {
                archive.write_all(b"notice")?
            }
        }
        Ok(archive.finish()?.into_inner())
    };
    let publish = |tag: &str| -> anyhow::Result<()> {
        let bytes = archive_bytes(tag)?;
        let digest = format!("sha256:{:x}", Sha256::digest(&bytes));
        fs::write(root.join("package.zip"), bytes)?;
        let metadata = json!({"tag_name":tag,"draft":false,"prerelease":false,
          "assets":[{"name":target, "digest":digest}]});
        fs::write(root.join("metadata"), serde_json::to_vec(&metadata)?)?;
        Ok(())
    };
    let install = || {
        install::install(
            &home,
            Action::Bootstrap {
                tag: None,
                now: false,
                file: None,
            },
            1,
            &|_| {},
            &net,
        )
    };
    publish("v1.0.0")?;
    fs::write(root.join("reject"), b"")?;
    assert_eq!(install().unwrap_err(), Problem::Proof);
    assert!(!home.join(".local/bin/herdr-native.ps1").exists());
    fs::remove_file(root.join("reject"))?;
    use anyhow::Context;
    let first = install()
        .context("first verified installation")?
        .state
        .installed
        .unwrap();
    let app = Layout::installed(&home)?;
    app.points_to(Some(&first))?;
    fs::write(app.data().join("profile/draft"), b"draft")?;
    let pinned = if packages.is_some() {
        // Keep the installed executable readable but forbid replacement until
        // both switches and all installed launcher checks have finished.
        use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
        installed_version(&home, &first.tag)?;
        Some(
            File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(app.programs()?.join("herdr-native-engine.exe"))?,
        )
    } else {
        None
    };
    publish("v1.1.0")?;
    let second = install()
        .context("update of the installed version")?
        .state
        .installed
        .unwrap();
    app.points_to(Some(&second))?;
    assert_ne!(first, second);
    if packages.is_some() {
        installed_version(&home, &second.tag)?;
    }
    app.perform(&net, Action::Restore(first.clone()), 3, &|_| {})
        .context("rollback")?;
    app.points_to(Some(&first))?;
    if packages.is_some() {
        installed_version(&home, &first.tag)?;
    }
    drop(pinned);
    assert_eq!(fs::read(app.data().join("profile/draft"))?, b"draft");
    app.remove(&home, false, false)
        .context("remove without deleting the profile")?;
    assert!(!home.join(".local/bin/herdr-native.ps1").exists());
    assert_eq!(fs::read(app.data().join("profile/draft"))?, b"draft");
    assert_eq!(fs::read(other.join("settings"))?, b"keep");

    if packages.is_some() {
        return Ok(());
    }

    // Exercise the real PowerShell bootstrap with the same two offline peers.
    let installer = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install-native.ps1");
    // Both programs can occur more than once in PATH. Only the first one
    // has the offline fixtures beside it.
    let other_bin = root.join("other bin");
    fs::create_dir(&other_bin)?;
    fs::copy(&net.gh, other_bin.join("gh.exe"))?;
    fs::copy(&net.curl, other_bin.join("curl.exe"))?;
    let launcher = target.replace(".zip", "-launcher.exe");
    let bootstrap = |digest: &str| -> anyhow::Result<bool> {
        let shot = json!({"tag_name":"v1.0.0","draft":false,"prerelease":false,
            "assets":[{"name":launcher,"digest":digest}]});
        fs::write(root.join("bootstrap"), serde_json::to_vec(&shot)?)?;
        let mut paths = vec![root.to_owned(), other_bin.clone()];
        paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        Ok(Command::new("pwsh.exe")
            .args(["-NoProfile", "-NonInteractive", "-File"])
            .arg(&installer)
            .args(["-Version", "1.0.0"])
            .env("PATH", std::env::join_paths(paths)?)
            .env("NATIVE_TEST_BOOTSTRAP", root.join("called"))
            .env("TEMP", root)
            .env("TMP", root)
            .status()?
            .success())
    };
    assert!(!bootstrap(&format!("sha256:{}", "0".repeat(64)))?);
    assert!(!root.join("called").exists());
    let digest = format!("sha256:{:x}", Sha256::digest(&peer));
    fs::write(root.join("reject"), b"")?;
    assert!(!bootstrap(&digest)?);
    assert!(!root.join("called").exists());
    fs::remove_file(root.join("reject"))?;
    assert!(bootstrap(&digest)?);
    assert_eq!(
        fs::read_to_string(root.join("called"))?,
        "install\n--version\nv1.0.0"
    );
    Ok(())
}
