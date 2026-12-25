use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{ArgAction, Parser};
use liquid::model::Value;
use walkdir::WalkDir;

/// Render Liquid templates using environment variables.
#[derive(Parser)]
#[command(
    version = concat!("v", env!("CARGO_PKG_VERSION")),
    disable_version_flag = true,
    override_usage = "limpet [OPTIONS] <SOURCE> <DEST>\n       limpet [OPTIONS] --recursive <DIR>"
)]
struct Args {
    /// Template to render, or the directory to scan with --recursive
    #[arg(value_name = "SOURCE|DIR")]
    source: PathBuf,

    /// File to write the result to
    #[arg(required_unless_present = "recursive", conflicts_with = "recursive")]
    dest: Option<PathBuf>,

    /// Render every matching file under DIR, writing each next to its template
    #[arg(short, long)]
    recursive: bool,

    /// Template extension to look for with --recursive
    #[arg(short, long, value_name = "EXT", default_value = "liquid")]
    extension: String,

    /// With --recursive, exit with status 1 if anything failed, after trying every file
    #[arg(long, requires = "recursive", conflicts_with = "dest")]
    fail_on_error: bool,

    /// Print version
    #[arg(short, long, action = ArgAction::Version)]
    version: Option<bool>,
}

fn main() -> ExitCode {
    let args = Args::parse();

    let parser = match liquid::ParserBuilder::with_stdlib().build() {
        Ok(parser) => parser,
        Err(e) => {
            eprintln!("ERROR building the template parser: {e}");
            return ExitCode::FAILURE;
        }
    };
    let globals = env_globals();

    match args.dest {
        Some(dest) => match render_file(&parser, &globals, &args.source, &dest) {
            Ok(()) => {
                println!("Processed: {} => {}", args.source.display(), dest.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ERROR processing file {}: {e:#}", args.source.display());
                ExitCode::FAILURE
            }
        },
        // clap only allows a missing destination with --recursive.
        None => {
            let failed = render_dir(&parser, &globals, &args.source, &args.extension);
            if failed && args.fail_on_error {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
    }
}

/// The template data: every environment variable that is valid UTF-8.
fn env_globals() -> liquid::Object {
    env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .map(|(key, value)| (key.into(), Value::scalar(value)))
        .collect()
}

fn render_file(
    parser: &liquid::Parser,
    globals: &liquid::Object,
    source: &Path,
    dest: &Path,
) -> Result<()> {
    if source.is_dir() {
        bail!(
            "Source file {source:?} can't be a directory.  Did you mean to use the --recursive option?"
        );
    }
    let template = fs::read_to_string(source).context("Reading the template")?;
    // Render fully before touching the destination, so a failure leaves it as it was.
    let output = parser.parse(&template)?.render(globals)?;
    fs::write(dest, output).with_context(|| format!("Destination file <{}>", dest.display()))
}

/// Failures are reported and skipped; they don't stop the scan.
/// Returns whether anything failed.
fn render_dir(
    parser: &liquid::Parser,
    globals: &liquid::Object,
    dir: &Path,
    extension: &str,
) -> bool {
    let mut failed = false;
    let mut matched = false;
    println!("Scanning directory {}...", dir.display());
    for entry in WalkDir::new(dir) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                failed = true;
                // walkdir's own message leaves out the cause.
                match (e.path(), e.io_error()) {
                    (Some(path), Some(cause)) => {
                        eprintln!(
                            "ERROR processing directory entry {}: {cause}",
                            path.display()
                        )
                    }
                    _ => eprintln!("ERROR processing directory entry: {e}"),
                }
                continue;
            }
        };
        let source = entry.path();
        // Symlinks to files are rendered. Symlinked directories are not descended into.
        // A broken link gets through, so that reading it reports the failure.
        let kind = entry.file_type();
        let is_template = kind.is_file() || (kind.is_symlink() && !source.is_dir());
        if !is_template || source.extension().is_none_or(|ext| ext != extension) {
            continue;
        }
        matched = true;
        let dest = source.with_extension("");
        match render_file(parser, globals, source, &dest) {
            Ok(()) => println!("Processed: {} => {}", source.display(), dest.display()),
            Err(e) => {
                failed = true;
                eprintln!("ERROR processing file {}: {e:#}", source.display());
            }
        }
    }
    // After a failure the scan may be incomplete, so don't claim there was nothing to find.
    if !matched && !failed {
        eprintln!(
            "No files with extension \"{extension}\" found in {}",
            dir.display()
        );
    }
    failed
}
