use std::env;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fleet_sim::config::Config;
use fleet_sim::Engine;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fleet-sim: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let explicit = env::var_os("FLEET_SIM_CONFIG").map(PathBuf::from);
    let default = PathBuf::from("fleet-sim.toml");
    let config_path = explicit.or_else(|| {
        if default.is_file() {
            Some(default)
        } else {
            None
        }
    });

    let (config, base) = match config_path {
        Some(path) => {
            let config = Config::load(&path)?;
            let base = path.parent().unwrap_or(Path::new(".")).to_path_buf();
            (config, base)
        }
        None => (Config::default(), PathBuf::from(".")),
    };

    let history = config.history.build(&base)?;
    let engine = Engine::with_history(history);

    fleet_sim::run(std::io::stdin().lock(), std::io::stdout().lock(), engine)?;

    Ok(())
}
