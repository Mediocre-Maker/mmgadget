//! Binary entrypoint for `mmgadget`.

#![forbid(unsafe_code)]

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let outcome = mmgadget_cli::run_cli(&args);

    if !outcome.stderr.is_empty() {
        eprintln!("{}", outcome.stderr.trim_end());
    }
    if !outcome.stdout.is_empty() {
        println!("{}", outcome.stdout);
    }

    let code = u8::try_from(outcome.exit_code).unwrap_or(1);
    ExitCode::from(code)
}
