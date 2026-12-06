//! The `fonts.lock` file, which pins the hashes of downloaded fonts.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ecow::eco_format;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use typst::diag::{HintedStrResult, HintedString};
use typst_kit::fonts::remote::FontDownload;

use crate::args::RemoteFontArgs;

/// The name of the lock file in the project root.
pub const FILE_NAME: &str = "fonts.lock";

/// How the lock is treated.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Mode {
    /// Only verify against an existing lock.
    Verify,
    /// Add fonts that are not locked yet (`--lock-fonts`).
    Add,
    /// Also replace hashes that differ (`--update-fonts-lock`).
    Update,
}

/// A font file and its hash.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Entry {
    family: String,
    file: String,
    sha256: String,
}

/// The on-disk format. Entries are sorted, so the file is deterministic.
#[derive(Default, Serialize, Deserialize)]
struct LockFile {
    #[serde(default)]
    font: Vec<Entry>,
}

struct State {
    path: PathBuf,
    mode: Mode,
    exists: bool,
    /// The locked hashes by family and file.
    locked: BTreeMap<(String, String), String>,
    /// The fonts that were reported as missing from the lock.
    incomplete: BTreeSet<(String, String)>,
    errors: Vec<HintedString>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Returns an inspector for [`RemoteFonts`](typst_kit::fonts::remote::RemoteFonts)
/// that checks (and, if requested, writes) the lock in `root`.
pub fn inspector(
    root: &Path,
    args: &RemoteFontArgs,
    warn: fn(&str),
) -> impl Fn(&FontDownload, &[u8]) -> bool + Send + Sync + 'static {
    let path = root.join(FILE_NAME);
    let mode = if args.update_fonts_lock {
        Mode::Update
    } else if args.lock_fonts {
        Mode::Add
    } else {
        Mode::Verify
    };

    let mut errors = vec![];
    let (exists, locked) = match fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<LockFile>(&text) {
            Ok(file) => {
                let locked = (file.font.into_iter())
                    .map(|e| ((e.family, e.file), e.sha256))
                    .collect();
                (true, locked)
            }
            Err(err) => {
                errors.push(
                    eco_format!("failed to parse {} ({})", path.display(), err.message())
                        .into(),
                );
                (false, BTreeMap::new())
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            (false, BTreeMap::new())
        }
        Err(err) => {
            errors.push(eco_format!("failed to read {} ({err})", path.display()).into());
            (false, BTreeMap::new())
        }
    };

    *STATE.lock().unwrap() = Some(State {
        path,
        mode,
        exists,
        locked,
        incomplete: BTreeSet::new(),
        errors,
    });

    move |font: &FontDownload, data: &[u8]| {
        let mut guard = STATE.lock().unwrap();
        let state = guard.as_mut().unwrap();
        inspect(state, font, data, warn)
    }
}

fn inspect(state: &mut State, font: &FontDownload, data: &[u8], warn: fn(&str)) -> bool {
    if !state.exists && state.mode == Mode::Verify {
        return true;
    }

    let actual = format!("{:x}", Sha256::digest(data));
    let key = (font.family.clone(), font.file.clone());
    match state.locked.get(&key) {
        Some(expected) if *expected == actual => true,
        Some(expected) if state.mode != Mode::Update => {
            state.errors.push(
                HintedString::new(eco_format!(
                    "font file {font} does not match {FILE_NAME}\n  \
                     expected sha256: {expected}\n  \
                     actual sha256:   {actual}"
                ))
                .with_hint(
                    "run with `--update-fonts-lock` to accept the downloaded file",
                ),
            );
            false
        }
        _ if state.mode == Mode::Verify => {
            if state.incomplete.insert(key) {
                warn(&format!(
                    "{FILE_NAME} does not list font file {font}, \
                     run with `--lock-fonts` to add it"
                ));
            }
            true
        }
        _ => {
            state.locked.insert(key, actual);
            if let Err(err) = write(state) {
                state.errors.push(
                    eco_format!("failed to write {} ({err})", state.path.display())
                        .into(),
                );
            }
            true
        }
    }
}

fn write(state: &State) -> std::io::Result<()> {
    // The map is sorted by family and file.
    let font = (state.locked.iter())
        .map(|((family, file), sha256)| Entry {
            family: family.clone(),
            file: file.clone(),
            sha256: sha256.clone(),
        })
        .collect();
    let body = toml::to_string(&LockFile { font }).map_err(std::io::Error::other)?;
    fs::write(
        &state.path,
        format!(
            "# Generated by `typst --lock-fonts`. Pins downloaded fonts by hash.\n\n{body}"
        ),
    )
}

/// Fails if a font did not match the lock, or the lock could not be written.
pub fn check() -> HintedStrResult<()> {
    let mut guard = STATE.lock().unwrap();
    match guard.as_mut().and_then(|state| {
        if state.errors.is_empty() { None } else { Some(state.errors.remove(0)) }
    }) {
        Some(err) => Err(err),
        None => Ok(()),
    }
}
