use std::path::Path;

use ecow::eco_format;
use typst::diag::{HintedStrResult, StrResult, bail};
use typst::syntax::{Lines, MigrateError, migrate as migrate_text};

use crate::args::MigrateCommand;

/// Execute a migration command.
pub fn migrate(command: &MigrateCommand) -> HintedStrResult<()> {
    let mut files = vec![];
    for path in &command.paths {
        if path.is_file() {
            files.push(path.clone());
        } else if path.is_dir() {
            crate::fmt::collect(path, &mut files)
                .map_err(|err| eco_format!("failed to read {}: {err}", path.display()))?;
        } else {
            bail!("{} does not exist", path.display());
        }
    }

    let mut failed = 0;
    let mut changed = 0;
    for file in &files {
        match migrate_file(command, file) {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(err) => {
                failed += 1;
                eprintln!("{err}");
            }
        }
    }

    if failed > 0 {
        bail!("failed to migrate {failed} of {} files", files.len());
    }
    if command.check && changed > 0 {
        bail!("{changed} of {} files need migration", files.len());
    }
    Ok(())
}

/// Migrates one file and returns whether it changed or, when checking, would
/// change.
fn migrate_file(command: &MigrateCommand, path: &Path) -> StrResult<bool> {
    let name = path.display();
    let text = std::fs::read_to_string(path)
        .map_err(|err| eco_format!("failed to read {name}: {err}"))?;
    let lines = Lines::new(text.as_str());
    let position = |offset| {
        let (line, column) = lines.byte_to_line_column(offset).unwrap_or_default();
        format!("{name}:{}:{}", line + 1, column + 1)
    };
    let migration = migrate_text(&text, in_package(path)?).map_err(|err| match err {
        MigrateError::Syntax { offset, message } => {
            eco_format!("{}: {message}, so it was not migrated", position(offset))
        }
        MigrateError::Invalid(inner) => match *inner {
            MigrateError::Syntax { offset, message } => {
                eco_format!("{}: {message}, so it was not migrated", position(offset))
            }
            inner => eco_format!("{name}: {inner}, so it was not migrated"),
        },
        err @ MigrateError::UnknownEdition(_) => {
            eco_format!("{name}: {err}, so it was not migrated")
        }
    })?;
    for note in &migration.notes {
        eprintln!("{}: note: {}", position(note.offset), note.message);
    }
    for warning in &migration.warnings {
        eprintln!("{}: warning: {}", position(warning.offset), warning.message);
        if let Some(hint) = &warning.hint {
            eprintln!("  = hint: {hint}");
        }
    }

    if migration.text == text {
        return Ok(false);
    }
    let count = |n, noun| match n {
        1 => format!("1 {noun}"),
        n => format!("{n} {noun}s"),
    };
    let mut counts = vec![];
    if migration.params > 0 {
        counts.push(count(migration.params, "parameter"));
    }
    if migration.declarations > 0 {
        counts.push(count(migration.declarations, "declaration"));
    }
    if migration.allows > 0 {
        counts.push(count(migration.allows, "lint comment"));
    }
    let counts = counts.join(", ");
    if command.check {
        println!("{name} needs migration ({counts})");
    } else {
        std::fs::write(path, &migration.text)
            .map_err(|err| eco_format!("failed to write {name}: {err}"))?;
        println!("migrated {name} ({counts})");
    }
    Ok(true)
}

/// Whether the file is part of a package, that is, whether the closest
/// `typst.toml` above it has a `[package]` section.
fn in_package(path: &Path) -> StrResult<bool> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    for dir in path.ancestors().skip(1) {
        let manifest = dir.join("typst.toml");
        if manifest.is_file() {
            let text = std::fs::read_to_string(&manifest).map_err(|err| {
                eco_format!("failed to read {}: {err}", manifest.display())
            })?;
            let table: toml::Table = toml::from_str(&text).map_err(|err| {
                eco_format!("failed to parse {}: {err}", manifest.display())
            })?;
            return Ok(table.contains_key("package"));
        }
    }
    Ok(false)
}
