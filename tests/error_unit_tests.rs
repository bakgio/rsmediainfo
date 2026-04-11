//! Public-API unit tests for the `MediaInfoError` type.
//!
//! These tests pin down the exact `Display` text for each error variant so
//! downstream consumers can rely on a stable, parseable error string. They
//! exercise only the public constructor helpers and trait impls.

use rsmediainfo::MediaInfoError;

#[test]
fn test_library_not_found_error_format() {
    // The error message must list every attempted path together with the
    // matching error string so callers know exactly what failed and why.
    let err = MediaInfoError::library_not_found(
        &[
            "libmediainfo.so.0".to_string(),
            "/usr/lib/libmediainfo.so".to_string(),
        ],
        &[
            "cannot open shared object file".to_string(),
            "No such file or directory".to_string(),
        ],
    );

    let msg = err.to_string();
    assert!(msg.contains("Failed to load library from"));
    assert!(msg.contains("libmediainfo.so.0"));
    assert!(msg.contains("/usr/lib/libmediainfo.so"));
}

#[test]
fn test_file_not_found_error() {
    let err = MediaInfoError::file_not_found("/path/to/missing/file.mp4");
    let msg = err.to_string();
    assert!(msg.contains("/path/to/missing/file.mp4"));
}

#[test]
fn test_parse_error_format() {
    // The exact wording of this message is part of the public contract.
    let err = MediaInfoError::parse_error("video.mp4");
    let msg = err.to_string();
    assert_eq!(
        msg,
        "An error occured while opening video.mp4 with libmediainfo"
    );
}

#[test]
fn test_invalid_input_error() {
    let err = MediaInfoError::invalid_input("File should be opened in binary mode");
    let msg = err.to_string();
    assert_eq!(msg, "File should be opened in binary mode");
}

#[test]
fn test_xml_parse_error() {
    let err = MediaInfoError::xml_parse_error("unexpected end of file");
    let msg = err.to_string();
    assert_eq!(msg, "unexpected end of file");
}

#[test]
fn test_version_detection_failed() {
    let err = MediaInfoError::VersionDetectionFailed;
    let msg = err.to_string();
    assert_eq!(msg, "Could not determine library version");
}

#[test]
fn test_io_error_display_includes_underlying_message() {
    // The reader-protocol path uses `?` to bubble I/O failures up through
    // `MediaInfoError`, so the resulting error must surface the underlying
    // operating system message in a recognisable form.
    let io = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "access denied");
    let err: MediaInfoError = io.into();
    let msg = err.to_string();
    assert!(
        msg.starts_with("I/O error:"),
        "I/O error display should be tagged with an 'I/O error:' prefix, got: {msg}"
    );
    assert!(
        msg.contains("access denied"),
        "I/O error display should include the underlying message, got: {msg}"
    );
}

#[test]
fn test_library_not_found_format_includes_every_attempted_name() {
    // Sanity check that none of the attempted library names are dropped
    // from the formatted error message regardless of how many were tried.
    let names = ["MediaInfo.dll", "libmediainfo.so.0", "libmediainfo.0.dylib"];
    let paths: Vec<String> = names.iter().map(|name| name.to_string()).collect();
    let errors: Vec<String> = names.iter().map(|_| "load error".to_string()).collect();

    let err = MediaInfoError::library_not_found(&paths, &errors);
    let msg = err.to_string();

    for name in names {
        assert!(
            msg.contains(name),
            "error message should include attempted library name {name}"
        );
    }
}

#[test]
fn test_library_mismatch_error_format() {
    // The Display impl must surface both the context library and the
    // conflicting requested library so the caller can tell exactly
    // which override was rejected.
    let err =
        MediaInfoError::library_mismatch("/usr/lib/libmediainfo.so", "/opt/custom/libmediainfo.so");
    let msg = err.to_string();
    assert!(msg.contains("/usr/lib/libmediainfo.so"));
    assert!(msg.contains("/opt/custom/libmediainfo.so"));
    assert!(msg.contains("does not match context library"));
}

#[test]
fn test_library_mismatch_matches_variant() {
    // Callers should be able to pattern-match the variant directly to
    // surface a structured error at the API boundary.
    let err = MediaInfoError::library_mismatch("a.so", "b.so");
    assert!(matches!(err, MediaInfoError::LibraryMismatch { .. }));
}
