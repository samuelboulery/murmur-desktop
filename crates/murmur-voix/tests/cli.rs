//! The binary itself, without any model: exit codes, and a stdout that stays
//! empty when the command fails.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_murmur-voix"))
        .args(args)
        .output()
        .expect("murmur-voix runs")
}

#[test]
fn failures_print_nothing_on_stdout() {
    let cases: [(&[&str], i32); 3] = [
        (&[], 2),
        (&["analyse", "--segmentation", "s.onnx", "a.wav"], 2),
        (
            &[
                "analyse",
                "--segmentation",
                "/nowhere/s.onnx",
                "--embedding",
                "/nowhere/e.onnx",
                "/nowhere/a.wav",
            ],
            3,
        ),
    ];
    for (args, code) in cases {
        let output = run(args);
        assert_eq!(output.status.code(), Some(code), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).starts_with("murmur-voix: "),
            "{args:?}"
        );
    }
}

#[test]
fn version_is_one_json_line() {
    let output = run(&["--version"]);
    assert_eq!(output.status.code(), Some(0));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON on stdout");
    assert_eq!(value["version"], env!("CARGO_PKG_VERSION"));
    assert!(value["sherpa_onnx"].is_string());
    assert_eq!(
        output.stdout.iter().filter(|byte| **byte == b'\n').count(),
        1
    );
}
