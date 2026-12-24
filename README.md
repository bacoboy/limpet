# limpet

A command line tool that renders [Liquid](https://shopify.github.io/liquid/) templates, using environment variables as the template data.

> **Status:** being modernized. The source does not currently build: the port from `rustc-serialize` to `serde` is unfinished.

## Install

There is no current binary distribution. The last release, [0.2.3](https://github.com/bacoboy/limpet/releases/tag/0.2.3), has a Linux x86-64 build attached.

To build from source (once the port above is done), install [Rust](https://rustup.rs/) and run:

```sh
cargo build --release
```

The binary is written to `target/release/limpet`.

## Usage

```
limpet [options] <source> <dest>
limpet [options] --recursive <dir>
limpet (--help | --version)

Options:
  -h, --help           Show the help message.
  -v, --version        Show the version of limpet.
  -r, --recursive      Render every matching file under <dir>.
  -e, --extension=EXT  Extension to match in recursive mode [default: liquid].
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

## Behaviour to know about

- Referencing an undefined variable is an error. The error message lists the names of all environment variables.
- In single-file mode, a failed render exits with status 1.
- In recursive mode, a failed file is reported and the scan continues. The exit status is still 0.
- Messages, including errors, go to standard output.

## License

[MIT](LICENSE)
