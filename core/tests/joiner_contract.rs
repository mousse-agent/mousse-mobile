use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use mousse_net_core::pairing::Ticket;
use serde_json::Value;

fn cargo() -> Command {
    Command::new(env!("CARGO"))
}

fn successful(output: Output, operation: &str) -> Vec<u8> {
    assert!(
        output.status.success(),
        "{operation} failed ({})\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    output.stdout
}

fn pinned_engine(metadata: &Value) -> &Path {
    let graph = &metadata["resolve"];
    let mobile = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["id"] == graph["root"])
        .expect("mobile core in Cargo dependency graph");
    let engine = mobile["deps"]
        .as_array()
        .unwrap()
        .iter()
        .find(|dep| dep["name"] == "mousse_net_core")
        .expect("mobile's mousse-net-core dependency");
    let package = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|package| package["id"] == engine["pkg"])
        .expect("resolved mousse-net-core package");
    Path::new(package["manifest_path"].as_str().unwrap())
}

#[test]
fn joiner_wire_contract() {
    let metadata = successful(
        cargo()
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["metadata", "--format-version=1", "--locked"])
            .output()
            .expect("run cargo metadata"),
        "cargo metadata",
    );
    let metadata: Value = serde_json::from_slice(&metadata).expect("Cargo metadata JSON");
    let engine = pinned_engine(&metadata);
    let workspace = engine.ancestors().nth(3).expect("mousse-net workspace");
    let target =
        PathBuf::from(metadata["target_directory"].as_str().unwrap()).join("joiner-contracts");

    let fixture = std::fs::read(workspace.join("spec/vectors/ticket.json"))
        .expect("read pinned ticket vectors");
    let tickets: Value = serde_json::from_slice(&fixture).expect("ticket vectors JSON");
    for case in ["valid", "valid_in_person"] {
        let fragment = tickets[case]["fragment"].as_str().expect("ticket fragment");
        // Plant an off-by-one at the decoder input boundary for the control run.
        let input = if std::env::var_os("MOUSSE_M1_BREAK_TICKET_DECODE").is_some() {
            &fragment[..fragment.len() - 1]
        } else {
            fragment
        };
        assert!(
            Ticket::from_fragment(input).is_ok_and(|ticket| ticket.to_fragment() == fragment),
            "ticket decode/round-trip failed for {case}"
        );
    }

    // Cargo does not run dependency test targets. Reuse the harness from the
    // resolved checkout with a separate target directory to avoid the outer lock.
    let names = [
        "tickets",
        "direct_codes",
        "pairing_e2e_vectors",
        "vectors::direct_joiner::direct_joiner_sequences_hold",
    ];
    let stdout = successful(
        cargo()
            .current_dir(workspace)
            .env_remove("MOUSSE_NET_WRITE_VECTORS")
            .args(["test", "--locked", "-p", "mousse-net-core", "--target-dir"])
            .arg(target)
            .args([
                "--lib",
                "--test",
                "vectors",
                "--test",
                "pairing_e2e",
                "--",
                "--exact",
            ])
            .args(names)
            .output()
            .expect("run pinned mousse-net contract tests"),
        "pinned mousse-net contract tests",
    );
    let report = String::from_utf8_lossy(&stdout);
    for name in names {
        assert!(
            report
                .lines()
                .any(|line| line == format!("test {name} ... ok")),
            "pinned mousse-net harness did not pass {name}"
        );
    }
}
