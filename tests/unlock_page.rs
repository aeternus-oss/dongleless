//! Runs the unlock expression twice in a fake Connect page under `node`.
//! Each test passes without running anything when `node` is not installed.

use std::process::Command;

use dongleless::connect::UNLOCK_DONGLE_UI;
use serde_json::Value;

const FAKE_PAGE: &str = r#"
var hidden=[{style:{}},{style:{}}];
var document={querySelectorAll:function(selector){return selector===".dongleUpdate"?hidden:[]}};
var hy=__HY__;
var first=__UNLOCK__;
var second=__UNLOCK__;
console.log(JSON.stringify({
  first:first,second:second,
  dongleConnect:hy&&hy.toy?hy.toy.dongleConnect:null,
  version:hy&&hy.toy&&hy.toy.getDongleVersion?hy.toy.getDongleVersion():null,
  hidden:hidden.map(function(e){return e.style.display})
}));
"#;

const CONNECT_WITHOUT_DONGLE: &str = concat!(
    "{toy:{dongleConnect:false,serialPort:{version:null},setConnectToyMethod:function(){},",
    "getDongleVersion:function(){return this.serialPort.version}}}"
);

fn node_is_installed() -> bool {
    Command::new("node").arg("--version").output().is_ok()
}

/// The page state after the unlock ran twice, or `None` when `node` is missing.
fn run_in_fake_page(hy: &str) -> Option<Value> {
    if !node_is_installed() {
        eprintln!("node is not installed: the page expression was not run");
        return None;
    }
    let script = FAKE_PAGE
        .replace("__HY__", hy)
        .replace("__UNLOCK__", UNLOCK_DONGLE_UI);
    let output = Command::new("node")
        .args(["-e", &script])
        .output()
        .expect("node runs");
    assert!(
        output.status.success(),
        "node failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(serde_json::from_slice(&output.stdout).expect("the page prints JSON"))
}

#[test]
fn the_unlock_gives_connect_a_dongle_identity_and_hides_the_overlay() {
    let Some(page) = run_in_fake_page(CONNECT_WITHOUT_DONGLE) else {
        return;
    };

    assert_eq!(page["first"], Value::Bool(true));
    assert_eq!(page["second"], Value::Bool(true));
    assert_eq!(page["dongleConnect"], Value::Bool(true));
    let version = page["version"].as_str().expect("a version string");
    assert_eq!(version.split(';').next(), Some("D:107:AABBCCDDEEFF"));
    assert_eq!(page["hidden"], serde_json::json!(["none", "none"]));
}

#[test]
fn the_unlock_keeps_a_real_dongle_version() {
    let hy = CONNECT_WITHOUT_DONGLE.replace("version:null", r#"version:"D:200:REAL;""#);
    let Some(page) = run_in_fake_page(&hy) else {
        return;
    };

    assert_eq!(page["version"], Value::from("D:200:REAL;"));
}

#[test]
fn the_unlock_reports_false_and_writes_nothing_without_the_features() {
    for hy in [
        "undefined",
        "{}",
        "{toy:{serialPort:{}}}",
        "{toy:{setConnectToyMethod:function(){}}}",
    ] {
        let Some(page) = run_in_fake_page(hy) else {
            return;
        };

        assert_eq!(page["first"], Value::Bool(false), "{hy}");
        assert_eq!(page["hidden"], serde_json::json!([null, null]), "{hy}");
        assert!(
            matches!(
                page.get("dongleConnect"),
                None | Some(Value::Null) | Some(Value::Bool(false))
            ),
            "{hy}"
        );
    }
}
