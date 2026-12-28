//! The legacy credential belongs to a standalone process. A temporary
//! preview must never overwrite the credential of a permanent connection.
use super::*;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use std::fs::File;
use std::io::{ErrorKind, Read};
#[cfg(unix)]
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;

pub(super) fn profile() -> Result<Home> {
    let path = |name| {
        std::env::var_os(name)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    let home = match (path("HERDR_NATIVE_HOME"), path("HERDR_KIT_STATE")) {
        (None, Some(dir)) => {
            // Accept the old variable only for an existing Native engine.
            // Home::at creates or tightens permissions on its directory.
            #[cfg(windows)]
            {
                client::private::verify_directory(&dir)?;
                client::private::open_read(&dir.join("engine.lock"))?;
            }
            #[cfg(unix)]
            let meta = dir.symlink_metadata()?;
            #[cfg(unix)]
            ensure!(
                meta.is_dir() && meta.mode() & 0o077 == 0 && dir.join("engine.lock").is_file(),
                "Set HERDR_KIT_STATE to a running Herdr Native profile"
            );
            Home::at(dir)?
        }
        _ => Home::find()?,
    };
    #[cfg(windows)]
    client::connect(home.engine()?).context("Start Herdr Native first")?;
    #[cfg(unix)]
    ensure!(
        home.engine()?
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_socket()),
        "Start Herdr Native first"
    );
    Ok(home)
}

fn override_file() -> Result<Option<PathBuf>> {
    let Some(path) = std::env::var_os("KIT_ACCESS_FILE").filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let path = std::path::absolute(path)?;
    let dir = path
        .parent()
        .context("Expected an access file")?
        .canonicalize()?;
    // The everyday Kit connector must keep its own route and key.
    if let Some(user) = std::env::home_dir() {
        for folder in [".local/share/herdr-mobile", ".local/state/herdr-kit"] {
            if let Ok(kit) = user.join(folder).canonicalize() {
                ensure!(!dir.starts_with(kit), "Use a separate Native access file");
            }
        }
    }
    Ok(Some(dir.join(
        path.file_name().context("Expected an access file")?,
    )))
}

fn new_key() -> Result<String> {
    Ok(URL_SAFE_NO_PAD.encode(random::<24>()?))
}

fn save(path: &Path, origin: &str, key: &str) -> std::io::Result<()> {
    client::create_private(path, format!("{origin}\n{key}\n").as_bytes())
}

fn read(file: File, origin: &str) -> Result<String> {
    #[cfg(unix)]
    let meta = file.metadata()?;
    #[cfg(unix)]
    ensure!(
        meta.is_file() && meta.uid() == unsafe { libc::getuid() } && meta.mode() & 0o777 == 0o600,
        "Expected a private access file (0600)"
    );
    let mut saved = String::new();
    file.take(2049).read_to_string(&mut saved)?;
    let mut lines = saved.lines();
    let address = lines.next();
    let key = lines.next().unwrap_or_default();
    ensure!(
        saved.len() <= 2048
            && address == Some(origin)
            && lines.next().is_none()
            && key.len() == 32
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)),
        "Check KIT_ACCESS_FILE and origin"
    );
    Ok(key.into())
}

fn reuse(path: &Path, origin: &str) -> Result<String> {
    #[cfg(windows)]
    let open = || client::private::open_read(path);
    #[cfg(unix)]
    let open = || {
        File::options()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
            .open(path)
    };
    match open() {
        Ok(file) => read(file, origin),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let key = new_key()?;
            match save(path, origin, &key) {
                Ok(()) => Ok(key),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => read(open()?, origin),
                Err(e) => Err(e.into()),
            }
        }
        Err(e) => Err(e.into()),
    }
}

pub(super) fn permanent(home: &Home, origin: &str) -> Result<String> {
    let path = override_file()?.unwrap_or_else(|| home.path().join("phone-access.txt"));
    let key = reuse(&path, origin)?;
    println!("{}", path.display());
    Ok(key)
}

pub(super) fn temporary(origin: &str) -> Result<String> {
    let key = new_key()?;
    if let Some(path) = override_file()? {
        save(&path, origin, &key).context("Use a new KIT_ACCESS_FILE for a temporary key")?;
        println!("{}", path.display());
    } else {
        println!("{origin}\n{key}");
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn legacy_access_is_private_stable_and_never_replaces_a_saved_key() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("access.txt");
        let origin = "https://shop.example";
        let first = reuse(&path, origin)?;
        assert_eq!(URL_SAFE_NO_PAD.decode(&first)?.len(), 24);
        assert_eq!(reuse(&path, origin)?, first);
        #[cfg(unix)]
        assert_eq!(path.metadata()?.mode() & 0o777, 0o600);
        assert!(reuse(&path, "https://site.example").is_err());
        assert!(save(&path, origin, &new_key()?).is_err());
        assert_eq!(fs::read_to_string(&path)?, format!("{origin}\n{first}\n"));

        let link = temp.path().join("link");
        #[cfg(windows)]
        fs::hard_link(&path, &link)?;
        #[cfg(unix)]
        symlink(&path, &link)?;
        assert!(reuse(&link, origin).is_err());
        #[cfg(windows)]
        fs::remove_file(link)?;
        #[cfg(unix)]
        {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
            assert!(reuse(&path, origin).is_err());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        }
        for key in [
            "".into(),
            "short".into(),
            "!".repeat(32),
            format!("{first}\nextra"),
            "x".repeat(4096),
        ] {
            let text = format!("{origin}\n{key}\n");
            fs::write(&path, &text)?;
            assert!(reuse(&path, origin).is_err());
            assert_eq!(fs::read_to_string(&path)?, text);
        }
        Ok(())
    }
}
