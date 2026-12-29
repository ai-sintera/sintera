//! Operator command-line interface.

use std::ffi::OsString;
use std::path::PathBuf;

use sintera_api::{ExecuteLocalRequest, execute};

fn main() {
    std::process::exit(run(std::env::args_os().skip(1).collect()));
}

fn run(arguments: Vec<OsString>) -> i32 {
    let Some(command) = arguments.first().and_then(|value| value.to_str()) else {
        eprintln!("usage: sintera execute --repository <path> --brief <text> --wait");
        return 2;
    };
    match command {
        "execute" => execute_command(&arguments[1..]),
        "run" => {
            eprintln!(
                "sintera run requires the final verification path assigned to T030.2; use sintera execute for the T020 local fixture"
            );
            4
        }
        "status" | "pause" | "resume" | "cancel" | "skill" => {
            eprintln!("this operator command belongs to a later runtime task");
            4
        }
        _ => {
            eprintln!("unknown command; expected execute");
            2
        }
    }
}

fn execute_command(arguments: &[OsString]) -> i32 {
    let mut repository: Option<PathBuf> = None;
    let mut brief: Option<String> = None;
    let mut wait = false;
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].to_str() {
            Some("--wait") if !wait => {
                wait = true;
                index += 1;
            }
            Some("--repository") if repository.is_none() && index + 1 < arguments.len() => {
                repository = Some(PathBuf::from(&arguments[index + 1]));
                index += 2;
            }
            Some("--brief") if brief.is_none() && index + 1 < arguments.len() => {
                let Some(value) = arguments[index + 1].to_str() else {
                    eprintln!("--brief must be valid UTF-8");
                    return 2;
                };
                brief = Some(value.to_owned());
                index += 2;
            }
            _ => {
                eprintln!("invalid or duplicate execute option");
                return 2;
            }
        }
    }
    let (Some(repository), Some(brief), true) = (repository, brief, wait) else {
        eprintln!("usage: sintera execute --repository <path> --brief <text> --wait");
        return 2;
    };
    match execute(ExecuteLocalRequest {
        repository,
        brief,
        wait,
    }) {
        Ok(outcome) => {
            match serde_json::to_string_pretty(&outcome.run) {
                Ok(json) => println!("{json}"),
                Err(_) => {
                    eprintln!("execution_failed: run projection could not be serialized");
                    return 4;
                }
            }
            eprintln!(
                "execution reached verifying; final verification remains pending in T030.2; artifacts: {}",
                outcome.artifact_paths[0].parent().unwrap().display()
            );
            0
        }
        Err(error) => {
            eprintln!("{error}");
            error.exit_code()
        }
    }
}
