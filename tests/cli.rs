use std::fs;
use std::path::Path;

use assert_cmd::Command;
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

fn exists(dir: &TempDir, name: &str) -> bool {
    dir.path().join(name).exists()
}

// One file

#[test]
fn renders_to_the_named_destination() {
    let dir = workdir(&[("in.txt", "Hello {{ NAME | upcase }}!\n")]);
    limpet(dir.path())
        .args(["in.txt", "out.txt"])
        .assert()
        .success()
        .stdout("Processed: in.txt => out.txt\n");
    assert_eq!(read(&dir, "out.txt"), "Hello WORLD!\n");
}

#[test]
fn one_argument_names_the_output_after_the_template() {
    let dir = workdir(&[("app.conf.liquid", "{{ NAME }}"), ("b.tpl", "{{ NAME }}")]);
    limpet(dir.path())
        .arg("app.conf.liquid")
        .assert()
        .success()
        .stdout("Processed: app.conf.liquid => app.conf\n");
    limpet(dir.path())
        .args(["-e", "tpl", "b.tpl"])
        .assert()
        .success();
    assert_eq!(read(&dir, "app.conf"), "world");
    assert_eq!(read(&dir, "b"), "world");
}

#[test]
fn a_destination_is_required_without_the_extension() {
    let dir = workdir(&[("greeting.txt", "{{ NAME }}"), (".liquid", "{{ NAME }}")]);
    for source in ["greeting.txt", ".liquid"] {
        limpet(dir.path())
            .arg(source)
            .assert()
            .code(2)
            .stderr(contains("DEST is required"));
    }
    assert_eq!(read(&dir, "greeting.txt"), "{{ NAME }}");
}

