mod fossil;
mod habitat;
mod inputs;
mod inspect;
mod judge;
mod promotion;
mod search;
mod workers;
use sporo_plan::{Error, HELP, language_setup, manifest, project, setup, shown};
use std::{env, fs, path::Path, process::ExitCode};
fn store_message(e: sporo_core::store::Error) -> String {
    match e {
        sporo_core::store::Error::UnknownLayout(version) => format!(
            "unsupported store layout {version}, expected layout {}. Use a new store.",
            sporo_core::store::Layout::V2 as i64
        ),
        other => format!("{other:?}"),
    }
}

#[test]
fn old_store_diagnostic() {
    // AC-M1-36. All commands opening a store share this message.
    assert_eq!(
        store_message(sporo_core::store::Error::UnknownLayout(1)),
        "unsupported store layout 1, expected layout 2. Use a new store."
    );
}

fn read(p: &Path) -> Result<Vec<u8>, String> {
    fs::read(p).map_err(|e| format!("{}:1: SP0004 {e}", p.display()))
}
fn diagnostic(p: &Path, e: Error) -> String {
    format!("{}:{}: {} {}", p.display(), e.line, e.code, e.message)
}
fn project_root<'a>(dir: &'a Path, file: &str) -> Result<&'a Path, String> {
    let root = dir
        .ancestors()
        .find(|p| p.join("sporo-project.toml").is_file())
        .ok_or_else(|| format!("{file}:1: SP0007 missing sporo-project.toml"))?;
    let marker = root.join("sporo-project.toml");
    project(&read(&marker)?).map_err(|e| diagnostic(&marker, e))?;
    Ok(root)
}

fn run(args: &[std::ffi::OsString]) -> Result<(), String> {
    if let [cmd, sub, dir] = args
        && cmd == "template"
        && sub == "test"
    {
        let count = sporo_grow::test_template(Path::new(dir))?;
        println!("template passed ({count} lines, one compile)");
        return Ok(());
    }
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
    if let [cmd, action, file, rest @ ..] = args
        && cmd == "fossil"
    {
        return match (action.to_str(), rest) {
            (Some("check"), []) => fossil::check(Path::new(file)),
            (Some("export"), [bundle]) => fossil::export(Path::new(file), Path::new(bundle)),
            _ => Err(usage()),
        };
    }
    if let [cmd, rest @ ..] = args {
        match (cmd.to_str(), rest) {
            (Some("why"), [cand]) => return inspect::why(cand, None),
            (Some("why"), [cand, path]) => return inspect::why(cand, Some(path)),
            (Some("diff"), [right]) => return inspect::diff(None, right),
            (Some("diff"), [left, right]) => return inspect::diff(Some(left), right),
            (Some("debug"), [cand]) => return inspect::debug(cand, None),
            (Some("debug"), [cand, case]) => return inspect::debug(cand, Some(case)),
            (Some("why" | "diff" | "debug"), _) => return Err(usage()),
            _ => (),
        }
    }
    if let [cmd, action, id] = args
        && cmd == "run"
        && action == "abandon"
    {
        let cwd = env::current_dir().map_err(|e| format!("sporo:1: SP0004 {e}"))?;
        return search::abandon(project_root(&cwd, "sporo")?, id);
    }
    if let [cmd, file, rest @ ..] = args
        && cmd == "run"
    {
        let workers = match rest {
            [] => workers::default_count(),
            [flag, n] if flag == "--workers" => n
                .to_str()
                .and_then(|n| n.parse().ok())
                .ok_or("sporo:1: SP0069 invalid worker count")?,
            _ => return Err(usage()),
        };
        return with_setup(file, Command::Run(workers));
    }
    let [cmd, action, file, rest @ ..] = args else {
        return Err(usage());
    };
    if cmd == "promotion" && action == "import-log" && rest.is_empty() {
        let cwd = env::current_dir().map_err(|e| format!("sporo:1: SP0004 {e}"))?;
        return promotion::import(project_root(&cwd, "sporo")?, Path::new(file));
    }
    if cmd == "inputs" && action == "import" && file == "--split" {
        let [split, path] = rest else {
            return Err(usage());
        };
        let split = match split.to_str() {
            Some("train") => sporo_core::store::Split::Train,
            Some("promotion") => sporo_core::store::Split::Promotion,
            _ => return Err(usage()),
        };
        let cwd = env::current_dir().map_err(|e| format!("sporo:1: SP0004 {e}"))?;
        return inputs::import(project_root(&cwd, "sporo")?, Path::new(path), split);
    }
    let checking = cmd == "habitat" && action == "check";
    let cases = if checking {
        match rest {
            [] => None,
            [flag, path] if flag == "--cases" => Some(Path::new(path)),
            _ => return Err(usage()),
        }
    } else if cmd == "plan" && matches!(action.to_str(), Some("check" | "show")) && rest.is_empty()
    {
        None
    } else {
        return Err(usage());
    };
    let command = if checking {
        Command::Check(cases)
    } else if action == "show" {
        Command::Show
    } else {
        Command::Plan
    };
    with_setup(file, command)
}

