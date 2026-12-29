use std::io::{Read, Write};
use std::time::Duration;

use sintera_domain::TaskRole;
use sintera_providers::{
    DeterministicProvider, Provider, ProviderMessage, ProviderMessageRole, ProviderRequest,
    ProviderResponse,
};

#[allow(clippy::zombie_processes)] // The orphan fixture tests that the adapter kills its process group.
fn main() {
    let mut input = String::new();
    if std::io::stdin()
        .take(128 * 1024)
        .read_to_string(&mut input)
        .is_err()
    {
        std::process::exit(2);
    }
    let Ok(request) = ProviderRequest::from_json(&input) else {
        std::process::exit(2);
    };
    match request.brief.as_str() {
        "fixture:malformed" => emit("not-json"),
        "fixture:unknown-version" => {
            let response = ProviderResponse {
                schema_version: "2.0".to_owned(),
                messages: vec![],
                writes: vec![],
                review: None,
            };
            emit(&serde_json::to_string(&response).unwrap());
        }
        "fixture:large" => {
            let response = ProviderResponse {
                schema_version: "1.0".to_owned(),
                messages: vec![ProviderMessage {
                    role: ProviderMessageRole::Assistant,
                    content: "x".repeat(128 * 1024),
                    tool_call_id: None,
                }],
                writes: vec![],
                review: None,
            };
            emit(&serde_json::to_string(&response).unwrap());
        }
        "fixture:nonzero" => std::process::exit(7),
        "fixture:sleep" => {
            std::thread::sleep(Duration::from_secs(60));
        }
        "fixture:tree" => {
            let mut child = std::process::Command::new("/bin/sleep")
                .arg("60")
                .spawn()
                .unwrap();
            std::fs::write("descendant.pid", child.id().to_string()).unwrap();
            std::thread::sleep(Duration::from_secs(60));
            let _ = child.wait();
        }
        "fixture:orphan" => {
            let child = std::process::Command::new("/bin/sleep")
                .arg("2")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::inherit())
                .stderr(std::process::Stdio::inherit())
                .spawn()
                .unwrap();
            std::fs::write("descendant.pid", child.id().to_string()).unwrap();
            let response = DeterministicProvider::new()
                .execute(&request, &std::env::current_dir().unwrap())
                .unwrap();
            emit(&serde_json::to_string(&response).unwrap());
        }
        "fixture:env" => {
            let mut response = DeterministicProvider::new()
                .execute(&request, &std::env::current_dir().unwrap())
                .unwrap();
            response.messages[0].content =
                if std::env::var_os("SINTERA_PROVIDER_TEST_CANARY").is_some() {
                    "environment-leaked".to_owned()
                } else {
                    "environment-absent".to_owned()
                };
            emit(&serde_json::to_string(&response).unwrap());
        }
        _ => {
            if request.role == TaskRole::Evaluator {
                std::process::exit(2);
            }
            let response = DeterministicProvider::new()
                .execute(&request, &std::env::current_dir().unwrap())
                .unwrap();
            emit(&serde_json::to_string(&response).unwrap());
        }
    }
}

fn emit(output: &str) {
    let mut stdout = std::io::stdout().lock();
    writeln!(stdout, "{output}").unwrap();
    stdout.flush().unwrap();
}
