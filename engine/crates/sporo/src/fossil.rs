//! Write a passed run's fossil, and check or export one (R-M1-05, R-M1-07, D-80 to D-82).
use sporo_core::{
    bundle::{self, HEADER_LIMIT, Header},
    fossil::{Draft, Error, FOSSIL_LIMIT, Fossil, Role, printable},
    hash::Sha256,
    promotion::Tested,
};
use sporo_engine::{
    Engine, Run,
    fossil::{self as parts, Blobs, Fault, Prepared, Source},
};
use sporo_grow::Grow;
use sporo_habitat::Habitat;
use sporo_sandbox::{Sandbox, SandboxSettings};
use sporo_store_fs::Folder;
use sporo_store_sqlite::Sqlite;
use std::{
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};

use super::habitat::{COMPONENT, SETTINGS};

fn unreadable(e: &Error) -> &'static str {
    match e {
        Error::Unknown(_) => "SP0086",
        Error::Mvp0(_) => "SP0087",
        Error::Format(_) => "SP0088",
        Error::Changed(_) => "SP0089",
        Error::Frame(_) => "SP0090",
    }
}
fn refused(e: &Fault) -> &'static str {
    match e {
        Fault::Limit(_) => "SP0091",
        Fault::Missing(_) => "SP0092",
        Fault::Differs(_) => "SP0093",
        Fault::Output(_) => "SP0094",
    }
}

/// Load the template a fossil names, on its own pins but this engine's Wasmtime. Both the run and
/// the commands grow a winner this way.
fn stored(d: &Draft, blobs: &Blobs) -> Result<Grow, String> {
    let mut sandbox = Sandbox::new(d.sandbox.pins()).map_err(|e| e.to_string())?;
    let part = |role| &blobs[role as usize];
    Grow::from_stored(
        part(Role::TemplateManifest),
        part(Role::TemplateComponent),
        &d.sandbox.runtime_version,
        &mut sandbox,
    )
}

/// Tests stop the process here, as a crash would. A release build has no such point.
#[cfg(debug_assertions)]
fn crash(step: &str) {
    if std::env::var_os("SPORO_TEST_CRASH").is_some_and(|s| s == step) {
        std::process::exit(86);
    }
}
#[cfg(not(debug_assertions))]
fn crash(_: &str) {}

/// D-82 item 1. Build and check everything but the promotion, before the test spends its set. The
/// caller names the failure, because a claimed run has spent its set already.
pub fn prepare(
    engine: &mut Engine<Grow, Habitat>,
    run: &Run,
    grower: &Grow,
) -> Result<Prepared, String> {
    crash("closed");
    let manifest = grower.manifest().document()?;
    let prepared = engine
        .prepare_fossil(run, [&manifest, COMPONENT], SETTINGS, |d, blobs| {
            crash("built");
            stored(d, blobs)
        })
        .map_err(|e| match e {
            sporo_engine::Error::Fossil(fault) => fault.to_string(),
            other => format!("{other:?}"),
        })?;
    crash("checked");
    Ok(prepared)
}

/// The test has passed, but its file is not there yet.
pub fn unfinished(reason: String) -> String {
    format!(
        "SP0096 the fossil is not finished: {reason}. Run the same setup again with the same engine \
         version, train inputs and simulator."
    )
}

/// D-82 item 2. Every step finds its work done or finishes it, so a repeated run completes a crash.
/// Return the file's name.
pub fn finish(
    engine: &mut Engine<Grow, Habitat>,
    prepared: &Prepared,
    tested: &Tested,
    root: &Path,
) -> Result<String, String> {
    let failed = unfinished;
    let storage = |e| failed(super::store_message(e));
    let fossil = prepared
        .seal(tested, SETTINGS)
        .map_err(|e| failed(e.to_string()))?;
    let bytes = fossil.bytes();
    crash("sealed");
    let file = engine.blobs.put(&bytes).map_err(storage)?;
    crash("saved");
    engine
        .propose(prepared, &fossil, file)
        .map_err(|e| match e {
            sporo_engine::Error::Store(e) => storage(e),
            other => failed(format!("{other:?}")),
        })?;
    crash("proposed");
    let dir = root.join("fossils");
    let name = format!("{}.toml", fossil.stem());
    let shown = format!("fossils/{name}");
    let io = |e: io::Error| failed(format!("{shown}: {e}"));
    make_folder(root, &dir).map_err(io)?;
    if !place(&dir, &fossil.stem(), &name, &bytes).map_err(io)? {
        let path = dir.join(&name);
        let plain = path.symlink_metadata().map_err(io)?.is_file();
        if !plain || fs::read(path).map_err(io)? != bytes {
            return Err(format!(
                "SP0097 {shown} holds other bytes and was left alone. Move it away and run the same setup \
                 again with the same engine version, train inputs and simulator."
            ));
        }
    }
    crash("published");
    Ok(name)
}

