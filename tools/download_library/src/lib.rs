use blake2::{Blake2b512, Digest};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

pub const BASE_URL: &str = "https://mediaarea.net/download/binary/libmediainfo0";
pub const MEDIAINFO_VERSION: &str = "25.10";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Linux,
    MacOs,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    X86_64,
    Arm64,
    I386,
}

pub type DownloadResult<T> = Result<T, Box<dyn std::error::Error>>;

pub fn detect_platform() -> DownloadResult<Platform> {
    match std::env::consts::OS {
        "linux" => Ok(Platform::Linux),
        "windows" => Ok(Platform::Windows),
        "macos" => Ok(Platform::MacOs),
        other => Err(format!("unsupported platform: {other}").into()),
    }
}

pub fn detect_arch() -> DownloadResult<Arch> {
    match std::env::consts::ARCH {
        "x86_64" => Ok(Arch::X86_64),
        "aarch64" => Ok(Arch::Arm64),
        "x86" => Ok(Arch::I386),
        other => Err(format!("unsupported architecture: {other}").into()),
    }
}

pub fn parse_platform(value: &str) -> DownloadResult<Platform> {
    let value = value.to_lowercase();
    match value.as_str() {
        "linux" => Ok(Platform::Linux),
        "macos" | "darwin" => Ok(Platform::MacOs),
        "windows" | "win32" => Ok(Platform::Windows),
        other => Err(format!("unsupported platform: {other}").into()),
    }
}

pub fn parse_arch(value: &str) -> DownloadResult<Arch> {
    let value = value.to_lowercase();
    match value.as_str() {
        "x86_64" => Ok(Arch::X86_64),
        "arm64" | "aarch64" => Ok(Arch::Arm64),
        "i386" | "i686" | "x86" => Ok(Arch::I386),
        other => Err(format!("unsupported arch: {other}").into()),
    }
}

pub fn download_files(
    platform: Platform,
    arch: Arch,
    target_dir: &Path,
    timeout: u64,
    verbose: bool,
) -> DownloadResult<HashMap<String, String>> {
    validate_combination(platform, arch)?;
    fs::create_dir_all(target_dir)?;

    let file_name = compressed_file_name(platform, arch)?;
    let url = format!("{}/{}/{}", BASE_URL, MEDIAINFO_VERSION, file_name);
    let expected = expected_hash(platform, arch).ok_or("missing hash for target")?;

    if verbose {
        println!("Downloading MediaInfo library from {url}");
    }

    let temp_dir = TempDir::new()?;
    let archive_path = temp_dir.path().join(&file_name);
    download_to_file(&url, &archive_path, timeout)?;

    let digest = blake2b_hash(&archive_path)?;
    if digest != expected {
        return Err(format!("hash mismatch: expected {expected}, got {digest}").into());
    }

    if verbose {
        println!("Extracting {file_name}");
    }

    let files = unpack_archive(platform, &archive_path, target_dir)?;

    if verbose {
        println!("Extracted files: {files:?}");
    }

    Ok(files)
}

pub fn clean_files(target_dir: &Path, verbose: bool) -> DownloadResult<Vec<PathBuf>> {
    if !target_dir.is_dir() {
        if verbose {
            println!("Folder does not exist: {}", target_dir.display());
        }
        return Ok(Vec::new());
    }

    let mut deleted = Vec::new();
    for entry in fs::read_dir(target_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        let name = match path.file_name().and_then(|value| value.to_str()) {
            Some(name) => name,
            None => continue,
        };

        let should_delete = matches!(name, "License.html" | "LICENSE" | "MediaInfo.dll")
            || name.starts_with("libmediainfo.");

        if should_delete {
            fs::remove_file(&path)?;
            deleted.push(path);
        }
    }

    if verbose {
        println!("Removed files: {:?}", deleted);
    }

    Ok(deleted)
}

pub fn clean_known_targets(base_dir: &Path, verbose: bool) -> DownloadResult<()> {
    let platforms = [Platform::Linux, Platform::MacOs, Platform::Windows];
    let arches = [Arch::X86_64, Arch::Arm64, Arch::I386];

    for platform in platforms {
        for arch in arches {
            let target = base_dir
                .join(platform.folder_name())
                .join(arch.folder_name());
            let _ = clean_files(&target, verbose);
        }
    }

    Ok(())
}

