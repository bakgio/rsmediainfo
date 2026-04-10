use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use download_library::{
    download_files, expected_library_names, expected_license_names, parse_arch, parse_platform,
    Platform,
};

fn main() {
    if env::var("CARGO_FEATURE_BUNDLED").is_err() {
        return;
    }

    println!("cargo:rerun-if-env-changed=RS_MEDIAINFO_SKIP_DOWNLOAD");
    println!("cargo:rerun-if-env-changed=RS_MEDIAINFO_DOWNLOAD_TIMEOUT");

    let _manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("missing manifest dir"));
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_else(|_| env::consts::OS.to_string());
    let target_arch =
        env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_else(|_| env::consts::ARCH.to_string());

    let platform = match parse_platform(&target_os) {
        Ok(platform) => platform,
        Err(err) => {
            println!("cargo:warning=Bundled library disabled: {err}");
            return;
        }
    };

    let arch = match parse_arch(&target_arch) {
        Ok(arch) => arch,
        Err(err) => {
            println!("cargo:warning=Bundled library disabled: {err}");
            return;
        }
    };

    let skip_download = env::var("RS_MEDIAINFO_SKIP_DOWNLOAD")
        .map(|value| is_truthy(&value))
        .unwrap_or(false);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("missing OUT_DIR"));
    let cache_dir = out_dir.join("mediainfo-cache");
    let bundled_dir = out_dir.join("mediainfo");

    let has_cache_library = has_library_files(&cache_dir, platform);
    let source_dir = cache_dir.clone();

    if !has_cache_library {
        if skip_download {
            println!(
                "cargo:warning=Bundled library not found; skipping download and falling back to system search"
            );
            return;
        }

        let timeout = env::var("RS_MEDIAINFO_DOWNLOAD_TIMEOUT")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(20);

        if let Err(err) = download_files(platform, arch, &cache_dir, timeout, true) {
            panic!("Failed to download bundled library: {err}");
        }
    }

    fs::create_dir_all(&bundled_dir).expect("failed to create bundled output directory");

    let mut copied_any = false;
    for name in expected_library_names(platform) {
        let source = source_dir.join(name);
        if source.is_file() {
            let dest = bundled_dir.join(name);
            fs::copy(&source, &dest).expect("failed to copy bundled library");
            copied_any = true;
        }
    }

    if !copied_any {
        panic!(
            "No MediaInfo library files found in {}",
            source_dir.display()
        );
    }

    // BSD-2-Clause attribution: redistributions in binary form must reproduce
    // MediaInfo's license file alongside the library.
    let mut license_copied = false;
    for name in expected_license_names(platform) {
        let source = source_dir.join(name);
        if source.is_file() {
            let dest = bundled_dir.join(name);
            fs::copy(&source, &dest).expect("failed to copy bundled license");
            license_copied = true;
        }
    }

    if !license_copied {
        panic!(
            "No MediaInfo license file found in {}",
            source_dir.display()
        );
    }

    println!(
        "cargo:rustc-env=RS_MEDIAINFO_BUNDLED_DIR={}",
        bundled_dir.display()
    );
}

fn has_library_files(dir: &Path, platform: Platform) -> bool {
    if !dir.is_dir() {
        return false;
    }

    expected_library_names(platform)
        .iter()
        .any(|name| dir.join(name).is_file())
}

fn is_truthy(value: &str) -> bool {
    matches!(value.trim().to_lowercase().as_str(), "1" | "true" | "yes")
}
