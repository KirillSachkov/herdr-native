use anyhow::{Result, bail};
use engine::engine::{Limits, run};
use engine::home::Home;

fn main() -> Result<()> {
    #[cfg(target_os = "macos")]
    if std::env::var_os(engine::THRIFT).is_none() {
        use std::os::unix::process::CommandExt;
        let mut again = std::process::Command::new(std::env::current_exe()?);
        // The same process goes on. Comes back only if that failed: go on as it is.
        let _ = again
            .args(std::env::args_os().skip(1))
            .env(engine::THRIFT, "1")
            .exec();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] | ["engine"] => run(Home::find()?, Limits::from_env()),
        ["host", id] => engine::host::run(&Home::find()?, id),
        _ => bail!("herdr-native-engine [engine | host <id>]"),
    }
}
