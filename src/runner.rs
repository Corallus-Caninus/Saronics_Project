use std::io::{self, BufRead, Write};

use crate::engine::Engine;

pub fn run<R: BufRead, W: Write>(
    mut input: R,
    mut output: W,
    mut engine: Engine,
) -> io::Result<()> {
    let mut line = String::new();

    loop {
        line.clear();
        let bytes = input.read_line(&mut line)?;
        if bytes == 0 {
            break;
        }
        if line.trim().is_empty() {
            continue;
        }

        let response = engine.handle_line(&line);
        let json = serde_json::to_string(&response).map_err(io::Error::other)?;
        writeln!(output, "{json}")?;
        output.flush()?;
    }

    Ok(())
}
