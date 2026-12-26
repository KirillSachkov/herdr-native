use anyhow::{Result, bail};
use engine::Home;
use engine::engine::{Limits, run};

fn main() -> Result<()> {
    let mut args = std::env::args();
    let name = args.next().unwrap_or_default();
    engine::kit::dispatch(&name);
    if std::path::Path::new(&name)
        .file_name()
        .is_some_and(|n| n == "kit")
    {
        return engine::kit::run(args.collect());
    }
    if args.next().as_deref() == Some("kit") {
        return engine::kit::run(args.collect());
    }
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
    match args.as_slice() {
        [] | ["engine"] => run(Home::find()?, Limits::from_env()),
        ["terminal", rest @ ..] => engine::terminal::run(rest),
        ["lang", rest @ ..] => engine::language::run(rest),
        ["host", id] => engine::host::run(&Home::find()?, id),
        _ => bail!("herdr-native-engine [engine | host <id> | kit [command] | lang [auto|en|ru]]"),
    }
}
