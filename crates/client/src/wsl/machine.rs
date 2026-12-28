//! Windows keeps the window, Core and the engine. WSL hosts only the
//! programs chosen for agents, each with a checked Linux working directory.
use super::{Paths, active, assigned, distribution};
use crate::Home;
use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};

static CURRENT: OnceLock<Machine> = OnceLock::new();

pub fn current() -> Option<&'static Machine> {
    CURRENT.get()
}

pub fn activate(home: &Home, names: &[&str]) -> Result<()> {
    if !cfg!(windows) {
        return Ok(());
    }
    let selected = match std::env::var_os("HERDR_APP_HOME") {
        Some(profile) => active(home, Path::new(&profile))?,
        None => assigned(home)?,
    };
    if let Some(name) = selected {
        ensure!(
            std::env::var_os("HERDR_NATIVE_PREVIEW").is_none(),
            "WSL unavailable in preview"
        );
        let guest = Machine::connect(&name, names)?;
        CURRENT
            .set(guest)
            .map_err(|_| anyhow::anyhow!("The machine was already selected"))?;
    }
    Ok(())
}

pub struct Machine {
    executable: PathBuf,
    pub paths: Paths,
    pub home: String,
    pub shell: String,
    path: String,
    programs: RwLock<BTreeMap<String, PathBuf>>,
    scanning: Mutex<()>,
}

fn base(executable: &Path, name: &str) -> Command {
    let mut launch = Command::new(executable);
    launch.env("WSL_UTF8", "1").env("WSLENV", "").args([
        "--distribution",
        name,
        "--cd",
        "/",
        "--exec",
        "/bin/sh",
        "-c",
    ]);
    launch
}

fn read(command: &mut Command, wait: Duration) -> Result<Vec<u8>> {
    const LIMIT: u64 = 128 * 1024;
    let mut child = crate::background(command)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut pipe = child.stdout.take().expect("piped").take(LIMIT + 1);
    let (writer, reader) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = writer.send(pipe.read_to_end(&mut bytes).map(|_| bytes));
    });
    let start = Instant::now();
    let result = reader.recv_timeout(wait);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                ensure!(status.success(), "WSL exited with {status}");
                let data = result??;
                ensure!(data.len() as u64 <= LIMIT, "WSL response exceeds 128 KiB");
                return Ok(data);
            }
            Ok(None)
                if start.elapsed() < wait
                    && matches!(&result, Ok(Ok(data)) if data.len() as u64 <= LIMIT) =>
            {
                std::thread::sleep(Duration::from_millis(10))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                bail!("WSL did not respond within the time and size limits");
            }
        }
    }
}

impl Machine {
    pub fn connect(name: &str, names: &[&str]) -> Result<Self> {
        ensure!(
            cfg!(windows),
            "Open the Windows command herdr-native.ps1 for WSL"
        );
        let root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .context("Windows system directory not found")?;
        Self::probe(root.join("System32/wsl.exe"), name, names)
    }

    /// Also used with a private stand-in for wsl.exe in the process tests.
    pub fn probe(executable: PathBuf, name: &str, names: &[&str]) -> Result<Self> {
        ensure!(
            executable.is_absolute(),
            "Expected an absolute WSL executable"
        );
        ensure!(distribution(name), "Invalid WSL distribution");
        let mut command = base(&executable, name);
        command
            .arg(include_str!("probe.sh").replace("\r\n", "\n"))
            .arg("herdr-native")
            .args(names);
        let output = read(&mut command, Duration::from_secs(20))
            .with_context(|| format!("Cannot reach WSL distribution {name}"))?;
        Self::parse(executable, name, &output)
    }