pub fn expected_library_names(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Windows => &["MediaInfo.dll"],
        Platform::MacOs => &["libmediainfo.0.dylib", "libmediainfo.dylib"],
        Platform::Linux => &["libmediainfo.so.0"],
    }
}

pub fn expected_license_names(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Windows | Platform::MacOs => &["License.html"],
        Platform::Linux => &["LICENSE"],
    }
}

impl Platform {
    pub fn folder_name(&self) -> &'static str {
        match self {
            Platform::Linux => "linux",
            Platform::MacOs => "macos",
            Platform::Windows => "windows",
        }
    }
}

impl Arch {
    pub fn folder_name(&self) -> &'static str {
        match self {
            Arch::X86_64 => "x86_64",
            Arch::Arm64 => "arm64",
            Arch::I386 => "i386",
        }
    }

    fn archive_suffix(&self) -> &'static str {
        match self {
            Arch::X86_64 => "x86_64",
            Arch::Arm64 => "arm64",
            Arch::I386 => "i386",
        }
    }
}

fn validate_combination(platform: Platform, arch: Arch) -> DownloadResult<()> {
    match platform {
        Platform::Linux => match arch {
            Arch::X86_64 | Arch::Arm64 => Ok(()),
            Arch::I386 => Err("i386 is not supported for Linux downloads".into()),
        },
        Platform::MacOs => match arch {
            Arch::X86_64 | Arch::Arm64 => Ok(()),
            Arch::I386 => Err("i386 is not supported for macOS downloads".into()),
        },
        Platform::Windows => match arch {
            Arch::X86_64 | Arch::I386 => Ok(()),
            Arch::Arm64 => Err("arm64 is not supported for Windows downloads".into()),
        },
    }
}

fn compressed_file_name(platform: Platform, arch: Arch) -> DownloadResult<String> {
    let name = match platform {
        Platform::Linux => format!(
            "MediaInfo_DLL_{MEDIAINFO_VERSION}_Lambda_{}.zip",
            arch.archive_suffix()
        ),
        Platform::MacOs => format!("MediaInfo_DLL_{MEDIAINFO_VERSION}_Mac_x86_64+arm64.tar.bz2"),
        Platform::Windows => {
            let win_arch = match arch {
                Arch::X86_64 => "x64",
                Arch::I386 => "i386",
                Arch::Arm64 => {
                    return Err("arm64 is not supported for Windows downloads".into());
                }
            };
            format!("MediaInfo_DLL_{MEDIAINFO_VERSION}_Windows_{win_arch}_WithoutInstaller.zip")
        }
    };

    Ok(name)
}

fn expected_hash(platform: Platform, arch: Arch) -> Option<&'static str> {
    match (platform, arch) {
        (Platform::Linux, Arch::X86_64) => Some(
            "91e05454e84e843451bd00edb05c18037c6bf7586cbdcd4dec5178ddf309d81b639b6e9c4d5bf2cbb77f90b69061f427544521b21534dc94ca6761570cb708c7",
        ),
        (Platform::Linux, Arch::Arm64) => Some(
            "b6a79f8afa78d22999691791283d274e457be10bee1e8a9c6a9af58752f05b4615b0d32d6b214379db519c73e59b7da85b7de05ea2be12163ee9a50e8017215f",
        ),
        (Platform::MacOs, Arch::X86_64) => Some(
            "e706ce75e59e4eb9368d581a7312ce5b7bb22e701bf19beac8ba4e21845f9837be8f765f758a0de9570139ee5014a60f230b413f4fe92dfb48e0be7b80fe1aaf",
        ),
        (Platform::MacOs, Arch::Arm64) => Some(
            "e706ce75e59e4eb9368d581a7312ce5b7bb22e701bf19beac8ba4e21845f9837be8f765f758a0de9570139ee5014a60f230b413f4fe92dfb48e0be7b80fe1aaf",
        ),
        (Platform::Windows, Arch::X86_64) => Some(
            "03d503652c013fbf2cb8030747b07e5b2297b8ce4c50a893c013f193594d6cd6e3f36510191a65412da843f4083bcf6cb515b30a79f2114a4f2ab86ce7f4010f",
        ),
        (Platform::Windows, Arch::I386) => Some(
            "a3e47b303a4520fc31a46dd694241a218bbdd39daabfa9c512f81e789260f0ebc21fd6ea86ba12da008de699ccdc045a8d6b2cee13e999837e250d5ca34f094a",
        ),
        _ => None,
    }
}

