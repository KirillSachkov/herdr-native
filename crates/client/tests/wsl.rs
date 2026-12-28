//! Exercise the real child process boundary without a WSL installation.
//! The program path is supplied explicitly so a real distribution cannot run.
use anyhow::Result;
use client::wsl::Machine;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

#[test]
fn wsl_transport_keeps_distribution_paths_arguments_and_bytes() -> Result<()> {
    let dir = tempfile::Builder::new().prefix("test shop ").tempdir()?;
    let program = dir.path().join("Shop Чай.exe");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/support/wsl_peer.rs");
    assert!(
        Command::new("rustc")
            .arg(source)
            .args(["--edition", "2024", "-o"])
            .arg(&program)
            .status()?
            .success()
    );

    let guest = Machine::probe(program.clone(), "Shop Чай", &["codex"])?;
    assert_eq!(
        guest.program("codex").as_deref(),
        Some(Path::new("/usr/bin/codex"))
    );
    let mut host = Command::new("/usr/bin/codex");
    host.args(["app-server", "a & b \"Shop\" $HOME", "C:\\a b\\"])
        .env("SHOP_MODE", "tea shop")
        .env("WSLENV", "OTHER")
        .env("WSL_DISTRO_NAME", "Site")
        .env("HERDR_ACP_RULES", "private");
    assert!(
        guest
            .command(&host, Some("//wsl.localhost/Site/home/user"))
            .is_err()
    );
    let mut command = guest.command(&host, Some("D:/Shop tools/Чай"))?;
    assert_eq!(command.get_program(), program.as_os_str());
    let mut child = client::background(&mut command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    child.stdin.take().unwrap().write_all(b"shop\n")?;
    let result = child.wait_with_output()?;
    assert!(result.status.success());
    assert_eq!(result.stdout, "Чай\n".as_bytes());
    Ok(())
}
