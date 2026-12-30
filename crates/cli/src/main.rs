//! Operator command-line interface.

use std::ffi::OsString;
use std::path::PathBuf;

use sintera_api::{ExecuteLocalRequest, RunState, execute, run};

fn main() {
    std::process::exit(dispatch(std::env::args_os().skip(1).collect()));
}

fn dispatch(arguments: Vec<OsString>) -> i32 {
    let Some(command) = arguments.first().and_then(|value| value.to_str()) else {
        eprintln!("usage: sintera execute|run --repository <path> --brief <text> [--wait]");
        return 2;
    };
    match command {
        "execute" => execute_command(&arguments[1..]),
        "run" => run_command(&arguments[1..]),
        "status" | "pause" | "resume" | "cancel" | "skill" => {
            eprintln!("this operator command belongs to a later runtime task");
            4
        }
        _ => {
            eprintln!("unknown command; expected execute or run");
            2
        }
    }
}

fn execute_command(arguments: &[OsString]) -> i32 {
    let request = match parse_local(arguments, "execute", true) {
        Ok(request) => request,
        Err(code) => return code,
    };
    match execute(request) {
        Ok(outcome) => {
            match serde_json::to_string_pretty(&outcome.run) {
                Ok(json) => println!("{json}"),
                Err(_) => {
                    eprintln!("execution_failed: run projection could not be serialized");
                    return 4;
                }
            }
            eprintln!(
                "execution reached verifying without final acceptance; artifacts: {}",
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

fn run_command(arguments: &[OsString]) -> i32 {
    let request = match parse_local(arguments, "run", false) {
        Ok(request) => request,
        Err(code) => return code,
    };
    match run(request) {
        Ok(outcome) => {
            let finalization = outcome.finalization;
            match serde_json::to_string_pretty(&finalization.run) {
                Ok(json) => println!("{json}"),
                Err(_) => {
                    eprintln!("execution_failed: terminal run projection could not be serialized");
                    return 4;
                }
            }
            match finalization.run.state {
                RunState::Completed => {
                    eprintln!(
                        "verified evidence: {}",
                        finalization.evidence_path.display()
                    );
                    0
                }
                RunState::Failed => {
                    eprintln!(
                        "verification failed; preserved evidence: {}",
                        finalization.evidence_path.display()
                    );
                    4
                }
                _ => {
                    eprintln!("verification did not produce a terminal decision");
                    4
                }
            }
        }
        Err(error) => {
            eprintln!("{error}");
            error.exit_code()
        }
    }
}

fn parse_local(
    arguments: &[OsString],
    command: &str,
    wait_required: bool,
) -> Result<ExecuteLocalRequest, i32> {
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
                    return Err(2);
                };
                brief = Some(value.to_owned());
                index += 2;
            }
            _ => {
                eprintln!("invalid or duplicate {command} option");
                return Err(2);
            }
        }
    }
    let (Some(repository), Some(brief)) = (repository, brief) else {
        eprintln!("usage: sintera {command} --repository <path> --brief <text> [--wait]");
        return Err(2);
    };
    if wait_required && !wait {
        eprintln!("usage: sintera execute --repository <path> --brief <text> --wait");
        return Err(2);
    }
    Ok(ExecuteLocalRequest {
        repository,
        brief,
        wait,
    })
}
