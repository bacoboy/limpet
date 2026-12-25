use std::env;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{ArgAction, CommandFactory, Parser, error::ErrorKind as UsageError};
use liquid::model::Value;
use walkdir::WalkDir;

/// Render Liquid templates using environment variables.
#[derive(Parser)]
#[command(
    version = concat!("v", env!("CARGO_PKG_VERSION")),
    disable_version_flag = true,
    override_usage = "limpet [OPTIONS] <TEMPLATE> [DEST]\n       limpet [OPTIONS] <DIR>"
)]
struct Args {
    /// Template to render, or a directory to search for templates
    #[arg(value_name = "TEMPLATE|DIR")]
    source: PathBuf,

    /// Output file [default: TEMPLATE without its extension]
    dest: Option<PathBuf>,

    /// Extension that marks a template, when searching a directory or naming the output
    #[arg(short, long, value_name = "EXT", default_value = "liquid")]
    extension: String,

    /// Leave existing output files as they are
    #[arg(short, long)]
    no_clobber: bool,

    /// Print version
    #[arg(short, long, action = ArgAction::Version)]
    version: Option<bool>,
}

struct Renderer {
    parser: liquid::Parser,
    globals: liquid::Object,
    no_clobber: bool,
}

enum Outcome {
    Rendered,
    Skipped,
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
    let renderer = Renderer {
        parser,
        globals: env_globals(),
        no_clobber: args.no_clobber,
    };

    // What is on disk decides between a file and a directory, never the name.
    let metadata = match fs::metadata(&args.source) {
        Ok(metadata) => metadata,
        Err(e) => {
            eprintln!("ERROR processing {}: {e}", args.source.display());
            return ExitCode::FAILURE;
        }
    };

    let succeeded = if metadata.is_dir() {
        if args.dest.is_some() {
            usage_error(
                UsageError::ArgumentConflict,
                format!(
                    "{} is a directory, so it can't take a DEST",
                    args.source.display()
                ),
            );
        }
        renderer.render_dir(&args.source, &args.extension)
    } else {
        let dest = args.dest.unwrap_or_else(|| {
            output_path(&args.source, &args.extension).unwrap_or_else(|| {
                usage_error(
                    UsageError::MissingRequiredArgument,
                    format!(
                        "{} doesn't end in .{}, so DEST is required",
                        args.source.display(),
                        args.extension
                    ),
                )
            })
        });
        renderer.process(&args.source, &dest)
    };

    if succeeded {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Reports a problem with the arguments the way `clap` does, and exits with status 2.
fn usage_error(kind: UsageError, message: String) -> ! {
    Args::command().error(kind, message).exit()
}

/// The template data: every environment variable that is valid UTF-8.
fn env_globals() -> liquid::Object {
    env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .map(|(key, value)| (key.into(), Value::scalar(value)))
        .collect()
}

/// `app.conf.liquid` gives `app.conf`. `None` if the source lacks the extension.
fn output_path(source: &Path, extension: &str) -> Option<PathBuf> {
    source
        .extension()
        .is_some_and(|ext| ext == extension)
        .then(|| source.with_extension(""))
}

impl Renderer {
    /// Renders one template and reports the result. Returns false if it failed.
    fn process(&self, source: &Path, dest: &Path) -> bool {
        match self.render_file(source, dest) {
            Ok(Outcome::Rendered) => {
                println!("Processed: {} => {}", source.display(), dest.display());
                true
            }
            Ok(Outcome::Skipped) => {
                println!("Skipped: {} already exists", dest.display());
                true
            }
            Err(e) => {
                eprintln!("ERROR processing file {}: {e:#}", source.display());
                false
            }
        }
    }

    fn render_file(&self, source: &Path, dest: &Path) -> Result<Outcome> {
        // A missing source is still an error when the destination exists.
        if self.no_clobber && source.exists() && dest.symlink_metadata().is_ok() {
            return Ok(Outcome::Skipped);
        }
        let template = fs::read_to_string(source).context("Reading the template")?;
        // Render fully before touching the destination, so a failure leaves it as it was.
        let output = self.parser.parse(&template)?.render(&self.globals)?;

        let mut options = fs::OpenOptions::new();
        options.write(true);
        if self.no_clobber {
            // Also refuses a file that appeared since the check above.
            options.create_new(true);
        } else {
            options.create(true).truncate(true);
        }
        let written = match options.open(dest) {
            Ok(mut file) => file.write_all(output.as_bytes()),
            Err(e) if self.no_clobber && e.kind() == ErrorKind::AlreadyExists => {
                return Ok(Outcome::Skipped);
            }
            Err(e) => Err(e),
        };
        written.with_context(|| format!("Destination file <{}>", dest.display()))?;
        Ok(Outcome::Rendered)
    }

    /// Renders every template under `dir`, carrying on past failures.
    /// Returns false if anything failed.
    fn render_dir(&self, dir: &Path, extension: &str) -> bool {
        println!("Scanning directory {}...", dir.display());
        let mut succeeded = true;
        let mut matched = false;
        for entry in WalkDir::new(dir) {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    succeeded = false;
                    // walkdir's own message leaves out the cause.
                    match (e.path(), e.io_error()) {
                        (Some(path), Some(cause)) => eprintln!(
                            "ERROR processing directory entry {}: {cause}",
                            path.display()
                        ),
                        _ => eprintln!("ERROR processing directory entry: {e}"),
                    }
                    continue;
                }
            };
            let source = entry.path();
            // Symlinks to files are rendered. Symlinked directories are not descended into.
            // A broken link gets through, so that reading it reports the failure.
            let kind = entry.file_type();
            if !(kind.is_file() || (kind.is_symlink() && !source.is_dir())) {
                continue;
            }
            let Some(dest) = output_path(source, extension) else {
                continue;
            };
            matched = true;
            succeeded &= self.process(source, &dest);
        }
        // After a failure the scan may be incomplete, so don't claim there was nothing to find.
        if !matched && succeeded {
            eprintln!(
                "No files with extension \"{extension}\" found in {}",
                dir.display()
            );
        }
        succeeded
    }
}
