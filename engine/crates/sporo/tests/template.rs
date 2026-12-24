use std::{fs, process::Command};

/// AC-M1-10. An unknown format and changed bytes are refused.
#[test]
fn template_refusals() {
    let root = std::env::temp_dir().join(format!("sporo-template-{}", std::process::id()));
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    fs::create_dir_all(&root).unwrap();
    let run = |text: &str| {
        fs::write(root.join("template.toml"), text).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_sporo"))
            .args(["template", "test"])
            .arg(&root)
            .output()
            .unwrap();
        assert!(!result.status.success());
        String::from_utf8(result.stderr).unwrap()
    };
    let version = run("format=99");
    fs::write(root.join("number-tuning.wasm"), b"changed").unwrap();
    let hash = run(include_str!("../../sporo-grow/tests/manifest.toml"));
    fs::remove_dir_all(root).unwrap();
    assert!(
        version.contains("SP0064 unknown template format 99"),
        "{version}"
    );
    assert!(hash.contains("SP0064 template sha256 mismatch"), "{hash}");
}

/// AC-M1-10. The number-tuning template stays under its line limit and is compiled once.
#[test]
fn real_template() {
    let result = Command::new(env!("CARGO_BIN_EXE_sporo"))
        .args(["template", "test"])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../templates/number-tuning"
        ))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("one compile")
    );
}
