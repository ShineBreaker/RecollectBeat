//! Development tools for RecollectBeat.

use std::path::Path;
use std::process::ExitCode;

use rbtools::commands;

fn usage() -> &'static str {
    "usage: rbtools <command>\n\
     \n     verify <chart.json>              parse and validate a community chart\n     analyze <chart.json>             print chart features as JSON\n     stats <dir>                      coverage report over .json files\n"
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("verify") if args.len() == 2 => commands::verify(Path::new(&args[1])),
        Some("analyze") if args.len() == 2 => commands::analyze(Path::new(&args[1])),
        Some("stats") if args.len() == 2 => commands::stats(Path::new(&args[1])),
        _ => {
            print!("{}", usage());
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
