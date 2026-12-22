//! Cargo builds only this package's executables for its tests. Build the promotion runner next to them.
use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};

pub fn runner() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let cli = Path::new(env!("CARGO_BIN_EXE_sporo"));
        let dir = cli.parent().unwrap();
        // A profile's directory is its name, except that dev and test share "debug".
        let profile = match dir.file_name().unwrap().to_str().unwrap() {
            "debug" => "test",
            other => other,
        };
        let out = Command::new(env!("CARGO"))
            .args(["build", "--quiet", "--offline", "--locked"])
            .args(["--package", "sporo-judge-runner", "--profile", profile])
            .arg("--target-dir")
            .arg(dir.parent().unwrap())
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let path = dir.join(format!(
            "sporo-judge-runner{}",
            std::env::consts::EXE_SUFFIX
        ));
        assert!(path.is_file(), "missing {}", path.display());
        path
    })
}
