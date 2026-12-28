//! Resolve the system name only at the CLI boundary. A name from the
//! window, a phone request or a saved configuration is always literal.
use super::{computer_name, server};
use anyhow::{Result, ensure};

pub(super) const USAGE: &str = "Usage: herdr-native-engine phone
  setup <ssh-host> <https-origin> [name]
  setup --use-hostname <ssh-host> <https-origin>
  configure [--stdio] <ssh-host> <https-origin> [name] [key-file]
  configure [--stdio] --use-hostname <ssh-host> <https-origin> [key-file]
  status | on | off | pair | show | cancel <id>
  approve <id> | decline <id> | revoke <id>
  legacy --help

Setup saves and enables the first connection. Configure saves it with access off.
Omit the name to share only Herdr Native. --use-hostname saves this computer's
system name as the label for paired phones. A label does not change on restart.";

pub(super) fn arguments(args: &[&str], legacy: bool) -> Result<Vec<String>> {
    expand(args, legacy, hostname)
}

fn expand(
    args: &[&str],
    legacy: bool,
    read: impl FnOnce() -> Result<String>,
) -> Result<Vec<String>> {
    let owned = || args.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let at = match (legacy, args) {
        (true, ["connect", ..]) | (false, ["setup", ..]) => 1,
        (false, ["configure", "--stdio", ..]) => 2,
        (false, ["configure", ..]) => 1,
        _ => return Ok(owned()),
    };
    if args.get(at) != Some(&"--use-hostname") {
        let mut words = owned();
        if args[0] == "setup" && args.len() == 3 {
            words.push(String::new());
        }
        return Ok(words);
    }
    let input = &args[at + 1..];
    let last = if args[0] == "configure" { 3 } else { 2 };
    ensure!(
        (2..=last).contains(&input.len()),
        "Expected the SSH host and HTTPS origin after --use-hostname"
    );
    server(input[0], input[1])?;
    if let Some(key) = input.get(2) {
        ensure!(
            std::path::Path::new(key).is_absolute(),
            "Expected an absolute key path"
        );
    }
    let name = read()?;
    ensure!(!name.trim().is_empty(), "Use an explicit computer name");
    let mut words = owned();
    words.remove(at);
    words.insert(at + 2, computer_name(Some(&name))?.into());
    Ok(words)
}

#[cfg(unix)]
fn hostname() -> Result<String> {
    let mut bytes = [0u8; 256];
    // SAFETY: this buffer remains writable for the supplied length.
    if unsafe { libc::gethostname(bytes.as_mut_ptr().cast(), bytes.len()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let name = std::ffi::CStr::from_bytes_until_nul(&bytes)?;
    Ok(name.to_str()?.into())
}

#[cfg(windows)]
fn hostname() -> Result<String> {
    use windows_sys::Win32::System::WindowsProgramming::GetComputerNameW;
    let mut name = [0u16; 256];
    let mut count = name.len() as u32;
    // SAFETY: count is in UTF-16 units and the buffer outlives the call.
    if unsafe { GetComputerNameW(name.as_mut_ptr(), &mut count) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(String::from_utf16(&name[..count as usize])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phone::{Config, Live};

    #[test]
    fn phone_hostname_is_read_only_for_an_explicit_cli_flag() -> Result<()> {
        let origin = "https://shop.example";
        let never = || -> Result<String> { panic!("no implicit host lookup") };
        let explicit = || Ok("Shop cart".into());
        for (legacy, op) in [(true, "connect"), (false, "setup"), (false, "configure")] {
            let plain = expand(&[op, "shop", origin], legacy, never)?;
            assert_eq!(
                computer_name(plain.get(3).map(String::as_str))?,
                "Herdr Native"
            );
            let literal = expand(&[op, "shop", origin, "--use-hostname"], legacy, never)?;
            assert_eq!(literal[3], "--use-hostname");
            let named = expand(&[op, "--use-hostname", "shop", origin], legacy, explicit)?;
            assert_eq!(named, [op, "shop", origin, "Shop cart"]);
            assert!(
                expand(
                    &[op, "--use-hostname", "shop", "http://shop.example"],
                    legacy,
                    never
                )
                .is_err()
            );
            assert!(
                expand(
                    &[op, "--use-hostname", "shop", origin, "Name"],
                    legacy,
                    never
                )
                .is_err()
            );
            for bad in ["", "with\nline", &"x".repeat(49)] {
                assert!(
                    expand(&[op, "--use-hostname", "shop", origin], legacy, || Ok(
                        bad.into()
                    ))
                    .is_err()
                );
            }
        }
        let key = std::env::temp_dir().join("shop key");
        let key = key.to_str().unwrap();
        let stdio = expand(
            &[
                "configure",
                "--stdio",
                "--use-hostname",
                "shop",
                origin,
                key,
            ],
            false,
            explicit,
        )?;
        assert_eq!(
            stdio,
            ["configure", "--stdio", "shop", origin, "Shop cart", key]
        );
        let mut config = Config::default();
        config.change(
            &Live::default(),
            "setup",
            &["shop".into(), origin.into(), "--use-hostname".into()],
            1,
        )?;
        assert_eq!(config.name, "--use-hostname");
        assert_eq!(expand(&["status"], false, never)?, ["status"]);
        Ok(())
    }
}
