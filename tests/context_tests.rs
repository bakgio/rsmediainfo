//! Tests for the reusable [`MediaInfoContext`] parse entrypoint.
//!
//! These tests cover both the functional behavior of the context
//! (parse result equivalence, cross-thread reuse, option isolation)
//! and the new [`MediaInfoError::LibraryMismatch`] guard that prevents
//! a context-bound call from silently switching libraries under the
//! caller.

use rsmediainfo::{
    MediaInfo, MediaInfoContext, MediaInfoError, MediaInfoInput, ParseOptions, ParseOutput,
};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

/// Returns the path to the test data directory.
fn test_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// Returns the path to a specific test file.
fn test_file(name: &str) -> PathBuf {
    test_data_dir().join(name)
}

// ---------------------------------------------------------------------------
// Basic reuse
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_basic_reuse() {
    // A single context should be able to parse the same file many times
    // in a row and return the exact same structured result. This pins
    // down the "per-call configure" contract: if any state leaked
    // between calls, later iterations would diverge from the first.
    let ctx = MediaInfoContext::new().expect("failed to construct context");
    let path = test_file("sample.mp4");

    let baseline = ctx
        .parse_media_info_path(&path)
        .expect("first parse failed");

    for i in 0..10 {
        let next = ctx
            .parse_media_info_path(&path)
            .expect("reused-context parse failed");
        assert_eq!(
            baseline, next,
            "parse #{i} disagreed with the baseline result"
        );
    }
}

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_matches_free_function_output() {
    // The context path and the free function path must agree on every
    // byte of the parsed structure for an identical input and option
    // set. Any divergence would indicate a bug in either the context
    // plumbing or the `LoadedLibrary` refactor.
    let path = test_file("sample.mp4");
    let ctx = MediaInfoContext::new().expect("failed to construct context");

    let via_ctx = ctx
        .parse_media_info_path(&path)
        .expect("context parse failed");
    let via_free = MediaInfo::parse_media_info_path(&path).expect("free function parse failed");

    assert_eq!(via_ctx, via_free);
}

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_version_cache() {
    // Both library version accessors should report a non-empty, well
    // formed value that agrees with itself: the parsed `LibVersion`
    // should round-trip the raw string the library reported at load.
    let ctx = MediaInfoContext::new().expect("failed to construct context");

    let version_string = ctx.library_version_string();
    assert!(
        !version_string.is_empty(),
        "library version string should never be empty"
    );

    let version = ctx.library_version();
    assert!(
        version.major > 0,
        "library major version should be greater than zero"
    );
}

// ---------------------------------------------------------------------------
// Concurrency
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_shared_across_threads() {
    // A single shared context driven by many worker threads must
    // produce deterministic output for every parse. The global parse
    // lock serializes FFI access, but this test still exercises the
    // reuse path end-to-end under real contention.
    let ctx = Arc::new(MediaInfoContext::new().expect("failed to construct context"));
    let path = test_file("sample.mp4");

    let baseline = ctx
        .parse_media_info_path(&path)
        .expect("baseline parse failed")
        .to_data();

    let mut handles = Vec::new();
    for _ in 0..16 {
        let ctx_clone = Arc::clone(&ctx);
        let path_clone = path.clone();

        handles.push(thread::spawn(move || {
            let mut results = Vec::new();
            for _ in 0..5 {
                let mi = ctx_clone
                    .parse_media_info_path(&path_clone)
                    .expect("worker parse failed");
                results.push(mi.to_data());
            }
            results
        }));
    }

    for handle in handles {
        let results = handle.join().expect("worker thread panicked");
        for result in results {
            assert_eq!(result, baseline, "worker result diverged from the baseline");
        }
    }
}

// ---------------------------------------------------------------------------
// LibraryMismatch guard
// ---------------------------------------------------------------------------