fn make_folder(root: &Path, dir: &Path) -> io::Result<()> {
    match fs::create_dir(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => Err(e),
        _ => sync_folder(root),
    }
}
fn sync_folder(dir: &Path) -> io::Result<()> {
    fs::File::open(dir)?.sync_all()
}

/// Removed on every path out of [`place`]. Only a crash can leave it, and the next call removes it.
struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Tests let the link fail, as a filesystem without hard links does.
fn link(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(debug_assertions)]
    if std::env::var_os("SPORO_TEST_NO_LINK").is_some() {
        return Err(io::ErrorKind::Unsupported.into());
    }
    fs::hard_link(from, to)
}

/// Unlike a rename, a link never replaces a file. Without links, the caller's folder lock keeps
/// other calls out between the look and the rename. False if the name is taken.
fn publish(temporary: &Path, destination: &Path) -> io::Result<bool> {
    match link(temporary, destination) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) if cfg!(not(unix)) => Err(e),
        Err(_) => match destination.symlink_metadata() {
            Ok(_) => Ok(false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::rename(temporary, destination).map(|()| true)
            }
            Err(e) => Err(e),
        },
    }
}

/// Publish a file whole or not at all, and never over another one. False if the name is taken.
fn place(dir: &Path, stem: &str, name: &str, bytes: &[u8]) -> io::Result<bool> {
    // The temporary name is fixed, so a second writer must wait for the first.
    #[cfg(unix)]
    let lock = fs::File::open(dir)?;
    #[cfg(unix)]
    lock.lock()?;
    let temporary = dir.join(format!(".{stem}.tmp"));
    match fs::remove_file(&temporary) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => (),
    }
    let mut file = fs::File::create_new(&temporary)?;
    let temporary = Temporary(temporary);
    let (start, rest) = bytes.split_at(bytes.len() / 2);
    file.write_all(start)?;
    crash("partial");
    file.write_all(rest)?;
    file.sync_all()?;
    crash("synced");
    let placed = publish(&temporary.0, &dir.join(name))?;
    crash("linked");
    drop(temporary);
    // Also for a file already there, because the call that placed it may have stopped before this.
    sync_folder(dir)?;
    Ok(placed)
}

struct Verified {
    fossil: Fossil,
    bytes: Vec<u8>,
    blobs: Blobs,
    bundle: bool,
}

/// A file's bytes, with the header of a bundle.
type Contents = (Vec<u8>, Option<Header>);

/// Read no more than the limits allow. A bundle's sizes are checked before its files are read.
fn read(file: &Path) -> io::Result<Result<Contents, Error>> {
    let mut source = fs::File::open(file)?;
    let mut bytes = vec![];
    let mut start = Read::by_ref(&mut source).take(HEADER_LIMIT as u64);
    start.read_to_end(&mut bytes)?;
    let header = match bundle::detect(&bytes).then(|| Header::read(&bytes)) {
        None => None,
        Some(Ok(header)) => Some(header),
        Some(Err(e)) => return Ok(Err(e)),
    };
    // One byte more shows that something follows.
    let limit = header.as_ref().map_or(FOSSIL_LIMIT as u64, Header::total) + 1;
    let rest = limit.saturating_sub(bytes.len() as u64);
    source.take(rest).read_to_end(&mut bytes)?;
    Ok(Ok((bytes, header)))
}

/// The path as it was given, because a link in it can lead out of the project. Only a `..` is
/// resolved, or the folder it leaves would look like a parent.
fn given(file: &Path) -> io::Result<PathBuf> {
    let path = std::path::absolute(file)?;
    let parts: Vec<_> = path.components().collect();
    let Some(last) = parts.iter().rposition(|p| *p == Component::ParentDir) else {
        return Ok(path);
    };
    let (up, rest) = parts.split_at(last + 1);
    let up = up.iter().collect::<PathBuf>().canonicalize()?;
    Ok(up.join(rest.iter().collect::<PathBuf>()))
}