#[test]
fn overwrites_the_destination_by_default() {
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
fn a_failure_exits_1_and_leaves_the_destination_alone() {
    let dir = workdir(&[
        ("undefined.txt", "{{ NOPE }}"),
        ("syntax.txt", "{% if %}"),
        ("out.txt", "old"),
    ]);
    fs::write(dir.path().join("binary.txt"), [0xff, 0xfe]).unwrap();
    for source in ["undefined.txt", "syntax.txt", "binary.txt"] {
        limpet(dir.path())
            .args([source, "out.txt"])
            .assert()
            .code(1)
            .stderr(contains("ERROR processing file"));
    }
    assert_eq!(read(&dir, "out.txt"), "old");
}

#[test]
fn a_missing_source_is_reported_as_missing() {
    let dir = workdir(&[("out.txt", "old")]);
    for args in [
        &["nothing-here"][..],
        &["nothing-here", "out.txt"],
        &["-n", "nothing-here", "out.txt"],
    ] {
        limpet(dir.path())
            .args(args)
            .assert()
            .code(1)
            .stderr(contains("ERROR processing nothing-here: No such file"));
    }
}

// Directories

#[test]
fn renders_every_template_under_a_directory() {
    let dir = workdir(&[
        ("d/a.conf.liquid", "{{ NAME }}"),
        ("d/sub/b.liquid", "{{ NAME }}"),
        ("d/sub/c.tpl", "{{ NAME }}"),
    ]);
    limpet(dir.path()).arg("d").assert().success();
    assert_eq!(read(&dir, "d/a.conf"), "world");
    assert_eq!(read(&dir, "d/sub/b"), "world");
    assert!(!exists(&dir, "d/sub/c"));
}

#[test]
fn a_failure_in_a_directory_exits_1_after_trying_every_file() {
    let dir = workdir(&[
        ("d/a.liquid", "{{ NOPE }}"),
        ("d/b.liquid", "{{ NAME }}"),
        ("d/c.liquid", "{{ NOPE }}"),
    ]);
    limpet(dir.path())
        .arg("d")
        .assert()
        .code(1)
        .stderr(contains("ERROR processing file d/a.liquid"))
        .stderr(contains("ERROR processing file d/c.liquid"));
    assert_eq!(read(&dir, "d/b"), "world");
}

#[test]
fn a_directory_named_like_a_template_is_just_a_directory() {
    let dir = workdir(&[("config.liquid/sub.liquid/a.liquid", "{{ NAME }}")]);
    limpet(dir.path()).arg("config.liquid").assert().success();
    assert_eq!(read(&dir, "config.liquid/sub.liquid/a"), "world");
    assert!(!exists(&dir, "config"));
}

#[test]
fn a_directory_takes_no_destination() {
    let dir = workdir(&[("d/a.liquid", "{{ NAME }}")]);
    limpet(dir.path())
        .args(["d", "out"])
        .assert()
        .code(2)
        .stderr(contains("d is a directory"));
    assert!(!exists(&dir, "d/a"));
}

#[test]
fn says_when_nothing_matches_without_failing() {
    let dir = workdir(&[("d/a.liquid", "{{ NAME }}")]);
    limpet(dir.path())
        .args(["-e", "tmpl", "d"])
        .assert()
        .success()
        .stdout("Scanning directory d...\n")
        .stderr("No files with extension \"tmpl\" found in d\n");
}

#[cfg(unix)]
#[test]
fn an_unreadable_directory_is_a_failure() {
    use std::os::unix::fs::PermissionsExt;

    let dir = workdir(&[("d/locked/a.liquid", "{{ NAME }}")]);
    let locked = dir.path().join("d/locked");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    let assert = limpet(dir.path()).arg("d").assert();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert
        .code(1)
        .stderr(contains("ERROR processing directory entry d/locked"));
}

#[cfg(unix)]
#[test]
fn symlinked_files_are_rendered_but_symlinked_directories_are_not_searched() {
    use std::os::unix::fs::symlink;

    let dir = workdir(&[
        ("real/a.liquid", "{{ NAME }}"),
        ("other/b.liquid", "{{ NAME }}"),
        ("d/keep", ""),
    ]);
    symlink("../real/a.liquid", dir.path().join("d/a.liquid")).unwrap();
    symlink("../other", dir.path().join("d/linked.liquid")).unwrap();
    limpet(dir.path()).arg("d").assert().success();
    assert_eq!(read(&dir, "d/a"), "world");
    assert!(!exists(&dir, "real/a"));
    assert!(!exists(&dir, "other/b"));
}

#[cfg(unix)]
#[test]
fn a_symlinked_directory_named_on_the_command_line_is_searched() {
    let dir = workdir(&[("real/a.liquid", "{{ NAME }}")]);
    std::os::unix::fs::symlink("real", dir.path().join("link")).unwrap();
    limpet(dir.path()).arg("link").assert().success();
    assert_eq!(read(&dir, "real/a"), "world");
}

#[cfg(unix)]
#[test]
fn a_broken_symlink_is_a_failure() {
    let dir = workdir(&[("d/keep", "")]);
    std::os::unix::fs::symlink("nowhere", dir.path().join("d/a.liquid")).unwrap();
    limpet(dir.path())
        .arg("d")
        .assert()
        .code(1)
        .stderr(contains("ERROR processing file d/a.liquid"));
}

#[test]
fn an_unwritable_output_is_a_failure() {
    // A directory where the output file should go.
    let dir = workdir(&[("d/a.liquid", "{{ NAME }}"), ("d/a/keep", "")]);
    limpet(dir.path())
        .arg("d")
        .assert()
        .code(1)
        .stderr(contains("Destination file <d/a>"));
}

// --no-clobber

#[test]
fn no_clobber_keeps_an_existing_file_without_rendering() {
    // The template would fail if it were rendered.
    let dir = workdir(&[("a.liquid", "{{ NOPE }}"), ("a", "edited by hand")]);
    for flag in ["-n", "--no-clobber"] {
        limpet(dir.path())
            .args([flag, "a.liquid"])
            .assert()
            .success()
            .stdout("Skipped: a already exists\n");
    }
    assert_eq!(read(&dir, "a"), "edited by hand");
}

#[test]
fn no_clobber_still_writes_missing_files() {
    let dir = workdir(&[
        ("d/old.liquid", "{{ NAME }}"),
        ("d/old", "edited by hand"),
        ("d/new.liquid", "{{ NAME }}"),
    ]);
    limpet(dir.path())
        .args(["-n", "d"])
        .assert()
        .success()
        .stdout(contains("Skipped: d/old already exists"))
        .stdout(contains("Processed: d/new.liquid => d/new"));
    assert_eq!(read(&dir, "d/old"), "edited by hand");
    assert_eq!(read(&dir, "d/new"), "world");
}

// Arguments and data

#[test]
fn wrong_arguments_exit_2() {
    let dir = workdir(&[]);
    for args in [
        &[][..],
        &["a", "b", "c"],
        &["-r", "d"],
        &["--recursive", "d"],
        &["--bogus"],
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

// The examples in the README

fn renders(template: &str, env: &[(&str, &str)]) -> String {
    let dir = workdir(&[("t.liquid", template)]);
    limpet(dir.path())
        .envs(env.iter().copied())
        .arg("t.liquid")
        .assert()
        .success();
    read(&dir, "t")
}

#[test]
fn readme_fallback_for_an_unset_variable() {
    let template = "{% if PORT %}{{ PORT }}{% else %}8080{% endif %}";
    assert_eq!(renders(template, &[]), "8080");
    assert_eq!(renders(template, &[("PORT", "9000")]), "9000");
}

#[test]
fn readme_list_from_a_comma_separated_value() {
    let template = "{% assign hosts = HOSTS | split: \",\" %}{% for host in hosts %}server {{ host }};\n{% endfor %}";
    assert_eq!(
        renders(template, &[("HOSTS", "a.example,b.example")]),
        "server a.example;\nserver b.example;\n"
    );
}

#[test]
fn readme_literal_braces() {
    assert_eq!(
        renders("{% raw %}{{ keep }}{% endraw %}", &[]),
        "{{ keep }}"
    );
}

#[test]
fn readme_config_file() {
    let template = "listen {% if PORT %}{{ PORT }}{% else %}8080{% endif %};
server_name {{ SERVER_NAME }};
error_log stderr {% if DEBUG %}debug{% else %}warn{% endif %};
";
    assert_eq!(
        renders(template, &[("SERVER_NAME", "example.com")]),
        "listen 8080;\nserver_name example.com;\nerror_log stderr warn;\n"
    );
}

#[test]
fn readme_empty_and_false_count_as_set() {
    let template = "{% if A %}a{% endif %}{% if B %}b{% endif %} {{ A | default: \"d\" }}";
    assert_eq!(renders(template, &[("A", ""), ("B", "false")]), "ab d");
}