    fn parse(executable: PathBuf, name: &str, output: &[u8]) -> Result<Self> {
        let text = std::str::from_utf8(output)?
            .strip_suffix('\0')
            .context("Incomplete WSL response")?;
        let mut fields = text.split('\0');
        let from = fields.next().context("Missing WSL distribution")?;
        ensure!(
            distribution(from) && from.eq_ignore_ascii_case(name),
            "Expected WSL {name}, got {from}"
        );
        let home = fields
            .next()
            .filter(|v| v.starts_with('/'))
            .context("Missing Linux home")?;
        let shell = fields
            .next()
            .filter(|v| v.starts_with('/'))
            .context("Missing Linux shell")?;
        let path = fields
            .next()
            .filter(|v| v.split(':').all(|dir| dir.starts_with('/')))
            .context("Missing Linux search path")?;
        let paths = Paths::new(from, fields.next().context("Missing drive settings")?);
        let mut programs = BTreeMap::new();
        while let Some(program) = fields.next() {
            let at = fields
                .next()
                .filter(|v| v.starts_with('/'))
                .context("Missing program location")?;
            ensure!(
                Path::new(at).file_name().is_some_and(|p| p == program),
                "Unexpected WSL program"
            );
            programs.insert(program.into(), PathBuf::from(at));
        }
        Ok(Self {
            executable,
            paths,
            home: home.into(),
            shell: shell.into(),
            path: path.into(),
            programs: RwLock::new(programs),
            scanning: Mutex::new(()),
        })
    }

    pub fn program(&self, name: &str) -> Option<PathBuf> {
        self.programs.read().ok()?.get(name).cloned()
    }

    /// Rediscover programs after a terminal install. Readers keep the last
    /// successful catalogue while one worker awaits the distribution.
    pub fn refresh(&self, names: &[&str]) -> Result<bool> {
        let Ok(_busy) = self.scanning.try_lock() else {
            return Ok(false);
        };
        let name = self.paths.name().context("No selected distribution")?;
        let next = Self::probe(self.executable.clone(), name, names)?;
        ensure!(
            self.paths == next.paths && self.home == next.home && self.path == next.path,
            "The WSL environment changed. Restart Herdr Native."
        );
        let found = next.programs.into_inner().expect("new catalogue");
        let mut current = self.programs.write().expect("agent catalogue");
        if *current == found {
            return Ok(false);
        }
        *current = found;
        Ok(true)
    }

    /// Build the invocation from separate arguments. The only shell program
    /// here is fixed. Never interpolate a project name or a message into it.
    pub fn command(&self, host: &Command, folder: Option<&str>) -> Result<Command> {
        let name = self.paths.name().context("No selected WSL distribution")?;
        let drive = folder
            .map(|path| crate::place::wire(Path::new(path)))
            .filter(|s| s.as_bytes().get(1) == Some(&b':'));
        let folder = match folder {
            Some(dir) => self
                .paths
                .from_windows(dir)
                .context("Folder is outside the selected WSL distribution")?,
            None => self.home.clone(),
        };
        let program = host
            .get_program()
            .to_str()
            .filter(|s| s.starts_with('/'))
            .context("No Linux agent installed")?;
        let mut launch = base(&self.executable, name);
        let mut path = self.path.clone();
        let mut private = String::from("-");
        let mut forward = Vec::new();
        for (key, value) in host.get_envs() {
            let Some(value) = value else { continue };
            let key = key.to_str().context("Invalid environment name")?;
            let value = value.to_str().context("Invalid environment value")?;
            if matches!(
                key,
                "PATH"
                    | "HOME"
                    | "SHELL"
                    | "USERPROFILE"
                    | "WSLENV"
                    | "WSL_DISTRO_NAME"
                    | "HERDR_ACP_RULES"
            ) {
                continue;
            }
            ensure!(
                key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "Invalid environment name"
            );
            if key == "HERDR_NATIVE_HOME" {
                let base = self
                    .paths
                    .from_windows(value)
                    .context("Cannot locate the private CLI in WSL")?;
                ensure!(!base.contains(':'), "Invalid CLI location");
                private = format!("{base}/bin");
                path = format!("{private}:{path}");
            }
            if key == "BROWSER" {
                launch.env(
                    key,
                    self.paths
                        .from_windows(value)
                        .context("Cannot locate the browser command")?,
                );
            } else {
                launch.env(key, value);
            }
            forward.push(key);
        }
        launch
            .env("WSLENV", forward.join(":"))
            .arg(include_str!("start.sh").replace("\r\n", "\n"))
            .args([
                "herdr-native",
                name,
                &folder,
                &path,
                drive.as_deref().unwrap_or("-"),
                &private,
                program,
            ])
            .args(host.get_args());
        Ok(launch)
    }

