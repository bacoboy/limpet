# limpet

A command line tool that renders [Liquid](https://shopify.github.io/liquid/) templates, using environment variables as the template data.

## Install

There is no current binary distribution. The last release, [0.2.3](https://github.com/bacoboy/limpet/releases/tag/0.2.3), has a Linux x86-64 build attached.

To build from source, install [Rust](https://rustup.rs/) and run:

```sh
cargo build --release
```

The binary is written to `target/release/limpet`.

## Usage

```
limpet [OPTIONS] <SOURCE> <DEST>
limpet [OPTIONS] --recursive <DIR>

Options:
  -r, --recursive        Render every matching file under DIR
  -e, --extension <EXT>  Template extension to look for with --recursive [default: liquid]
      --fail-on-error    With --recursive, exit with status 1 if anything failed
  -v, --version          Print version
  -h, --help             Print help
```

### Render one file

Every environment variable is available in the template under its own name.

```sh
echo 'Hello {{ NAME | upcase }}!' > greeting.liquid
NAME=world limpet greeting.liquid greeting.txt
cat greeting.txt   # Hello WORLD!
```

### Render a directory

```sh
limpet --recursive config/
```

This searches `config/` and its subdirectories for `*.liquid` files. Each output is written next to its template, with the last extension removed, so `app.conf.liquid` becomes `app.conf`. Existing files are overwritten.

Use `--extension` to match something else, such as `--extension tpl`.

Symlinked templates are rendered, with the output written next to the link. Symlinked directories are not searched.

#### More than one extension

`--extension` takes a single value. To render several kinds of template, run `limpet` once for each:

```sh
limpet --recursive --fail-on-error --extension liquid config/ &&
limpet --recursive --fail-on-error --extension tpl config/
```

With `--fail-on-error`, `&&` stops at the first run that has a failure.

Don't give two templates names that differ only in the extension. `app.conf.liquid` and `app.conf.tpl` both render to `app.conf`, and the later run overwrites the earlier one without warning.

## Behaviour to know about

- Environment variables whose name or value isn't valid UTF-8 are ignored.
- Referencing an undefined variable is an error. The error message names the missing variable.
- In single-file mode, a failed render exits with status 1 and leaves the destination untouched.
- Wrong arguments exit with status 2.
- In recursive mode, finding no matching files prints a message and is not an error, even with `--fail-on-error`.
- In recursive mode, a failed file is reported and the scan continues. The exit status is still 0, unless you pass `--fail-on-error`, which tries every file and then exits with status 1 if any failed.
- Progress messages go to standard output. Errors and warnings go to standard error.

## Development

```sh
cargo test
cargo clippy --all-targets
cargo fmt --check
```

## License

[MIT](LICENSE)
