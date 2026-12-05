mod cli;
mod mcp;

use std::process::ExitCode;

fn main() -> ExitCode {
    match cli::run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("crgp: {e:#}");
            ExitCode::from(2)
        }
    }
}
