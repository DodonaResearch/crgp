mod cli;
mod mcp;

use std::process::ExitCode;

fn main() -> ExitCode {
    match cli::run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!(
                "crgp: {}",
                crgp_core::text::escape_terminal(&format!("{e:#}"))
            );
            ExitCode::from(2)
        }
    }
}