    /// Core still owns a Windows pseudoterminal and starts this argv directly.
    pub fn interactive(&self, folder: &str, shell: &[String]) -> Result<Vec<String>> {
        let (program, args) = shell.split_first().context("Missing shell")?;
        let launch = self.command(Command::new(program).args(args), Some(folder))?;
        std::iter::once(launch.get_program())
            .chain(launch.get_args())
            .map(|s| {
                s.to_str()
                    .map(str::to_owned)
                    .context("Invalid shell argument")
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wsl_keeps_argv_separate_and_only_forwards_the_agents_environment() -> Result<()> {
        let fields = [
            "Shop",
            "/home/user",
            "/bin/sh",
            "/bin:/usr/bin",
            "[automount]\nroot=/vol",
            "codex",
            "/bin/codex",
            "",
        ];
        let packet = fields.join("\0");
        let probe = |name, data: &str| Machine::parse("wsl.exe".into(), name, data.as_bytes());
        assert!(probe("Site", &packet).is_err());
        assert!(probe("Shop", packet.trim_end_matches('\0')).is_err());
        assert!(probe("Shop", &packet.replace("/bin/codex", "codex")).is_err());
        let guest = probe("shop", &packet)?;
        assert!(guest.command(&Command::new("codex"), None).is_err());
        let mut agent = Command::new("/bin/codex");
        let words = "Shop &' $HOME \"read only\"";
        agent
            .args(["app-server", words])
            .env("OPENCODE_PERMISSION", r#"{"edit":"ask"}"#)
            .env("PATH", r"C:\site")
            .env("WSLENV", "OTHER")
            .env("WSL_DISTRO_NAME", "Site")
            .env("HERDR_NATIVE_HOME", "D:/Test User")
            .env("BROWSER", "D:/Test User/bin/xdg-open.exe");
        let launch = guest.command(&agent, Some("C:/A $HOME"))?;
        let args: Vec<_> = launch.get_args().map(|s| s.to_str().unwrap()).collect();
        assert!(args.ends_with(&["/vol/d/Test User/bin", "/bin/codex", "app-server", words]));
        assert!(args.contains(&"/vol/c/A $HOME") && args.contains(&"C:/A $HOME"));
        assert!(
            !args
                .iter()
                .any(|a| a.contains("C:\\site") || a.contains("edit"))
        );
        let vars = launch
            .get_envs()
            .filter_map(|(k, v)| Some((k.to_str()?, v?.to_str()?)))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(vars["BROWSER"], "/vol/d/Test User/bin/xdg-open.exe");
        let binary = "/home/shop user/agent; $HOME";
        let prefix = ["--workspace", "$(echo site); *", "app-server"];
        let custom = guest.command(
            Command::new(binary)
                .args(prefix)
                .env("SHOP_TARGET", "shop profile value"),
            Some("C:/A $HOME"),
        )?;
        let argv = custom
            .get_args()
            .map(|s| s.to_str().unwrap())
            .collect::<Vec<_>>();
        let script = argv.iter().position(|word| *word == "-c").unwrap() + 1;
        assert_eq!(argv[script], include_str!("start.sh").replace("\r\n", "\n"));
        assert!(argv.ends_with(&[binary, prefix[0], prefix[1], prefix[2]]));
        assert!(argv.iter().all(|arg| !arg.contains("shop profile value")));
        assert!(
            custom.get_envs().any(|(k, v)| {
                k == "WSLENV" && v.and_then(|s| s.to_str()) == Some("SHOP_TARGET")
            })
        );
        assert_eq!(
            vars["WSLENV"],
            "BROWSER:HERDR_NATIVE_HOME:OPENCODE_PERMISSION"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn wsl_probe_is_bounded_even_when_the_selected_linux_stalls() {
        let begin = Instant::now();
        assert!(
            read(
                Command::new("/bin/sleep").arg("30"),
                Duration::from_millis(25)
            )
            .is_err()
        );
        assert!(begin.elapsed() < Duration::from_secs(2));
        assert!(
            read(
                Command::new("/bin/sh").args(["-c", "head -c 131073 /dev/zero"]),
                Duration::from_secs(2)
            )
            .is_err()
        );
    }
}
