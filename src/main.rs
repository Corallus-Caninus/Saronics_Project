use std::io::{self, BufRead, BufWriter, Write};

use fleet_sim::Engine;

fn main() {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut engine = Engine::new();
    let mut output = BufWriter::new(stdout.lock());

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                let response = fleet_sim::Response::error(format!("failed to read input: {error}"));
                if write_response(&mut output, &response).is_err() {
                    break;
                }
                continue;
            }
        };

        if line.trim().is_empty() {
            continue;
        }

        let response = engine.handle_line(&line);
        if write_response(&mut output, &response).is_err() {
            break;
        }
    }
}

fn write_response(output: &mut impl Write, response: &fleet_sim::Response) -> io::Result<()> {
    let json = serde_json::to_string(response)?;
    writeln!(output, "{json}")?;
    output.flush()
}
