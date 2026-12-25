# limpet

A command line tool that renders [Liquid](https://shopify.github.io/liquid/) templates, using environment variables as the template data. It is handy for writing configuration files when a service or container starts.

```sh
NAME=world limpet greeting.txt.liquid    # writes greeting.txt
```

## Install

From 0.3.0 on, each [release](https://github.com/bacoboy/limpet/releases) has static Linux binaries for x86-64 and arm64, with a `SHA256SUMS` file. Download the archive for your machine and `SHA256SUMS`, then:

```sh
sha256sum --check --ignore-missing SHA256SUMS
tar -xzf limpet-0.3.0-x86_64-unknown-linux-musl.tar.gz limpet
```

The checksum shows the download is intact. To also check that the archive was built by this repository's release workflow, use the [GitHub CLI](https://cli.github.com/):

```sh
gh attestation verify limpet-0.3.0-x86_64-unknown-linux-musl.tar.gz --repo bacoboy/limpet
```

**0.3.0 isn't released yet.** Until it is, or for other platforms, install [Rust](https://rustup.rs/) and build from source:

```sh
cargo install --locked --git https://github.com/bacoboy/limpet
```

## Usage

```
limpet [OPTIONS] <TEMPLATE> [DEST]
limpet [OPTIONS] <DIR>

Options:
  -e, --extension <EXT>  Extension that marks a template [default: liquid]
  -n, --no-clobber       Leave existing output files as they are
  -v, --version          Print version
  -h, --help             Print help
```

`limpet` looks at what is on disk to decide whether you gave it a file or a directory. The name makes no difference.

### One file

```sh
limpet app.conf.liquid                  # writes app.conf next to the template
limpet app.conf.liquid /etc/app.conf    # writes where you say
limpet greeting.txt out.txt             # any file name works if you give DEST
```

Without `DEST`, the output name is the template name with its extension removed, so the template has to end in that extension.

### A directory

```sh
limpet config/
```

Every `*.liquid` file in `config/` and its subdirectories is rendered next to itself: `config/app.conf.liquid` becomes `config/app.conf`.

Symlinked templates are rendered, with the output written next to the link. Symlinked directories inside `config/` are not searched.

### Another extension

```sh
limpet --extension tpl config/
```

`--extension` takes a single value. To render several kinds of template, run `limpet` once for each:

```sh
limpet --extension liquid config/ && limpet --extension tpl config/
```

`&&` stops at the first run that has a failure. Don't give two templates names that differ only in the extension: `app.conf.liquid` and `app.conf.tpl` both render to `app.conf`, and the later run overwrites the earlier one.

### Keeping existing files

By default `limpet` overwrites its output, so running it again picks up new values. With `--no-clobber` it only writes files that don't exist yet, which keeps any edits made since the first run:

```sh
limpet --no-clobber config/
```

An existing file is reported as skipped, which is not an error. Its template isn't rendered, so problems in that template aren't reported.

## Writing templates

Every environment variable is available under its own name. All values are text. See the [Liquid documentation](https://shopify.github.io/liquid/) for tags and filters.

### Example: a config file

`server.conf.liquid`:

```liquid
listen {% if PORT %}{{ PORT }}{% else %}8080{% endif %};
server_name {{ SERVER_NAME }};
error_log stderr {% if DEBUG %}debug{% else %}warn{% endif %};
```

```sh
SERVER_NAME=example.com limpet server.conf.liquid
```

`server.conf`:

```
listen 8080;
server_name example.com;
error_log stderr warn;
```

### Unset variables

Printing an unset variable is an error, so you don't get a file with silent blanks. To give one a fallback, test it with `if`:

```liquid
{% if PORT %}{{ PORT }}{% else %}8080{% endif %}
```

**The `default` filter does not work for unset variables.** `{{ PORT | default: "8080" }}` fails when `PORT` is unset. It does apply when `PORT` is set but empty.

`{% if %}` only asks whether a variable is set. A variable that is empty, or set to `false`, counts as set.

### Lists

```liquid
{% assign hosts = HOSTS | split: "," %}{% for host in hosts %}server {{ host }};
{% endfor %}
```

With `HOSTS=a.example,b.example` this produces:

```
server a.example;
server b.example;
```

### Braces for another tool

```liquid
{% raw %}{{ keep }}{% endraw %}
```

The output is `{{ keep }}`.

## Errors and exit status

| Status | Meaning |
|---|---|
| 0 | Everything was rendered or deliberately skipped |
| 1 | A template, an output or a directory failed |
| 2 | The arguments were wrong |

- A failed render leaves the existing output untouched.
- In a directory, a failure doesn't stop the run. Every template is tried, then `limpet` exits with status 1.
- A directory with no matching templates prints a warning and exits with status 0.
- Progress messages go to standard output. Errors and warnings go to standard error.
- Environment variables whose name or value isn't valid UTF-8 are ignored.

## Migrating from 0.2.3

| 0.2.3 | Now |
|---|---|
| `limpet -r config/` or `limpet --recursive config/` | `limpet config/`. `-r` and `--recursive` are rejected |
| `limpet -r -e tpl config/` | `limpet -e tpl config/` |
| `limpet in.liquid out` | Unchanged |

Check these if scripts depend on `limpet`:

- **A failure in a directory now exits with status 1.** It used to exit 0. A startup script that stops on errors will now stop on a broken template. To carry on as before, use `limpet config/ || true`, which also ignores every other failure.
- **Errors now go to standard error.** A script that searches standard output for `ERROR` has to read standard error.
- **Wrong arguments exit with status 2** instead of 1.
- **The undefined-variable error no longer lists your environment variables.** It names only the missing one.
- **Symlinked templates in a directory are now rendered.** They used to be skipped.
- **A template that isn't valid UTF-8 is an error** instead of a crash.

Templates themselves should not need changes: the template engine was upgraded, and the constructs compared between the two versions gave the same results.

## Development

```sh
cargo test
cargo clippy --all-targets
cargo fmt --check
```

## Releasing

Ordinary commits release nothing. Pushing a version tag starts a GitHub Actions workflow, which:

1. Checks that the tag matches the version in `Cargo.toml`.
2. Runs the tests, clippy, the format check and `cargo audit`.
3. Builds static Linux binaries for x86-64 and arm64 with `cargo build --release --locked`.
4. Signs a build attestation for each archive.
5. Creates a GitHub release with the archives and their checksums.

If any step fails, nothing is published. A tag with a suffix, such as `0.4.0-rc1`, becomes a pre-release. To try the build without releasing, run the workflow by hand from the Actions tab: it does everything except publish.

To release, set the version in `Cargo.toml`, for example to `0.3.0`, then:

```sh
cargo test    # also records the new version in Cargo.lock
git add Cargo.toml Cargo.lock
git commit -m "Release 0.3.0"
git push
git tag 0.3.0
git push origin 0.3.0
```

Tags have no `v` prefix. To patch an older release, branch from its tag, fix, raise the version and tag the branch.

## License

[MIT](LICENSE)
