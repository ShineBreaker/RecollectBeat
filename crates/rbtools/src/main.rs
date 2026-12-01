//! Development tools for RecollectBeat.

use std::path::Path;
use std::process::ExitCode;

use rbtools::commands;

fn usage() -> &'static str {
    "usage: rbtools <command>\n\
     \n     ply2json <in.ply> <out.json>     convert one arcade chart, validated\n     verify <chart.json>              parse and validate a community chart\n     golden <in.ply> <chart.json>     compare a chart JSON against its .ply\n     batch <src-dir> <out-dir>        convert every .ply below src-dir\n     stats <dir> [--ply]              coverage report over .json (or .ply) files\n"
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("ply2json") if args.len() == 3 => {
            commands::ply2json(Path::new(&args[1]), Path::new(&args[2]))
        }
        Some("verify") if args.len() == 2 => commands::verify(Path::new(&args[1])),
        Some("golden") if args.len() == 3 => {
            commands::golden(Path::new(&args[1]), Path::new(&args[2]))
        }
        Some("batch") if args.len() == 3 => {
            commands::batch(Path::new(&args[1]), Path::new(&args[2]))
        }
        Some("stats") if args.len() == 2 || args.len() == 3 => commands::stats(
            Path::new(&args[1]),
            args.get(2).map(String::as_str) == Some("--ply"),
        ),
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
