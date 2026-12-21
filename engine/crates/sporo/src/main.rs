mod habitat;
use sporo_plan::{Error, HELP, manifest, project, setup};
use std::{env, fs, path::Path, process::ExitCode};
fn read(p: &Path) -> Result<Vec<u8>, String> {
    fs::read(p).map_err(|e| format!("{}:1: SP0004 {e}", p.display()))
}
fn diagnostic(p: &Path, e: Error) -> String {
    format!("{}:{}: {} {}", p.display(), e.line, e.code, e.message)
}
fn run(args: &[std::ffi::OsString]) -> Result<(), String> {
    let usage = || format!("sporo:1: SP0005 {}", HELP[4].1);
    if let [cmd, code] = args
        && cmd == "explain"
    {
        let (_, help) = HELP
            .iter()
            .find(|x| Some(x.0) == code.to_str())
            .ok_or_else(usage)?;
        println!("{help}");
        return Ok(());
    }
    let [cmd, action, file, rest @ ..] = args else {
        return Err(usage());
    };
    let cases = if cmd == "habitat" && action == "check" {
        match rest {
            [] => return Err(format!("sporo:1: SP0049 {}", HELP[48].1)),
            [flag, path] if flag == "--cases" => Some(Path::new(path)),
            _ => return Err(usage()),
        }
    } else if cmd == "plan" && matches!(action.to_str(), Some("check" | "show")) && rest.is_empty()
    {
        None
    } else {
        return Err(usage());
    };
    let file = file
        .to_str()
        .ok_or("sporo:1: SP0006 setup path must be UTF-8")?;
    let resolved = Path::new(file)
        .canonicalize()
        .map_err(|e| format!("{file}:1: SP0004 {e}"))?;
    let path = resolved.as_path();
    let dir = path.parent().unwrap_or(path);
    let root = dir
        .ancestors()
        .find(|p| p.join("sporo-project.toml").is_file())
        .ok_or_else(|| format!("{file}:1: SP0007 missing sporo-project.toml"))?;
    let marker = root.join("sporo-project.toml");
    project(&read(&marker)?).map_err(|e| diagnostic(&marker, e))?;
    let input = setup(&read(path)?).map_err(|e| diagnostic(path, e))?;
    let sim = root
        .join("habitats")
        .join(format!("{}.sim.toml", input.simulator()));
    let m = manifest(&read(&sim)?, input.simulator()).map_err(|e| diagnostic(&sim, e))?;
    let baseline_path = root.join(input.baseline());
    if cases.is_some()
        && sporo_habitat::is_promotion(root, &baseline_path).map_err(|e| format!("SP0004 {e}"))?
    {
        return Err("SP0050 promotion baseline refused".into());
    }
    let baseline = read(&baseline_path)?;
    let plan = input
        .compile(&m, &baseline)
        .map_err(|e| diagnostic(path, e))?;
    if let Some(cases) = cases {
        return habitat::check(root, cases, &m, &baseline, plan.bytes());
    }
    if action == "show" {
        println!("{}", String::from_utf8_lossy(plan.bytes()))
    }
    println!("plan_hash {}", plan.plan_hash().0);
    Ok(())
}
fn main() -> ExitCode {
    match run(&env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
