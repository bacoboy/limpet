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
        .stderr(contains("Unknown variable"))
        .stderr(contains("requested variable=NOPE"));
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
            .stderr(contains("ERROR processing file"));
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
        .stderr(contains("ERROR processing file d/sub/bad.liquid"));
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
        .stderr(contains(
            "ERROR processing directory entry nodir: No such file",
        ))
        .stderr(contains("No files with extension").not());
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
        .stderr(contains("ERROR processing file d/a.liquid"))
        .stderr(contains("ERROR processing file d/c.liquid"));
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
        .stdout("Scanning directory d...\n")
        .stderr("No files with extension \"tmpl\" found in d\n");
}

#[test]
fn a_successful_render_overwrites_the_destination() {
    let dir = workdir(&[
        ("in.txt", "{{ NAME }}"),
        ("out.txt", "something much longer than the new output"),
    ]);
    limpet(dir.path())
        .args(["in.txt", "out.txt"])
        .assert()
        .success();
    assert_eq!(read(&dir, "out.txt"), "world");
}

#[test]
fn an_unwritable_output_is_a_failure() {
    // A directory where the output file should go.
    let dir = workdir(&[("d/a.liquid", "{{ NAME }}"), ("d/a/keep", "")]);
    limpet(dir.path())
        .args(["d/a.liquid", "d/a"])
        .assert()
        .code(1)
        .stderr(contains("Destination file <d/a>"));
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "d"])
        .assert()
        .code(1)
        .stderr(contains("Destination file <d/a>"));
}

#[test]
fn values_are_not_rendered_again() {
    let dir = workdir(&[("in.txt", "{{ RAW }}")]);
    limpet(dir.path())
        .env("RAW", "{{ NAME }} {% if %}")
        .args(["in.txt", "out.txt"])
        .assert()
        .success();
    assert_eq!(read(&dir, "out.txt"), "{{ NAME }} {% if %}");
}

#[cfg(unix)]
#[test]
fn environment_variables_that_are_not_utf8_are_skipped() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let dir = workdir(&[("in.txt", "{{ NAME }}"), ("uses_it.txt", "{{ BAD }}")]);
    let bad = OsStr::from_bytes(&[0xff]);
    limpet(dir.path())
        .env("BAD", bad)
        .args(["in.txt", "out.txt"])
        .assert()
        .success();
    limpet(dir.path())
        .env("BAD", bad)
        .args(["uses_it.txt", "out.txt"])
        .assert()
        .code(1)
        .stderr(contains("requested variable=BAD"));
}

#[cfg(unix)]
#[test]
fn recursive_renders_symlinked_files_but_not_symlinked_directories() {
    use std::os::unix::fs::symlink;

    let dir = workdir(&[
        ("real/a.liquid", "{{ NAME }}"),
        ("other/b.liquid", "{{ NAME }}"),
        ("d/keep", ""),
    ]);
    symlink("../real/a.liquid", dir.path().join("d/a.liquid")).unwrap();
    symlink("../other", dir.path().join("d/linked")).unwrap();
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "d"])
        .assert()
        .success();
    assert_eq!(read(&dir, "d/a"), "world");
    assert!(!dir.path().join("real/a").exists());
    assert!(!dir.path().join("other/b").exists());
}

#[cfg(unix)]
#[test]
fn a_broken_symlink_is_a_failure() {
    let dir = workdir(&[("d/keep", "")]);
    std::os::unix::fs::symlink("nowhere", dir.path().join("d/a.liquid")).unwrap();
    limpet(dir.path())
        .args(["-r", "--fail-on-error", "d"])
        .assert()
        .code(1)
        .stderr(contains("ERROR processing file d/a.liquid"));
}
