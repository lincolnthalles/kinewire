use anyhow::{Context, Result};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::color_stream::{KinectDeviceFactory, open_color_session};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const GIT_HASH: &str = match option_env!("GIT_HASH") {
    Some(h) => h,
    None => "unknown",
};

fn print_version() {
    println!("kinewire {} ({})", VERSION, GIT_HASH);
}

const CAPTURE_TIMEOUT_SECS: u64 = 10;

pub enum CliMode {
    Version,
    Capture {
        destination: PathBuf,
        overwrite: bool,
    },
    Daemon,
}

/// Parse CLI args into a CliMode, handling both `--capture=path` and `--capture path` formats for capture mode.
///
/// Exposed for testing to allow parsing capture paths in various formats.
pub fn parse_cli_mode_from(args: Vec<OsString>) -> Result<CliMode> {
    let raw_args = args.clone();
    let mut args = pico_args::Arguments::from_vec(args);
    let show_version = args.contains(["-v", "--version"]);

    if show_version {
        return Ok(CliMode::Version);
    }

    let parsed_capture_path = args
        .opt_value_from_os_str("--capture", |s| {
            Ok::<PathBuf, std::convert::Infallible>(PathBuf::from(s))
        })
        .context("Failed to parse --capture value")?;
    let capture_path = parsed_capture_path.or_else(|| capture_path_from_raw(&raw_args));
    let overwrite = args.contains("--overwrite");

    if let Some(destination) = capture_path {
        return Ok(CliMode::Capture {
            destination,
            overwrite,
        });
    }

    Ok(CliMode::Daemon)
}

fn capture_path_from_raw(args: &[OsString]) -> Option<PathBuf> {
    for (index, arg) in args.iter().enumerate() {
        let arg_text = arg.to_string_lossy();
        if let Some(value) = arg_text.strip_prefix("--capture=") {
            return Some(PathBuf::from(value));
        }
        if arg_text == "--capture"
            && let Some(next) = args.get(index + 1)
        {
            return Some(PathBuf::from(next));
        }
    }
    None
}

pub fn validate_capture_destination(destination: &Path, overwrite: bool) -> Result<()> {
    if destination.exists() && !overwrite {
        anyhow::bail!(
            "Destination '{}' already exists; pass --overwrite to replace it",
            destination.display()
        );
    }
    Ok(())
}

pub async fn run_capture_mode(destination: &Path, overwrite: bool) -> Result<()> {
    validate_capture_destination(destination, overwrite)?;

    let factory = KinectDeviceFactory;
    let mut stream = open_color_session(&factory).await?;

    let capture_result: Result<()> = async {
        let jpeg =
            tokio::time::timeout(Duration::from_secs(CAPTURE_TIMEOUT_SECS), stream.recv())
                .await
                .context("Timed out waiting for a valid frame")?
                .context("Color frame channel closed before capture completed")?;

        std::fs::write(destination, &jpeg)
            .with_context(|| format!("Failed to write frame to {}", destination.display()))?;

        println!("Frame saved to {}", destination.display());
        Ok(())
    }
    .await;

    match (capture_result, stream.stop().await) {
        (Err(capture_error), Err(stop_error)) => {
            eprintln!("Warning: {stop_error:#}");
            Err(capture_error)
        }
        (error @ Err(_), Ok(())) => error,
        (Ok(()), Err(stop_error)) => {
            Err(stop_error).context("Failed to stop color stream after capture")
        }
        (Ok(()), Ok(())) => Ok(()),
    }
}

/// Handle CLI args and execute the requested mode, exiting the process when done.
///
/// If no args are supplied, assume Daemon mode.
pub async fn init() -> Result<()> {
    let cli_mode = parse_cli_mode_from(std::env::args_os().skip(1).collect());
    match cli_mode? {
        CliMode::Version => {
            print_version();
            std::process::exit(0);
        }
        CliMode::Capture {
            destination,
            overwrite,
        } => {
            if let Err(e) = run_capture_mode(&destination, overwrite).await {
                eprintln!("{}", e);
                std::process::exit(1);
            }
            std::process::exit(0);
        }
        CliMode::Daemon => Ok(()),
    }
}