/// RFC 0003 §5. Nothing here writes, and no owner process or promotion runner starts.
fn verify(file: &Path) -> Result<Verified, String> {
    let name = printable(&file.display().to_string());
    let at = |code: &str, reason: String| format!("{name}:1: {code} {reason}");
    let unread = |e: Error| at(unreadable(&e), e.to_string());
    let (file_bytes, header) = read(file)
        .map_err(|e| at("SP0004", e.to_string()))?
        .map_err(unread)?;
    let files = match &header {
        Some(header) => Some(header.split(&file_bytes).map_err(unread)?),
        None => None,
    };
    let bytes = files.as_ref().map_or(&file_bytes[..], |files| files[0]);
    let fossil = Fossil::read(bytes).map_err(unread)?;
    let (d, p) = (&fossil.draft, Some(&fossil.promotion));
    let checked = if let Some(files) = &files {
        parts::check(d, p, Source::Bundle(&files[1..]), SETTINGS, stored)
    } else {
        let absent = |e| at("SP0092", super::store_message(e));
        let path = given(file).map_err(|e| at("SP0004", e.to_string()))?;
        let root = super::project_root(path.parent().unwrap_or(&path), &name)?;
        let dir = root.join(".sporo");
        let database = dir.join("store.sqlite");
        if !database.is_file() {
            return Err(at("SP0092", "this project has no store".into()));
        }
        let source = Source::Store {
            meta: &Sqlite::read_only(database).map_err(absent)?,
            blobs: &Folder::existing(dir.join("blobs")).map_err(absent)?,
            now: super::search::now().map_err(|e| at("SP0092", e))?,
        };
        parts::check(d, p, source, SETTINGS, stored)
    };
    let blobs = checked.map_err(|e| at(refused(&e), e.to_string()))?;
    let bytes = bytes.to_vec();
    Ok(Verified {
        fossil,
        bytes,
        blobs,
        bundle: files.is_some(),
    })
}

/// The candidate a fossil or bundle names. The file's pins and parts are not checked here.
pub fn candidate(file: &Path) -> Result<Sha256, String> {
    let name = printable(&file.display().to_string());
    let at = |code: &str, reason: String| format!("{name}:1: {code} {reason}");
    let unread = |e: Error| at(unreadable(&e), e.to_string());
    let (bytes, header) = read(file)
        .map_err(|e| at("SP0004", e.to_string()))?
        .map_err(unread)?;
    let fossil = match &header {
        Some(header) => header.split(&bytes).map_err(unread)?[0],
        None => &bytes[..],
    };
    Ok(Fossil::read(fossil).map_err(unread)?.draft.head.candidate)
}

pub fn check(file: &Path) -> Result<(), String> {
    let Verified { fossil, bundle, .. } = verify(file)?;
    let mut notes = vec![];
    if bundle {
        notes.push("measures and promotion recorded, not proved".to_owned());
    }
    let (pin, own) = (
        &fossil.draft.sandbox.runtime_version,
        SandboxSettings::VERSION,
    );
    if pin != own {
        notes.push(format!("grown on Wasmtime {own}, pinned {pin}"));
    }
    let notes = match notes.join("; ") {
        empty if empty.is_empty() => empty,
        notes => format!(" ({notes})"),
    };
    println!("fossil {} ok{notes}", fossil.id());
    Ok(())
}

pub fn export(file: &Path, to: &Path) -> Result<(), String> {
    let shown = printable(&to.display().to_string());
    let failed = |reason: String| format!("{shown}:1: SP0098 {reason}");
    let name = to.file_name().and_then(|n| n.to_str());
    let name = name.ok_or_else(|| failed("no UTF-8 file name".into()))?;
    let checked = verify(file)?;
    let bytes = bundle::write(&checked.bytes, &checked.blobs).map_err(|e| failed(e.to_string()))?;
    let dir = match to.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let placed = place(dir, &checked.fossil.stem(), name, &bytes);
    if !placed.map_err(|e| failed(e.to_string()))? {
        return Err(failed("the file exists".into()));
    }
    let hash = checked.fossil.bundle_hash().0;
    println!("bundle {shown} bundle_hash {hash}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-M1-37. A failure after the temporary file is written leaves nothing behind.
    #[test]
    fn failed_place_leaves_no_file() {
        let dir = std::env::temp_dir().join(format!("place-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let failed = place(&dir, "stem", "none/name", b"bytes");
        let left = fs::read_dir(&dir).unwrap().count();
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(failed.unwrap_err().kind(), io::ErrorKind::NotFound);
        assert_eq!(left, 0);
    }
}
