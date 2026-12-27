//! Windows file-drop names as seen by agents in a WSL distribution.
// Behaviour follows KirillSachkov/herdr-kit@0fe9b6676509f299e2064c234807dfd3fac2f44e
// (src/windows.rs and src/attach.rs, MIT, licenses/herdr-kit-MIT.txt).
use std::borrow::Cow;
use std::sync::LazyLock;

pub(crate) fn here(path: &str) -> Cow<'_, str> {
    static ROOT: LazyLock<String> = LazyLock::new(|| {
        let conf = std::fs::read_to_string("/etc/wsl.conf").unwrap_or_default();
        root(&conf).unwrap_or_else(|| "/mnt".into())
    });
    mapped(path, &ROOT)
}

fn root(conf: &str) -> Option<String> {
    let mut automount = false;
    for line in conf.lines() {
        let line = line.split([';', '#']).next()?.trim();
        if line.starts_with('[') {
            automount = line.eq_ignore_ascii_case("[automount]");
        } else if automount
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("root")
        {
            let path = value.trim().trim_matches('"');
            if path.starts_with('/') {
                return Some(path.trim_end_matches('/').into());
            }
        }
    }
    None
}

fn mapped<'a>(path: &'a str, root: &str) -> Cow<'a, str> {
    if let [drive, b':', suffix @ ..] = path.as_bytes()
        && drive.is_ascii_alphabetic()
        && (suffix.is_empty() || matches!(suffix[0], b'/' | b'\\'))
    {
        let drive = char::from(drive.to_ascii_lowercase());
        return Cow::Owned(format!("{root}/{drive}{}", path[2..].replace('\\', "/")));
    }
    if path.starts_with(r"\\") || path.starts_with("//") {
        let net = path[2..].replace('\\', "/");
        let mut parts = net.splitn(3, '/');
        if let (Some(host), Some(distro)) = (parts.next(), parts.next())
            && (host.eq_ignore_ascii_case("wsl.localhost") || host.eq_ignore_ascii_case("wsl$"))
            && !distro.is_empty()
        {
            return Cow::Owned(format!("/{}", parts.next().unwrap_or_default()));
        }
    }
    Cow::Borrowed(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drives_and_distribution_shares_have_paths_inside_the_subsystem() {
        let prefix=root("[user]\nroot=/bad\n[automount]\n root = \"/disks/\" # volumes\n[network]\nroot = /other").unwrap();
        assert_eq!(prefix, "/disks");
        for (host, inside) in [
            (r"C:\Shop\Чай с мятой.png", "/disks/c/Shop/Чай с мятой.png"),
            ("D:/site/tea.md", "/disks/d/site/tea.md"),
            ("Z:", "/disks/z"),
            ("d:next", "d:next"),
            (r"\\wsl.localhost\Shop\home\cart.txt", "/home/cart.txt"),
            (r"\\wsl$\Site\work\shop", "/work/shop"),
            ("//WSL$/Shop", "/"),
            (r"\\site\shop\A", r"\\site\shop\A"),
            ("/work/shop", "/work/shop"),
        ] {
            assert_eq!(mapped(host, &prefix), inside);
        }
        assert_eq!(
            mapped(r"c:\shop", &root("[automount]\nroot=/").unwrap()),
            "/c/shop"
        );
        assert_eq!(root("[network]\nroot=/bad"), None);
        assert_eq!(root("[automount]\nroot=bad"), None);
    }
}
