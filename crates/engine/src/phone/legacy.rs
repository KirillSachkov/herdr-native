//! Explicit, foreground-only compatibility with the Kit v1 companion
//! (mobile/{computer,server,tunnel}.js at 2979811). These commands never
//! modify the engine's v2 settings, invitations or approved device list.
mod access;
mod hub;
mod site;

use super::*;
use std::process::Stdio;
use tokio::process::{Child, Command};
#[cfg(unix)]
use tokio::signal::unix::{SignalKind, signal};
use tokio::time::sleep;

const RETRY: Duration = Duration::from_secs(5);
const USAGE: &str = "Usage: herdr-native-engine phone legacy
  preview <kit-mobile-directory> [--port <port>]
  connect <ssh-host> <https-origin> [name]
  connect --use-hostname <ssh-host> <https-origin>
  tunnel <kit-mobile-directory> <ssh-host> <https-origin>

Omit the name to share only Herdr Native. --use-hostname shares this
computer's system name with the gateway and the connected phones.
Legacy access lasts while this command is running. Anyone with the key
can use open chats. A legacy gateway can read and send messages.
Set KIT_ACCESS_FILE for a private key file. For preview and tunnel use
a new file. Stop with Ctrl-C.";

pub(super) fn cli(args: &[&str]) -> Result<()> {
    if matches!(args, [] | ["--help"] | ["help"]) {
        println!("{USAGE}");
        return Ok(());
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(run(args))
}

async fn run(args: &[&str]) -> Result<()> {
    #[cfg(windows)]
    let mut interrupt = tokio::signal::windows::ctrl_c()?;
    #[cfg(windows)]
    let mut terminate = tokio::signal::windows::ctrl_break()?;
    #[cfg(unix)]
    let mut interrupt = signal(SignalKind::interrupt())?;
    #[cfg(unix)]
    let mut terminate = signal(SignalKind::terminate())?;
    let stop = async {
        tokio::select! { _ = interrupt.recv() => (), _ = terminate.recv() => () }
    };
    eprintln!("Legacy access: anyone with the key or control of the gateway can use open chats.");
    match args {
        ["connect", host, address, ..] if args.len() <= 4 => {
            let (host, origin) = server(host, address)?;
            let name = computer_name(args.get(3).copied())?;
            let home = access::profile()?;
            let key = access::permanent(&home, &origin)?;
            let connector = hub::Connector::new(home, name, &key);
            dial(|| ssh(host, false).spawn(), Some(&connector), stop).await
        }
        ["preview", mobile] | ["preview", mobile, "--port", _] => {
            let port = args.get(3).map(|s| s.parse()).transpose()?.unwrap_or(8741);
            let site = site::Site::open(access::profile()?, Path::new(mobile), port, None).await?;
            tokio::select! { result = site.serve() => result, _ = stop => Ok(()) }
        }
        ["tunnel", mobile, host, address] => {
            let (host, origin) = server(host, address)?;
            let site =
                site::Site::open(access::profile()?, Path::new(mobile), 8741, Some(origin)).await?;
            tokio::select! {
                result = site.serve() => result,
                result = dial(|| ssh(host, true).spawn(), None, stop) => result,
            }
        }
        _ => bail!("{USAGE}"),
    }
}

fn ssh(host: &str, reverse: bool) -> Command {
    let mut cmd = relay::ssh_command();
    if reverse {
        cmd.args([
            "-N",
            "-oExitOnForwardFailure=yes",
            "-R",
            "127.0.0.1:8741:127.0.0.1:8741",
            host,
        ]);
        cmd.stdin(Stdio::null()).stdout(Stdio::null());
    } else {
        cmd.args(["-W", "127.0.0.1:18740", host]);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped());
    }
    cmd.kill_on_drop(true);
    cmd
}

async fn dial(
    mut start: impl FnMut() -> std::io::Result<Child>,
    connector: Option<&hub::Connector<'_>>,
    stop: impl Future<Output = ()>,
) -> Result<()> {
    tokio::pin!(stop);
    loop {
        let mut child = start()?;
        let stopped = tokio::select! {
            _ = &mut stop => true,
            _ = async {
                if let Some(connector) = connector {
                    let _ = connector.serve(child.stdout.take().unwrap(), child.stdin.take().unwrap()).await;
                } else {
                    let _ = child.wait().await;
                }
            } => false,
        };
        let _ = child.kill().await;
        if stopped {
            return Ok(());
        }
        eprintln!("Legacy SSH connection closed. Retrying in 5 s.");
        tokio::select! { _ = &mut stop => return Ok(()), _ = sleep(RETRY) => () }
    }
}

#[cfg(test)]
pub(super) async fn preview_connector(
    home: Home,
    name: &str,
    origin: &str,
    port: u16,
) -> Result<()> {
    let key = access::permanent(&home, origin)?;
    let connector = hub::Connector::new(home, name, &key);
    let (input, output) = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await?
        .into_split();
    tokio::time::timeout(Duration::from_secs(120), connector.serve(input, output)).await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn legacy_reverse_tunnel_retries_after_five_seconds_until_stopped() -> Result<()> {
        let (stop, mut recv) = tokio::sync::mpsc::channel(1);
        let mut attempts = Vec::new();
        let start = || {
            attempts.push(tokio::time::Instant::now());
            if attempts.len() == 3 {
                stop.try_send(()).unwrap();
            }
            #[cfg(unix)]
            let mut command = Command::new("/bin/sh");
            #[cfg(unix)]
            command.args(["-c", "exit 1"]);
            #[cfg(windows)]
            let mut command = Command::new("cmd.exe");
            #[cfg(windows)]
            command.args(["/d", "/c", "exit 1"]);
            command.kill_on_drop(true).spawn()
        };
        dial(start, None, async { recv.recv().await.unwrap() }).await?;
        assert_eq!(attempts.len(), 3);
        assert_eq!(attempts[1] - attempts[0], Duration::from_secs(5));
        assert_eq!(attempts[2] - attempts[1], Duration::from_secs(5));
        Ok(())
    }

    #[test]
    fn legacy_ssh_forwards_only_to_loopback() {
        for reverse in [false, true] {
            let command = ssh("shop", reverse);
            let args = command
                .as_std()
                .get_args()
                .map(|arg| arg.to_str().unwrap())
                .collect::<Vec<_>>();
            assert!(
                args.contains(&"-oBatchMode=yes") && args.contains(&"-oStrictHostKeyChecking=yes")
            );
            assert!(args.contains(&"-oForwardAgent=no"));
            if reverse {
                assert!(args.ends_with(&["-R", "127.0.0.1:8741:127.0.0.1:8741", "shop"]));
                assert!(args.contains(&"-oExitOnForwardFailure=yes"));
            } else {
                assert!(args.ends_with(&["-W", "127.0.0.1:18740", "shop"]));
            }
        }
    }
}
