use anyhow::{Result, bail};
use engine::engine::{Limits, run};
use engine::home::Home;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        [] | ["engine"] => run(Home::find()?, Limits::from_env()),
        ["host", id] => engine::host::run(&Home::find()?, id),
        _ => bail!("herdr-native-engine [engine | host <id>]"),
    }
}
