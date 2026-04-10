use clap::Parser;
use download_library::{
    clean_files, clean_known_targets, detect_arch, detect_platform, download_files, parse_arch,
    parse_platform,
};
use std::fs;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "download_library",
    about = "Download and prepare MediaInfo shared libraries for bundling",
    version
)]
struct Args {
    /// Target platform (linux, macos, windows; also accepts darwin, win32)
    #[arg(short = 'p', long = "platform")]
    platform: Option<String>,

    /// Target architecture (x86_64, arm64, i386)
    #[arg(short = 'a', long = "arch")]
    arch: Option<String>,

    /// Use the current platform and architecture
    #[arg(short = 'A', long = "auto")]
    auto: bool,

    /// Hide progress messages
    #[arg(short = 'q', long = "quiet")]
    quiet: bool,

    /// Request timeout in seconds
    #[arg(long = "timeout", default_value_t = 20)]
    timeout: u64,

    /// Output base folder for downloaded files
    #[arg(
        short = 'o',
        long = "output",
        default_value = "../../downloads/mediainfo"
    )]
    output: PathBuf,

    /// Clean previously downloaded files
    #[arg(short = 'c', long = "clean")]
    clean: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    if !args.auto && !args.clean && (args.platform.is_none() || args.arch.is_none()) {
        return Err(
            "either --auto, --clean, or both --platform and --arch must be provided".into(),
        );
    }

    let (platform, arch) = if args.auto {
        (detect_platform()?, detect_arch()?)
    } else {
        let platform = parse_platform(args.platform.as_deref().ok_or("platform is required")?)?;
        let arch = parse_arch(args.arch.as_deref().ok_or("arch is required")?)?;
        (platform, arch)
    };

    let base_output = fs::canonicalize(&args.output).unwrap_or(args.output.clone());
    let target_dir = base_output
        .join(platform.folder_name())
        .join(arch.folder_name());

    if args.clean {
        if args.auto || (args.platform.is_some() && args.arch.is_some()) {
            clean_files(&target_dir, !args.quiet)?;
        } else {
            clean_known_targets(&base_output, !args.quiet)?;
        }
    }

    if args.platform.is_some() || args.auto {
        download_files(platform, arch, &target_dir, args.timeout, !args.quiet)?;
    }

    Ok(())
}