enum Command<'a> {
    Check(Option<&'a Path>),
    Run(std::num::NonZeroUsize),
    Plan,
    Show,
}

fn with_setup(file: &std::ffi::OsStr, command: Command) -> Result<(), String> {
    let file = file
        .to_str()
        .ok_or("sporo:1: SP0006 setup path must be UTF-8")?;
    let resolved = Path::new(file)
        .canonicalize()
        .map_err(|e| format!("{file}:1: SP0004 {e}"))?;
    let path = resolved.as_path();
    let dir = path.parent().unwrap_or(path);
    let root = project_root(dir, file)?;
    // RFC 0004 §7. The resolved file's name alone picks the form.
    let parse = if path.extension().is_some_and(|e| e == "sporo") {
        language_setup
    } else {
        setup
    };
    let input = parse(&read(path)?).map_err(|e| diagnostic(path, e))?;
    // A message shows a language file's text shortened and escaped.
    let quoted = |text: &str| {
        if input.is_language() {
            shown(text)
        } else {
            text.into()
        }
    };
    let sim = root
        .join("habitats")
        .join(format!("{}.sim.toml", input.simulator()));
    // The manifest's path as a message shows it.
    let named = sim.with_file_name(format!("{}.sim.toml", quoted(input.simulator())));
    let sim_bytes = fs::read(&sim).map_err(|e| format!("{}:1: SP0004 {e}", named.display()))?;
    let m = manifest(&sim_bytes, input.simulator()).map_err(|e| diagnostic(&named, e))?;
    let baseline_path = root.join(input.baseline());
    if let Some(source) =
        sporo_habitat::protected_path(root, &baseline_path).map_err(|e| format!("SP0004 {e}"))?
    {
        return Err(format!("SP0050 {source} baseline refused"));
    }
    let shown_path = root.join(quoted(input.baseline()));
    let baseline =
        fs::read(&baseline_path).map_err(|e| format!("{}:1: SP0004 {e}", shown_path.display()))?;
    let plan = input.compile(NUMBER_TUNING, &m, &baseline).map_err(|e| {
        diagnostic(
            if matches!(e.code, "SP0060" | "SP0061" | "SP0062" | "SP0063") {
                &shown_path
            } else {
                path
            },
            e,
        )
    })?;
    if let Command::Check(cases) = command {
        return habitat::check(root, cases, &m, &baseline, &plan);
    }
    if matches!(command, Command::Show) {
        println!("{}", String::from_utf8_lossy(plan.bytes()))
    } else {
        if let Command::Run(workers) = command {
            let sizes = || inputs::check_sizes(root, path, &plan);
            return search::run(
                root,
                input.simulator(),
                &m,
                &baseline,
                &plan,
                workers,
                sizes,
            );
        }
        println!("{}", inputs::check_sizes(root, path, &plan)?);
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

const NUMBER_TUNING: &str = include_str!("../../../../templates/number-tuning/template.toml");
