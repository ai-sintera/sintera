//! Operator command-line interface.

use std::ffi::OsString;
use std::path::PathBuf;

use sintera_api::{
    ApiError, ExecuteLocalRequest, ProviderSelection, Run, RunState, SkillManifest, execute, run,
    run_real, skill_promote, skill_rollback,
};

fn main() {
    std::process::exit(dispatch(std::env::args_os().skip(1).collect()));
}

fn dispatch(arguments: Vec<OsString>) -> i32 {
    let Some(command) = arguments.first().and_then(|value| value.to_str()) else {
        eprintln!(
            "usage: sintera execute --repository <path> --brief <text> --wait; sintera run --repository <path> --brief <text> [--provider openai --config <run-configuration.json>] [--wait]; sintera skill promote|rollback ..."
        );
        return 2;
    };
    match command {
        "execute" => execute_command(&arguments[1..]),
        "run" => run_command(&arguments[1..]),
        "skill" => skill_command(&arguments[1..]),
        "status" | "pause" | "resume" | "cancel" => {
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
    if matches!(&request.provider, ProviderSelection::OpenAi { .. }) {
        return match run_real(request) {
            Ok(outcome) => report_terminal(
                &outcome.finalization.run,
                &outcome.finalization.evidence_path,
            ),
            Err(error) => report_error(error),
        };
    }
    match run(request) {
        Ok(outcome) => report_terminal(
            &outcome.finalization.run,
            &outcome.finalization.evidence_path,
        ),
        Err(error) => report_error(error),
    }
}

fn report_terminal(run: &Run, evidence_path: &std::path::Path) -> i32 {
    match serde_json::to_string_pretty(run) {
        Ok(json) => println!("{json}"),
        Err(_) => {
            eprintln!("execution_failed: terminal run projection could not be serialized");
            return 4;
        }
    }
    match run.state {
        RunState::Completed => {
            eprintln!("verified evidence: {}", evidence_path.display());
            0
        }
        RunState::Failed => {
            eprintln!(
                "verification failed; preserved evidence: {}",
                evidence_path.display()
            );
            4
        }
        _ => {
            eprintln!("verification did not produce a terminal decision");
            4
        }
    }
}

fn report_error(error: ApiError) -> i32 {
    eprintln!("{error}");
    error.exit_code()
}

fn skill_command(arguments: &[OsString]) -> i32 {
    let Some(command) = arguments.first().and_then(|value| value.to_str()) else {
        eprintln!(
            "usage: sintera skill promote <experiment-id> [--json]; sintera skill rollback <skill-id> --to <version-id> [--json]"
        );
        return 2;
    };
    match command {
        "promote" => skill_promote_command(&arguments[1..]),
        "rollback" => skill_rollback_command(&arguments[1..]),
        _ => {
            eprintln!("unknown skill command; expected promote or rollback");
            2
        }
    }
}

fn skill_promote_command(arguments: &[OsString]) -> i32 {
    let mut experiment_id: Option<String> = None;
    let mut json_seen = false;
    for argument in arguments {
        match argument.to_str() {
            Some("--json") if !json_seen => json_seen = true,
            Some(value) if !value.starts_with("--") && experiment_id.is_none() => {
                experiment_id = Some(value.to_owned());
            }
            _ => {
                eprintln!("usage: sintera skill promote <experiment-id> [--json]");
                return 2;
            }
        }
    }
    let Some(experiment_id) = experiment_id else {
        eprintln!("usage: sintera skill promote <experiment-id> [--json]");
        return 2;
    };
    if experiment_id.trim().is_empty() {
        eprintln!("experiment identifier must be nonempty");
        return 2;
    }
    let repository = match std::env::current_dir() {
        Ok(repository) => repository,
        Err(_) => {
            eprintln!("execution_failed: current repository is unavailable");
            return 4;
        }
    };
    print_skill_result(skill_promote(repository, &experiment_id))
}

fn skill_rollback_command(arguments: &[OsString]) -> i32 {
    let mut skill_id: Option<String> = None;
    let mut target_version_id: Option<String> = None;
    let mut json_seen = false;
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].to_str() {
            Some("--json") if !json_seen => {
                json_seen = true;
                index += 1;
            }
            Some("--to") if target_version_id.is_none() && index + 1 < arguments.len() => {
                let Some(value) = arguments[index + 1].to_str() else {
                    eprintln!("--to must be valid UTF-8");
                    return 2;
                };
                target_version_id = Some(value.to_owned());
                index += 2;
            }
            Some(value) if !value.starts_with("--") && skill_id.is_none() => {
                skill_id = Some(value.to_owned());
                index += 1;
            }
            _ => {
                eprintln!("usage: sintera skill rollback <skill-id> --to <version-id> [--json]");
                return 2;
            }
        }
    }
    let (Some(skill_id), Some(target_version_id)) = (skill_id, target_version_id) else {
        eprintln!("usage: sintera skill rollback <skill-id> --to <version-id> [--json]");
        return 2;
    };
    if skill_id.trim().is_empty() || target_version_id.trim().is_empty() {
        eprintln!("skill and rollback target identifiers must be nonempty");
        return 2;
    }
    let repository = match std::env::current_dir() {
        Ok(repository) => repository,
        Err(_) => {
            eprintln!("execution_failed: current repository is unavailable");
            return 4;
        }
    };
    print_skill_result(skill_rollback(repository, &skill_id, &target_version_id))
}

fn print_skill_result(result: Result<SkillManifest, ApiError>) -> i32 {
    match result {
        Ok(manifest) => match serde_json::to_string_pretty(&manifest) {
            Ok(json) => {
                println!("{json}");
                0
            }
            Err(_) => {
                eprintln!("execution_failed: skill manifest could not be serialized");
                4
            }
        },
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
    let mut provider: Option<String> = None;
    let mut configuration: Option<PathBuf> = None;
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
            Some("--provider") if provider.is_none() && index + 1 < arguments.len() => {
                let Some(value) = arguments[index + 1].to_str() else {
                    eprintln!("--provider must be valid UTF-8");
                    return Err(2);
                };
                provider = Some(value.to_owned());
                index += 2;
            }
            Some("--config") if configuration.is_none() && index + 1 < arguments.len() => {
                configuration = Some(PathBuf::from(&arguments[index + 1]));
                index += 2;
            }
            _ => {
                eprintln!("invalid or duplicate {command} option");
                return Err(2);
            }
        }
    }
    let (Some(repository), Some(brief)) = (repository, brief) else {
        eprintln!(
            "usage: sintera {command} --repository <path> --brief <text> [--provider openai --config <run-configuration.json>] [--wait]"
        );
        return Err(2);
    };
    if wait_required && !wait {
        eprintln!("usage: sintera execute --repository <path> --brief <text> --wait");
        return Err(2);
    }
    let provider = match (provider.as_deref(), configuration, command) {
        (None, None, "run") => ProviderSelection::DeterministicFixture,
        (None, None, "execute") => ProviderSelection::DeterministicFixture,
        (Some("openai"), Some(configuration), "run") => ProviderSelection::OpenAi { configuration },
        _ => {
            eprintln!(
                "provider_not_configured: run requires either no provider flags for the legacy fixture or --provider openai --config <run-configuration.json>"
            );
            return Err(3);
        }
    };
    Ok(ExecuteLocalRequest {
        repository,
        brief,
        wait,
        provider,
    })
}
