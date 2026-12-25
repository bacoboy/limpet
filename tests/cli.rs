use std::fs;
use std::path::Path;

use assert_cmd::Command;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use tempfile::TempDir;

/// Runs in `dir` with an environment holding only `NAME=world`.
fn limpet(dir: &Path) -> Command {
    let mut command = Command::new(assert_cmd::cargo::cargo_bin!("limpet"));
    command.current_dir(dir).env_clear().env("NAME", "world");
    command
}

fn workdir(files: &[(&str, &str)]) -> TempDir {
    let dir = TempDir::new().unwrap();
    for (name, contents) in files {
        let path = dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    dir
}

fn read(dir: &TempDir, name: &str) -> String {
    fs::read_to_string(dir.path().join(name)).unwrap()
}

#[test]
fn renders_a_single_file() {
    let dir = workdir(&[("in.txt", "Hello {{ NAME | upcase }}!\n")]);
    limpet(dir.path())
        .args(["in.txt", "out.txt"])
        .assert()
        .success()
        .stdout("Processed: in.txt => out.txt\n");
    assert_eq!(read(&dir, "out.txt"), "Hello WORLD!\n");
}

#[test]
fn undefined_variable_fails_and_leaves_the_destination_alone() {
    let dir = workdir(&[("in.txt", "{{ NOPE }}"), ("out.txt", "old")]);
    limpet(dir.path())
        .args(["in.txt", "out.txt"])
        .assert()
        .code(1)
        .stdout(contains("Unknown variable"))
        .stdout(contains("requested variable=NOPE"));
    assert_eq!(read(&dir, "out.txt"), "old");
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    let dir = workdir(&[("syntax.txt", "{% if %}")]);
    fs::write(dir.path().join("binary.txt"), [0xff, 0xfe]).unwrap();
    for source in ["syntax.txt", "binary.txt", "missing.txt", "."] {
        limpet(dir.path())
            .args([source, "out.txt"])
            .assert()
            .code(1)
            .stdout(contains("ERROR processing file"));
    }
    assert!(!dir.path().join("out.txt").exists());
}

#[test]
fn recursive_strips_the_extension_and_carries_on_past_failures() {
    let dir = workdir(&[
        ("d/a.conf.liquid", "{{ NAME }}"),
        ("d/sub/bad.liquid", "{{ NOPE }}"),
        ("d/sub/b.tpl", "{{ NAME }}"),
    ]);
    limpet(dir.path())
        .args(["-r", "d"])
        .assert()
        .success()
        .stdout(contains("Processed: d/a.conf.liquid => d/a.conf"))
        .stdout(contains("ERROR processing file d/sub/bad.liquid"));
    assert_eq!(read(&dir, "d/a.conf"), "world");
    assert!(!dir.path().join("d/sub/b").exists());
}

#[test]
fn recursive_accepts_another_extension_in_any_argument_order() {
    for args in [
        ["-r", "-e", "tpl", "d"],
        ["--recursive", "d", "--extension", "tpl"],
    ] {
        let dir = workdir(&[("d/b.tpl", "{{ NAME }}")]);
        limpet(dir.path()).args(args).assert().success();
        assert_eq!(read(&dir, "d/b"), "world");
    }
}

#[test]
fn wrong_arguments_are_rejected() {
    let dir = workdir(&[]);
    for args in [
        &[][..],
        &["only-source"],
        &["a", "b", "c"],
        &["-r", "d", "extra"],
        &["--bogus"],
        &["--fail-on-error", "a", "b"],
    ] {
        limpet(dir.path()).args(args).assert().code(2);
    }
}

#[test]
fn prints_the_version() {
    let dir = workdir(&[]);
    let expected = format!("limpet v{}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["-v", "--version"] {
        limpet(dir.path())
            .arg(flag)
            .assert()
            .success()
            .stdout(expected.clone());
    }
}

#[test]
fn recursive_on_a_missing_directory_says_why() {
    let dir = workdir(&[]);
    limpet(dir.path())
        .args(["-r", "nodir"])
        .assert()
        .success()
        .stdout(contains(
            "ERROR processing directory entry nodir: No such file",
        ))
        .stdout(contains("No files with extension").not());
}

#[test]
fn fail_on_error_renders_everything_then_exits_1() {
    let dir = workdir(&[
        ("d/a.liquid", "{{ NOPE }}"),
        ("d/b.liquid", "{{ NAME }}"),
        ("d/c.liquid", "{{ NOPE }}"),
    ]);
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "d"])
        .assert()
        .code(1)
        .stdout(contains("ERROR processing file d/a.liquid"))
        .stdout(contains("ERROR processing file d/c.liquid"));
    assert_eq!(read(&dir, "d/b"), "world");
}

#[test]
fn fail_on_error_exits_0_when_nothing_fails() {
    let dir = workdir(&[("d/a.liquid", "{{ NAME }}")]);
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "d"])
        .assert()
        .success();
}

#[test]
fn fail_on_error_counts_an_unreadable_directory() {
    let dir = workdir(&[]);
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "nodir"])
        .assert()
        .code(1);
}

#[test]
fn says_when_nothing_matches_without_failing() {
    let dir = workdir(&[("d/a.liquid", "{{ NAME }}")]);
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "-e", "tmpl", "d"])
        .assert()
        .success()
        .stdout("Scanning directory d...\nNo files with extension \"tmpl\" found in d\n");
}
