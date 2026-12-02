//! Test-only process interface for the pinned contract verifier.
use serde_json::Value;
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn run(action: &str, args: &[&str], input: Option<&Value>) -> Result<Value, String> {
    let binary = std::env::var_os("CONTRACT_CLI").expect("set CONTRACT_CLI for api-contract-tests");
    let spec = std::env::var_os("MARREQ_TEST_OPENAPI")
        .expect("set MARREQ_TEST_OPENAPI for api-contract-tests");
    let mut child = Command::new(binary)
        .arg(action)
        .arg("--spec")
        .arg(spec)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .spawn()
        .expect("start contract verifier");
    if let Some(input) = input {
        let mut stdin = child.stdin.take().unwrap();
        stdin
            .write_all(input.to_string().as_bytes())
            .expect("write contract test input");
    }
    let output = child
        .wait_with_output()
        .expect("wait for contract verifier");
    let result: Value =
        serde_json::from_slice(&output.stdout).expect("verifier produced invalid JSON");
    if output.status.success() {
        Ok(result)
    } else {
        Err(result["error"]
            .as_str()
            .expect("verifier error without diagnostic")
            .to_owned())
    }
}
