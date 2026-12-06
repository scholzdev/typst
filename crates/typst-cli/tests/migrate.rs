//! Tests for `typst migrate`.

use std::path::Path;
use std::process::{Command, Output};

const LEGACY: &str = "#let f(x, y: 1) = x + y\n#f(1, y: 2)\n";
const MIGRATED: &str = "#let f(x, y = 1) = x + y\n#f(1, y: 2)\n";

#[test]
fn test_migrate_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "main.typ", LEGACY);
    let annotated =
        write(dir.path(), "chapters/one.typ", &format!("// @edition typst\n{LEGACY}"));
    let fork = write(dir.path(), "fork.typ", "// @edition fork\n#let f(x: int) = x\n");
    let allow = write(
        dir.path(),
        "allow.typ",
        "// @edition fork\n// lint-allow: if-set\n#if true { set text(red) }\n",
    );

    let output = typst().arg("migrate").arg(dir.path()).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read(&file), MIGRATED);
    assert_eq!(read(&annotated), MIGRATED);
    assert_eq!(read(&fork), "// @edition fork\n#let f(x: int) = x\n");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("main.typ (1 parameter)"), "{stdout}");
    assert!(!stdout.contains("fork.typ"), "{stdout}");
    assert_eq!(
        read(&allow),
        "// @edition fork\n// @allow if-set\n#if true { set text(red) }\n"
    );
    assert!(stdout.contains("allow.typ (1 lint comment)"), "{stdout}");

    let output = typst().arg("compile").arg(&file).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn test_migrate_package() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "typst.toml", "[package]\nname = \"pkg\"\nversion = \"0.1.0\"\n");
    let file = write(dir.path(), "src/lib.typ", LEGACY);

    let output = typst().arg("migrate").arg(&file).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read(&file), format!("// @edition fork\n{MIGRATED}"));
}

#[test]
fn test_migrate_check() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "main.typ", LEGACY);

    let output = typst().arg("migrate").arg("--check").arg(&file).output().unwrap();
    assert!(!output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("main.typ needs migration (1 parameter)"), "{stdout}");
    assert!(stderr(&output).contains("1 of 1 files need migration"));
    assert_eq!(read(&file), LEGACY);
}

#[test]
fn test_migrate_syntax_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "main.typ", "#let f(x: 1) = (x\n");

    let output = typst().arg("migrate").arg(&file).output().unwrap();
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("main.typ:1:16:"), "{stderr}");
    assert!(stderr.contains("so it was not migrated"), "{stderr}");
    assert_eq!(read(&file), "#let f(x: 1) = (x\n");
}

#[test]
fn test_migrate_twice() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "main.typ", LEGACY);
    let fork = "#let hint(fill: color = yellow, body) = body\n";
    let written = write(dir.path(), "fork.typ", fork);

    let output = typst().arg("migrate").arg(dir.path()).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read(&file), MIGRATED);
    assert_eq!(read(&written), fork);

    for args in [&["migrate", "--check"][..], &["migrate"]] {
        let output = typst().args(args).arg(dir.path()).output().unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    }
    assert_eq!(read(&file), MIGRATED);
    assert_eq!(read(&written), fork);
}

#[test]
fn test_migrate_typed_fields() {
    let module =
        "// Hilfsmodul für 01-sprache.typ: ein eigener Typ, den ein anderes Dokument
// importiert. Diese Datei allein ergibt ein leeres Dokument.

#type punkt(x: int | float, y: int | float) {
  let ursprung = punkt(0, 0)
  let abstand(p) = calc.sqrt(p.x * p.x + p.y * p.y)
}

#let start = punkt.ursprung
";
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "modul.typ", module);

    for args in [&["migrate", "--check"][..], &["migrate"]] {
        let output = typst().args(args).arg(&file).output().unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(String::from_utf8_lossy(&output.stdout), "");
        let stderr = stderr(&output);
        assert!(
            stderr.contains(
                "modul.typ:4:13: note: `x: int | float` reads as a type, so it was left \
                 as a typed parameter; write `x = int | float` if it is a default"
            ),
            "{stderr}"
        );
        assert!(stderr.contains("modul.typ:4:29: note: `y: int | float`"), "{stderr}");
        assert_eq!(read(&file), module);
    }
}

fn typst() -> Command {
    Command::new(env!("CARGO_BIN_EXE_typst"))
}

fn write(dir: &Path, path: &str, text: &str) -> std::path::PathBuf {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    path
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn test_migrate_warnings() {
    let dir = tempfile::tempdir().unwrap();
    let text = "#let f(x: 1) = x\n$x^2 + f(x)$\n$f_i(x)$\n#repr($x$)\n";
    let file = write(dir.path(), "main.typ", text);

    let output = typst().arg("migrate").arg(&file).output().unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let stderr = stderr(&output);
    assert!(
        stderr.contains("main.typ:3:1: warning: attachments in this equation"),
        "{stderr}"
    );
    assert!(!stderr.contains("main.typ:2:1: warning"), "{stderr}");
    assert!(stderr.contains("hint: write explicit parentheses"), "{stderr}");
    assert!(
        stderr.contains("main.typ:2:1: note: the fork edition wraps single letters"),
        "{stderr}"
    );
    assert!(read(&file).starts_with("#let f(x = 1) = x\n"));
}

#[test]
fn test_migrate_keyword() {
    let dir = tempfile::tempdir().unwrap();
    let file = write(dir.path(), "main.typ", "#let a = 1\n#let match = 1\n");

    let output = typst().arg("migrate").arg(&file).output().unwrap();
    assert!(!output.status.success());
    let stderr = stderr(&output);
    assert!(stderr.contains("main.typ:2:6:"), "{stderr}");
    assert!(stderr.contains("try `match_` instead"), "{stderr}");
    assert_eq!(read(&file), "#let a = 1\n#let match = 1\n");
}
