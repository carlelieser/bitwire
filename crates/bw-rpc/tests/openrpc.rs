//! `api/bitwire-rpc.json` must match the server's methods; clients and the
//! CLI's command table are generated from it. Run this test with
//! `BITWIRE_BLESS=1` to rewrite it after changing a method.

use std::path::PathBuf;

use serde_json::Value;

fn committed_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/bitwire-rpc.json")
}

#[test]
fn the_committed_document_is_current() {
    let generated = bw_rpc::openrpc_document();
    let path = committed_path();
    if std::env::var_os("BITWIRE_BLESS").is_some() {
        let text = serde_json::to_string_pretty(&generated).expect("serializes") + "\n";
        std::fs::create_dir_all(path.parent().expect("api folder")).expect("create api folder");
        std::fs::write(&path, text).expect("write the document");
    }
    let text = std::fs::read_to_string(&path).expect("api/bitwire-rpc.json exists");
    let committed: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        committed == generated,
        "api/bitwire-rpc.json is stale; rerun the bw-rpc openrpc test with BITWIRE_BLESS=1"
    );
}

#[test]
fn every_method_names_its_scope_and_result() {
    let document = bw_rpc::openrpc_document();
    let methods = document["methods"].as_array().expect("methods");

    assert!(methods.iter().any(|method| method["name"] == "job.add"));
    assert_eq!(
        document["x-notifications"]
            .as_array()
            .expect("notifications")
            .len(),
        8
    );
    for method in methods {
        assert!(method["x-scope"].is_string(), "{} has no scope", method["name"]);
        assert!(
            method["result"]["schema"].is_object(),
            "{} has no result",
            method["name"]
        );
    }
}