fn download_to_file(url: &str, output: &Path, timeout: u64) -> DownloadResult<()> {
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(timeout))
        .build()?;
    let mut response = client.get(url).send()?.error_for_status()?;
    let mut file = fs::File::create(output)?;
    let mut buffer = [0u8; 8192];

    loop {
        let read = response.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
    }

    Ok(())
}

fn blake2b_hash(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Blake2b512::new();
    let mut buffer = [0u8; 8192];

    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }

    let digest = hasher.finalize();
    Ok(hex_string(&digest))
}

fn unpack_archive(
    platform: Platform,
    archive_path: &Path,
    target_dir: &Path,
) -> DownloadResult<HashMap<String, String>> {
    match platform {
        Platform::Linux => unpack_linux_zip(archive_path, target_dir),
        Platform::Windows => unpack_windows_zip(archive_path, target_dir),
        Platform::MacOs => unpack_macos_tar(archive_path, target_dir),
    }
}

fn unpack_linux_zip(
    archive_path: &Path,
    target_dir: &Path,
) -> DownloadResult<HashMap<String, String>> {
    let file = fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;

    let mut files = HashMap::new();
    let license = extract_zip_entry(&mut archive, "LICENSE", target_dir, "LICENSE")?;
    let lib = extract_zip_entry(
        &mut archive,
        "lib/libmediainfo.so.0.0.0",
        target_dir,
        "libmediainfo.so.0",
    )?;

    files.insert("license".to_string(), license);
    files.insert("lib".to_string(), lib);
    Ok(files)
}

fn unpack_windows_zip(
    archive_path: &Path,
    target_dir: &Path,
) -> DownloadResult<HashMap<String, String>> {
    let file = fs::File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)?;

    let mut files = HashMap::new();
    let license = extract_zip_entry(
        &mut archive,
        "Developers/License.html",
        target_dir,
        "License.html",
    )?;
    let lib = extract_zip_entry(&mut archive, "MediaInfo.dll", target_dir, "MediaInfo.dll")?;

    files.insert("license".to_string(), license);
    files.insert("lib".to_string(), lib);
    Ok(files)
}

fn unpack_macos_tar(
    archive_path: &Path,
    target_dir: &Path,
) -> DownloadResult<HashMap<String, String>> {
    let file = fs::File::open(archive_path)?;
    let decoder = bzip2::read::BzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);

    let mut license_path = None;
    let mut lib_path = None;

    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if path.as_path() == Path::new("MediaInfoLib/License.html") {
            let output_path = target_dir.join("License.html");
            let mut output = fs::File::create(&output_path)?;
            io::copy(&mut entry, &mut output)?;
            license_path = Some(output_path);
        }

        if path.as_path() == Path::new("MediaInfoLib/libmediainfo.0.dylib") {
            let output_path = target_dir.join("libmediainfo.0.dylib");
            let mut output = fs::File::create(&output_path)?;
            io::copy(&mut entry, &mut output)?;
            lib_path = Some(output_path);
        }

        if license_path.is_some() && lib_path.is_some() {
            break;
        }
    }

    let license = license_path.ok_or("license not found in archive")?;
    let lib = lib_path.ok_or("library not found in archive")?;

    let mut files = HashMap::new();
    files.insert(
        "license".to_string(),
        license
            .strip_prefix(target_dir)
            .unwrap_or(&license)
            .display()
            .to_string(),
    );
    files.insert(
        "lib".to_string(),
        lib.strip_prefix(target_dir)
            .unwrap_or(&lib)
            .display()
            .to_string(),
    );

    Ok(files)
}

fn extract_zip_entry(
    archive: &mut zip::ZipArchive<fs::File>,
    name: &str,
    target_dir: &Path,
    output_name: &str,
) -> DownloadResult<String> {
    let mut entry = archive.by_name(name)?;
    let output_path = target_dir.join(output_name);
    let mut output = fs::File::create(&output_path)?;
    io::copy(&mut entry, &mut output)?;
    Ok(output_path
        .strip_prefix(target_dir)
        .unwrap_or(&output_path)
        .display()
        .to_string())
}

fn hex_string(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push_str(&format!("{:02x}", byte));
    }
    output
}
