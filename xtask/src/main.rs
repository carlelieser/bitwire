use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask check-layers [--manifest-path <path>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((task, rest)) if task == "check-layers" => run_check_layers(rest),
        _ => usage_error(),
    }
}

fn run_check_layers(args: &[String]) -> ExitCode {
    let Some(manifest) = manifest_path(args) else {
        return usage_error();
    };
    match xtask::check_layers(&manifest) {
        Ok(violations) if violations.is_empty() => {
            println!("check-layers: ok");
            ExitCode::SUCCESS
        }
        Ok(violations) => {
            for violation in &violations {
                eprintln!("check-layers: {violation}");
            }
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("check-layers: {error}");
            ExitCode::FAILURE
        }
    }
}

fn manifest_path(args: &[String]) -> Option<PathBuf> {
    match args {
        [] => Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml")),
        [flag, path] if flag == "--manifest-path" => Some(PathBuf::from(path)),
        _ => None,
    }
}

fn usage_error() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