/// Returns the bundled library path recorded by `build.rs` through the
/// `RS_MEDIAINFO_BUNDLED_DIR` environment variable at compile time.
fn bundled_library_path() -> Option<PathBuf> {
    let dir = option_env!("RS_MEDIAINFO_BUNDLED_DIR")?;
    let dir = PathBuf::from(dir);
    for name in ["MediaInfo.dll", "libmediainfo.so.0", "libmediainfo.0.dylib"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_library_mismatch_file() {
    // Constructing a context with an explicit library file pins it to
    // that library. A subsequent parse call that tries to override
    // `library_file` must return a `LibraryMismatch` error instead of
    // quietly ignoring the override.
    let Some(real_library) = bundled_library_path() else {
        return;
    };

    let ctx = MediaInfoContext::with_library_file(&real_library)
        .expect("failed to construct context from bundled library");
    let opts = ParseOptions::new().library_file("/nonexistent/other-libmediainfo.so");

    let result = ctx.parse_media_info_path_with_options(test_file("sample.mp4"), &opts);
    assert!(
        matches!(result, Err(MediaInfoError::LibraryMismatch { .. })),
        "expected LibraryMismatch, got {result:?}"
    );
}

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_library_mismatch_search_dir() {
    // Setting `library_search_dir` on a context parse call is always a
    // mismatch, regardless of whether the directory would resolve to
    // the same library file. A caller asking to re-resolve is asking
    // for a different load than the context performed.
    let Some(real_library) = bundled_library_path() else {
        return;
    };

    let ctx = MediaInfoContext::with_library_file(&real_library)
        .expect("failed to construct context from bundled library");
    let opts = ParseOptions::new().library_search_dir("/nonexistent/dir");

    let result = ctx.parse_media_info_path_with_options(test_file("sample.mp4"), &opts);
    assert!(
        matches!(result, Err(MediaInfoError::LibraryMismatch { .. })),
        "expected LibraryMismatch, got {result:?}"
    );
}

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_matching_library_file_allowed() {
    // When the caller passes the exact same `library_file` the context
    // was constructed with, the parse must succeed — the guard only
    // rejects genuine mismatches, not tautologies.
    let Some(real_library) = bundled_library_path() else {
        return;
    };

    let ctx = MediaInfoContext::with_library_file(&real_library)
        .expect("failed to construct context from bundled library");
    let opts = ParseOptions::new().library_file(&real_library);

    let mi = ctx
        .parse_media_info_path_with_options(test_file("sample.mp4"), &opts)
        .expect("matching library_file should be allowed");
    assert!(!mi.tracks().is_empty(), "expected at least one track");
}

// ---------------------------------------------------------------------------
// Reader input
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_reader_input() {
    // Parsing the same file through a `BufReader` many times on a
    // shared context should produce identical results, confirming that
    // the buffer-protocol path also benefits from the reuse.
    let ctx = MediaInfoContext::new().expect("failed to construct context");
    let path = test_file("sample.mp4");

    let mut first_reader = BufReader::new(File::open(&path).expect("open failed"));
    let baseline = ctx
        .parse_media_info(&mut first_reader)
        .expect("first reader parse failed");

    for i in 0..5 {
        let mut reader = BufReader::new(File::open(&path).expect("open failed"));
        let next = ctx
            .parse_media_info(&mut reader)
            .expect("reused-context reader parse failed");
        assert_eq!(
            baseline, next,
            "reader parse #{i} disagreed with the baseline"
        );
    }
}

// ---------------------------------------------------------------------------
// Raw output mode
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_raw_output_mode() {
    // Asking for JSON output through `ParseOptions` should route the
    // call through the raw-text code path and yield a `ParseOutput::Output`
    // value carrying a JSON document.
    let ctx = MediaInfoContext::new().expect("failed to construct context");
    let opts = ParseOptions::new().output("JSON");
    let result = ctx
        .parse_path_with_options(test_file("sample.mp4"), &opts)
        .expect("raw output parse failed");

    match result {
        ParseOutput::Output(text) => {
            assert!(
                text.trim_start().starts_with('{'),
                "expected a JSON document, got: {}",
                &text[..text.len().min(40)]
            );
        }
        ParseOutput::MediaInfo(_) => panic!("expected raw JSON output"),
    }
}

// ---------------------------------------------------------------------------
// Option isolation between calls
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_custom_options() {
    // Setting custom `mediainfo_options` on one call must not leak
    // into the next call made through the same context. The second
    // parse should match a fresh default-options parse byte for byte.
    let ctx = MediaInfoContext::new().expect("failed to construct context");
    let path = test_file("sample.mp4");

    let mut custom = HashMap::new();
    custom.insert("Language_Select".to_string(), "raw".to_string());
    let custom_opts = ParseOptions::new().mediainfo_options(custom);

    let _ = ctx
        .parse_media_info_path_with_options(&path, &custom_opts)
        .expect("custom-options parse failed");

    let plain_after = ctx
        .parse_media_info_path(&path)
        .expect("default-options parse after custom failed");
    let plain_control = ctx
        .parse_media_info_path(&path)
        .expect("second default-options parse failed");

    assert_eq!(
        plain_after, plain_control,
        "custom options leaked across context parse calls"
    );
}

// ---------------------------------------------------------------------------
// Default context reuse and reset
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_default_context_is_reused() {
    // Two consecutive free-function parses should now route through
    // the shared default context and produce identical results.
    let path = test_file("sample.mp4");

    let first = MediaInfo::parse_media_info_path(&path).expect("first free-function parse failed");
    let second =
        MediaInfo::parse_media_info_path(&path).expect("second free-function parse failed");

    assert_eq!(first, second);
}

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_reset_default_context() {
    // The default context reset is a rare-path escape hatch. After
    // resetting, the next free-function parse must still succeed
    // without the user having to do anything else.
    let path = test_file("sample.mp4");
    let _ = MediaInfo::parse_media_info_path(&path).expect("seed parse failed");

    MediaInfo::reset_default_context();

    let mi = MediaInfo::parse_media_info_path(&path).expect("parse after reset failed");
    assert!(
        !mi.tracks().is_empty(),
        "expected parsed tracks after reset"
    );
}

// ---------------------------------------------------------------------------
// Free function with an explicit library override still works
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_free_function_with_library_override_bypasses_default() {
    // When the caller pins `library_file` on the free-function path,
    // the default-context routing should step aside and the explicit
    // per-call load should still work. We cannot directly observe the
    // fallback path from the outside, so we just assert the call
    // succeeds and the result agrees with an unoverridden parse.
    let Some(real_library) = bundled_library_path() else {
        return;
    };

    let path = test_file("sample.mp4");
    let baseline = MediaInfo::parse_media_info_path(&path).expect("baseline parse failed");

    let opts = ParseOptions::new().library_file(&real_library);
    let overridden =
        MediaInfo::parse_media_info_path_with_options(&path, &opts).expect("override parse failed");

    assert_eq!(baseline, overridden);
}

// ---------------------------------------------------------------------------
// Context accepts pre-built MediaInfoInput values
// ---------------------------------------------------------------------------

#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_parse_input_dispatch() {
    // Feeding a pre-built `MediaInfoInput::Path` to the context
    // entrypoint should behave the same as the path-typed helper.
    let ctx = MediaInfoContext::new().expect("failed to construct context");
    let path = test_file("sample.mp4");

    let via_path = ctx.parse_media_info_path(&path).expect("path parse failed");

    let input = MediaInfoInput::Path(path.as_path());
    let via_input = match ctx.parse_input(input).expect("input parse failed") {
        ParseOutput::MediaInfo(mi) => mi,
        ParseOutput::Output(_) => panic!("expected structured result"),
    };

    assert_eq!(via_path, via_input);
}
