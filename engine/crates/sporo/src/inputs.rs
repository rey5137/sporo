//! One JSONL wire format for imported inputs and habitat fixtures (R-M1-03, D-70).
use sporo_core::store::{Error, Split};
use sporo_habitat::{Case, decode};
use sporo_store_fs::{Folder, VaultInbox};
use sporo_store_sqlite::{
    Sqlite,
    inputs::{ImportError, InputBatch, InputRow},
};
use std::path::Path;

fn train_case(line: &[u8], loc: &str) -> Result<Case, String> {
    let invalid = |e| format!("{loc} SP0050 {e}");
    let mut data = decode(line).map_err(|e| invalid(e.to_string()))?;
    let (case, split) = Case::parse_row(&mut data).map_err(invalid)?;
    if let Some(split) = split
        && split != "train"
    {
        return Err(invalid(format!("{} refused split {split}", case.case)));
    }
    Ok(case)
}

fn rows(bytes: &[u8]) -> impl Iterator<Item = (usize, &[u8])> {
    bytes
        .split(|&b| b == b'\n')
        .enumerate()
        .filter(|(_, line)| !line.iter().all(u8::is_ascii_whitespace))
        .map(|(i, line)| (i + 1, line))
}

fn guard_train(root: &Path, path: &Path) -> Result<(), String> {
    if let Some(source) =
        sporo_habitat::protected_path(root, path).map_err(|e| format!("SP0004 {e}"))?
    {
        return Err(format!("SP0050 {source} inputs refused"));
    }
    Ok(())
}

pub fn fixtures(root: &Path, path: &Path) -> Result<Vec<Case>, String> {
    guard_train(root, path)?;
    let db = root.join(".sporo/store.sqlite");
    let store = db
        .try_exists()
        .map_err(|e| format!("SP0004 {e}"))?
        .then(|| Sqlite::open(db))
        .transpose()
        .map_err(store_error)?;
    rows(&super::read(path)?)
        .map(|(n, line)| {
            let loc = format!("{}:{n}:", path.display());
            let case = train_case(line, &loc)?;
            if let Some(store) = &store {
                if store.promotion_case(&case.case).map_err(store_error)? {
                    return Err(format!("{loc} SP0050 promotion case {} refused", case.case));
                }
                for unit in &case.units {
                    if store.promotion_unit(&unit.id).map_err(store_error)? {
                        return Err(format!("{loc} SP0050 promotion unit {} refused", unit.id));
                    }
                }
            }
            Ok(case)
        })
        .collect()
}

fn store_error(e: Error) -> String {
    format!(".sporo:1: SP0004 {}", super::store_message(e))
}

pub fn import(root: &Path, path: &Path, split: Split) -> Result<(), String> {
    let name = path.display();
    let train = split == Split::Train;
    if train {
        guard_train(root, path)?;
    }
    let diagnostic = |e| match e {
        ImportError::Invalid(n, reason) => format!("{name}:{n}: SP0050 {reason}"),
        ImportError::RowSplit(n, id, _) if !train => {
            format!("{name}:{n}: SP0057 {id} refused split")
        }
        ImportError::RowSplit(n, _, _) => format!("{name}:{n}: SP0057 refused split"),
        ImportError::Changed(n, id) => format!("{name}:{n}: SP0054 {id} changed case"),
        ImportError::CaseSplit(n, id) => {
            format!("{name}:{n}: SP0055 {id} case belongs to the other split")
        }
        ImportError::UnitSplit(n, id) => {
            format!("{name}:{n}: SP0056 {id} unit belongs to the other split")
        }
        ImportError::UnitTags(n, id) => format!("{name}:{n}: SP0058 {id} unit tags changed"),
        ImportError::Spent(n, id) => {
            format!("{name}:{n}: SP0059 {id} row of a tested set or with a claimed unit")
        }
        ImportError::Store(e) => store_error(e),
    };
    let mut cases = InputBatch::new(split.clone());
    let mut count = 0;
    for (n, line) in rows(&super::read(path)?) {
        cases
            .add(InputRow::new(n, line).map_err(|e| {
                // Structural validation can fail before the batch checks split ownership.
                if train && decode(line).is_ok_and(|v| v.get("split").is_some_and(|s| s != "train"))
                {
                    format!("{name}:{n}: SP0057 refused split")
                } else {
                    diagnostic(e)
                }
            })?)
            .map_err(diagnostic)?;
        count += 1;
    }
    let dir = root.join(".sporo");
    let open = || Sqlite::open(dir.join("store.sqlite")).map_err(store_error);
    let imported = if train {
        let mut blobs = Folder::open(dir.join("blobs")).map_err(store_error)?;
        open()?.import_inputs(&mut blobs, &cases)
    } else {
        // INV-2. A promotion row never touches the shared blobs.
        let mut vault = VaultInbox::open(dir.join("vault")).map_err(store_error)?;
        open()?.import_promotion(&mut vault, &cases)
    }
    .map_err(diagnostic)?;
    println!("imported {imported}, already present {}", count - imported);
    Ok(())
}

pub fn train(root: &Path) -> Result<Vec<Case>, String> {
    let dir = root.join(".sporo");
    let path = dir.join("store.sqlite");
    let empty = || format!("sporo:1: SP0049 {}", sporo_plan::HELP[48].1);
    if !path.is_file() {
        return Err(empty());
    }
    let store = Sqlite::open(&path).map_err(store_error)?;
    let blobs = Folder::open(dir.join("blobs")).map_err(store_error)?;
    let rows = store.train_inputs(&blobs).map_err(store_error)?;
    if rows.is_empty() {
        return Err(empty());
    }
    rows.iter()
        .enumerate()
        .map(|(i, line)| train_case(line, &format!("{}:{}:", path.display(), i + 1)))
        .collect()
}

pub fn check_sizes(
    root: &Path,
    path: &Path,
    plan: &sporo_core::plan::Plan,
) -> Result<&'static str, String> {
    use sporo_judge::SizeError;
    let (tag, names) = plan.niches();
    let counts =
        sporo_store_sqlite::inputs::promotion_counts(&root.join(".sporo/store.sqlite"), tag, names)
            .map_err(store_error)?;
    let Some(counts) = counts else {
        return Ok("promotion sizes not checked (no promotion inputs)");
    };
    sporo_judge::check_sizes(&counts).map_err(|err| match err {
        SizeError::Stratum(name, n) => format!(
            "{}:1: SP0067 promotion stratum {name} has {n} units, need 20",
            path.display()
        ),
        SizeError::Total(n) => format!(
            "{}:1: SP0068 promotion total {n} units, need 60",
            path.display()
        ),
    })?;
    Ok("promotion sizes checked")
}
