//! End-to-end behavioral tests covering the public parse pipeline.

use rsmediainfo::{MediaInfo, MediaInfoContext, MediaInfoError, ParseOptions, ParseOutput};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use tiny_http::{Response, Server};

/// Returns the path to the test data directory.
fn test_data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// Returns the path to a specific test file.
fn test_file(name: &str) -> PathBuf {
    test_data_dir().join(name)
}

// =============================================================================
// XML parsing
// =============================================================================

/// Verifies that parsing sample.xml produces 4 tracks.
#[test]
fn test_populate_tracks_from_xml() {
    let xml_content =
        std::fs::read_to_string(test_file("sample.xml")).expect("Failed to read sample.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");
    assert_eq!(
        mi.tracks().len(),
        4,
        "Expected 4 tracks from sample.xml (General, Video, Audio, Menu)"
    );
}

/// Verifies video track codec and scan type from sample.xml.
#[test]
fn test_valid_video_track_attributes() {
    let xml_content =
        std::fs::read_to_string(test_file("sample.xml")).expect("Failed to read sample.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");

    let video_tracks = mi.video_tracks();
    assert!(
        !video_tracks.is_empty(),
        "Expected at least one video track"
    );

    let video = &video_tracks[0];

    assert_eq!(
        video.get_string("codec"),
        Some("DV"),
        "Video codec should be DV"
    );

    assert_eq!(
        video.get_string("scan_type"),
        Some("Interlaced"),
        "Video scan_type should be Interlaced"
    );
}

/// Verifies that integer attributes on audio tracks are properly converted.
#[test]
fn test_track_integer_attributes() {
    let xml_content =
        std::fs::read_to_string(test_file("sample.xml")).expect("Failed to read sample.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");

    let audio_tracks = mi.audio_tracks();
    assert!(
        !audio_tracks.is_empty(),
        "Expected at least one audio track"
    );

    let audio = &audio_tracks[0];

    let duration = audio.get_int("duration");
    assert!(duration.is_some(), "Audio duration should be present");

    let bit_rate = audio.get_int("bit_rate");
    assert!(bit_rate.is_some(), "Audio bit_rate should be present");

    let sampling_rate = audio.get_int("sampling_rate");
    assert!(
        sampling_rate.is_some(),
        "Audio sampling_rate should be present"
    );
}

/// Verifies handling of repeated attributes (other_* lists).
#[test]
fn test_track_other_attributes() {
    let xml_content =
        std::fs::read_to_string(test_file("sample.xml")).expect("Failed to read sample.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");

    let general_tracks = mi.general_tracks();
    assert!(
        !general_tracks.is_empty(),
        "Expected at least one general track"
    );

    let general = &general_tracks[0];

    let other_file_size = general
        .get_list("other_file_size")
        .expect("other_file_size should be present");
    assert_eq!(
        other_file_size,
        &vec![
            "348 MiB".to_string(),
            "348 MiB".to_string(),
            "348 MiB".to_string(),
            "348 MiB".to_string(),
            "348.2 MiB".to_string()
        ]
    );

    let other_duration = general
        .get_list("other_duration")
        .expect("other_duration should be present");
    assert_eq!(
        other_duration,
        &vec![
            "1mn 1s".to_string(),
            "1mn 1s 394ms".to_string(),
            "1mn 1s".to_string(),
            "00:01:01.394".to_string()
        ]
    );
}

/// Verifies handling of other_format_list in issue100.xml.
#[test]
fn test_track_existing_other_attributes() {
    let xml_content =
        std::fs::read_to_string(test_file("issue100.xml")).expect("Failed to read issue100.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");

    let general_tracks = mi.general_tracks();
    assert!(
        !general_tracks.is_empty(),
        "Expected at least one general track"
    );

    let general = &general_tracks[0];

    assert_eq!(
        general.get_string("other_format_list"),
        Some("RTP / RTP"),
        "other_format_list should be 'RTP / RTP'"
    );
}

/// Verifies that accessing non-existent attributes returns None.
#[test]
fn test_getting_nonexistent_attribute_returns_none() {
    let xml_content =
        std::fs::read_to_string(test_file("sample.xml")).expect("Failed to read sample.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");

    let track = &mi.tracks()[0];

    assert!(
        track.get_string("does_not_exist").is_none(),
        "Non-existent attribute should return None"
    );
}

// =============================================================================
// Invalid XML
// =============================================================================

/// Verifies that parsing invalid XML returns an error.
/// NOTE: The invalid.xml file in the test data is actually well-formed XML,
/// so this test creates truly invalid XML to verify error handling.
#[test]
fn test_parse_invalid_xml_returns_error() {
    let malformed_xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>MKV
</track>
</File>"#;

    let result = MediaInfo::from_xml(malformed_xml);
    assert!(
        result.is_err(),
        "Parsing invalid XML should return an error"
    );
}

// =============================================================================
// Cover data
// =============================================================================

/// Verifies cover data extraction produces correct base64 string.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_cover_data() {
    let opts = ParseOptions::new().cover_data(true);
    let mi = MediaInfo::parse_media_info_with_options(&test_file("sample_with_cover.mp3"), &opts)
        .expect("Failed to parse media file");

    let general = &mi.general_tracks()[0];

    let expected_cover = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACXBIWXMAAAAAAA\
                          AAAQCEeRdzAAAADUlEQVR4nGP4x8DwHwAE/AH+QSRCQgAAAABJRU5ErkJggg==";

    assert_eq!(
        general.get_string("cover_data"),
        Some(expected_cover),
        "Cover data should match expected base64 string"
    );
}

/// Verifies that cover data is *not* surfaced by default.
///
/// When `cover_data` is left at its default of `false`, parsing a file that
/// contains an embedded cover image must report `cover_data == None` on the
/// general track. The check is gated on the underlying library being recent
/// enough to support the `Cover_Data` option at all (18.3+). Older builds
/// emit cover data unconditionally and have no way to suppress it, so the
/// test simply skips the assertion on those.
///
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_no_cover_data() {
    use rsmediainfo::mediainfo::LibVersion;

    let opts = ParseOptions::new();
    let mi = MediaInfo::parse_media_info_with_options(&test_file("sample_with_cover.mp3"), &opts)
        .expect("Failed to parse media file with default options");

    let general = &mi.general_tracks()[0];

    let (_version_str, version) =
        MediaInfo::library_version(None).expect("Failed to detect library version");

    if version >= LibVersion::new(18, 3, 0) {
        assert!(
            general.get_string("cover_data").is_none(),
            "cover_data should be absent when the option is left at the default false"
        );
    }
}

// =============================================================================
// Track-type shortcut accessors
// =============================================================================

/// Verifies empty track type lists return empty vectors.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_empty_track_list() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mp4")).expect("Failed to parse media file");

    assert!(
        mi.text_tracks().is_empty(),
        "text_tracks should be empty for sample.mp4"
    );
}

/// Verifies the `text_tracks` shortcut against a file that carries a single
/// text stream.
///
/// `sample.mkv` is known to expose exactly one text track, and the underlying
/// library reports its `kind_of_stream` attribute as the literal string
/// `"Text"`. The shortcut accessor must surface that track in the same form.
///
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_text_tracks_shortcut() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mkv")).expect("Failed to parse sample.mkv");

    let text_tracks = mi.text_tracks();
    assert_eq!(
        text_tracks.len(),
        1,
        "Expected exactly one text track in sample.mkv"
    );
    assert_eq!(
        text_tracks[0].get_string("kind_of_stream"),
        Some("Text"),
        "kind_of_stream on the first text track should be 'Text'"
    );
}

/// Verifies the `image_tracks` shortcut against a single-pixel image.
///
/// `empty.gif` is a 1x1 pixel GIF that the underlying library reports as a
/// single image track with `width == 1`. The shortcut accessor must return
/// that track and the integer width must be promoted to its native type.
///
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_image_tracks_shortcut() {
    let mi =
        MediaInfo::parse_media_info(&test_file("empty.gif")).expect("Failed to parse empty.gif");

    let image_tracks = mi.image_tracks();
    assert_eq!(
        image_tracks.len(),
        1,
        "Expected exactly one image track in empty.gif"
    );
    assert_eq!(
        image_tracks[0].get_int("width"),
        Some(1),
        "Image width should be 1 pixel"
    );
}

/// Verifies the `menu_tracks` shortcut against a file that carries a menu
/// stream.
///
/// `sample.mkv` is known to expose a menu track whose `kind_of_stream`
/// attribute is reported as the literal string `"Menu"`. The shortcut
/// accessor must return that track in the same form.
///
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_menu_tracks_shortcut() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mkv")).expect("Failed to parse sample.mkv");

    let menu_tracks = mi.menu_tracks();
    assert_eq!(
        menu_tracks.len(),
        1,
        "Expected exactly one menu track in sample.mkv"
    );
    assert_eq!(
        menu_tracks[0].get_string("kind_of_stream"),
        Some("Menu"),
        "kind_of_stream on the first menu track should be 'Menu'"
    );
}

/// Verifies Other track parsing from other_track.xml.
#[test]
fn test_other_tracks() {
    let xml_content = std::fs::read_to_string(test_file("other_track.xml"))
        .expect("Failed to read other_track.xml");
    let mi = MediaInfo::from_xml(&xml_content).expect("Failed to parse XML");

    assert_eq!(
        mi.other_tracks().len(),
        2,
        "Expected 2 Other tracks in other_track.xml"
    );

    assert_eq!(
        mi.other_tracks()[0].get_string("type"),
        Some("Time code"),
        "First Other track type should be 'Time code'"
    );
}

// =============================================================================
// Equality and serde round-trip
// =============================================================================

/// Verifies MediaInfo equality comparison.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_mediainfo_equality_with_real_files() {
    let mi1 = MediaInfo::parse_media_info(&test_file("sample_with_cover.mp3"))
        .expect("Failed to parse mp3 file");
    let mi2 = MediaInfo::parse_media_info(&test_file("sample_with_cover.mp3"))
        .expect("Failed to parse mp3 file");
    let mi3 =
        MediaInfo::parse_media_info(&test_file("sample.mp4")).expect("Failed to parse mp4 file");

    assert_eq!(mi1, mi2, "Same file should produce equal MediaInfo");

    assert_ne!(
        mi1, mi3,
        "Different files should produce different MediaInfo"
    );
}

/// Verifies serde serialization/deserialization roundtrip.
#[test]
fn test_serde_roundtrip() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>MKV</Format>
<Duration>3000</Duration>
</track>
<track type="Video">
<Format>AVC</Format>
</track>
</File>"#;

    let mi = MediaInfo::from_xml(xml).expect("Failed to parse XML");

    let json_str = mi.to_json().expect("Failed to serialize to JSON");

    let parsed: serde_json::Value = serde_json::from_str(&json_str).expect("Failed to parse JSON");

    assert!(parsed.get("tracks").is_some());
    let tracks = parsed["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 2);
}

// =============================================================================
// Raw text output formats
// =============================================================================

/// Verifies text output contains the expected stream size.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_text_output() {
    let output = MediaInfo::parse_to_string(test_file("sample.mp4"), "")
        .expect("Failed to parse with text output");

    assert!(output.contains("Stream size"), "Expected Stream size field");
    assert!(output.contains("373836"), "Expected stream size value");
}

/// Verifies JSON output parsing and expected file size.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_json_output() {
    let output = MediaInfo::parse_to_string(test_file("sample.mp4"), "JSON")
        .expect("Failed to parse with JSON output");

    let parsed: serde_json::Value =
        serde_json::from_str(&output).expect("JSON output should be valid");
    assert_eq!(
        parsed["media"]["track"][0]["FileSize"].as_str(),
        Some("404567"),
        "Expected file size value"
    );
}

/// Verifies output selection returns raw output with options.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_with_options_output_selection() {
    let opts = ParseOptions::new().output("JSON");
    let result = MediaInfo::parse_with_options(&test_file("sample.mp4"), &opts)
        .expect("Failed to parse with options");

    let output = match result {
        ParseOutput::Output(text) => text,
        ParseOutput::MediaInfo(_) => panic!("Expected raw output for JSON format"),
    };

    let parsed: serde_json::Value =
        serde_json::from_str(&output).expect("JSON output should be valid");
    assert_eq!(
        parsed["media"]["track"][0]["FileSize"].as_str(),
        Some("404567"),
        "Expected file size value"
    );
}

/// Verifies custom output format templates work.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parameter_output() {
    let output = MediaInfo::parse_to_string(test_file("sample.mp4"), "General;%FileSize%")
        .expect("Failed to parse with custom output");

    assert_eq!(
        output.trim(),
        "404567",
        "Custom output should return file size"
    );
}

// =============================================================================
// Reader-based parsing
// =============================================================================

/// Verifies parsing from file-like objects (readers).
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_from_reader() {
    let file = File::open(test_file("sample.mp4")).expect("Failed to open file");
    let mut reader = BufReader::new(file);

    let mi = MediaInfo::parse_media_info(&mut reader).expect("Failed to parse from reader");

    // Should have at least 2 tracks (General + Video/Audio)
    assert!(
        mi.tracks().len() >= 2,
        "Expected at least 2 tracks from sample.mp4"
    );
}

// =============================================================================
// Library loading and detection
// =============================================================================

/// Verifies can_parse returns true when library is available.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_can_parse_returns_true() {
    assert!(
        MediaInfo::can_parse(None),
        "can_parse should return true when library is available"
    );
}

/// Verifies correct track count from sample.mp4.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_track_count() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mp4")).expect("Failed to parse sample.mp4");

    assert_eq!(mi.tracks().len(), 3, "Expected 3 tracks in sample.mp4");
}

/// Verifies correct track types in sample.mp4.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_track_types() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mp4")).expect("Failed to parse sample.mp4");

    assert_eq!(
        mi.tracks()[1].track_type(),
        "Video",
        "Second track should be Video"
    );
    assert_eq!(
        mi.tracks()[2].track_type(),
        "Audio",
        "Third track should be Audio"
    );
}

/// Verifies specific track details from sample.mp4.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_track_details() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mp4")).expect("Failed to parse sample.mp4");

    let video = &mi.video_tracks()[0];
    let audio = &mi.audio_tracks()[0];

    assert_eq!(
        video.get_string("format"),
        Some("AVC"),
        "Video format should be AVC"
    );
    assert_eq!(
        audio.get_string("format"),
        Some("AAC"),
        "Audio format should be AAC"
    );

    assert_eq!(
        video.get_int("duration"),
        Some(958),
        "Video duration should be 958"
    );
    assert_eq!(
        audio.get_int("duration"),
        Some(980),
        "Audio duration should be 980"
    );
}

/// Verifies the full option provides additional details.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_full_option() {
    let mi_full = MediaInfo::parse_media_info(&test_file("sample.mp4"))
        .expect("Failed to parse with full=true");

    let opts = ParseOptions::new().full(false);
    let mi_not_full = MediaInfo::parse_media_info_with_options(&test_file("sample.mp4"), &opts)
        .expect("Failed to parse with full=false");

    let general_full = &mi_full.general_tracks()[0];
    let general_not_full = &mi_not_full.general_tracks()[0];

    assert_eq!(
        general_full.get_string("footersize"),
        Some("59"),
        "footersize should be '59' when full=true"
    );
    assert!(
        general_not_full.get_string("footersize").is_none(),
        "footersize should be None when full=false"
    );
}

/// Verifies error when specifying non-existent library.
#[test]
fn test_error_on_nonexistent_library() {
    let nonexistent = std::path::Path::new("/tmp/nonexistent-libmediainfo-12345.so");
    let result = MediaInfo::can_parse(Some(nonexistent));

    assert!(
        !result,
        "can_parse with non-existent library should return false"
    );
}

#[test]
fn test_parse_with_invalid_library_path_returns_error_message() {
    let tmp_dir = std::env::temp_dir();
    let library_path = tmp_dir.join("mediainfo-does-not-exist.dll");
    let opts = ParseOptions::new().library_file(&library_path);

    let media_path = test_file("sample.mp4");
    let result = MediaInfo::parse_media_info_with_options(media_path.as_path(), &opts);

    match result {
        Err(err @ MediaInfoError::LibraryNotFound { .. }) => {
            let message = err.to_string();
            assert!(
                message.contains("Failed to load library from"),
                "expected library load failure message"
            );
            assert!(
                message.contains(library_path.to_string_lossy().as_ref()),
                "expected error message to include library path"
            );
        }
        Err(_) => panic!("expected library load failure"),
        Ok(_) => panic!("expected library load failure"),
    }
}

// =============================================================================
// Missing files
// =============================================================================

/// Verifies FileNotFoundError for non-existent files.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_nonexistent_file_returns_error() {
    let result = MediaInfo::parse_media_info(&test_file("this_file_does_not_exist.mp4"));

    assert!(
        result.is_err(),
        "Parsing non-existent file should return an error"
    );

    if let Err(MediaInfoError::FileNotFound(path)) = result {
        assert!(
            path.to_string_lossy().contains("this_file_does_not_exist"),
            "Error should contain the file name"
        );
    } else {
        panic!("Expected FileNotFound error");
    }
}

// =============================================================================
// Runtime errors
// =============================================================================

/// Verifies unsupported URL schemes return a parse error.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_invalid_url() {
    let result = MediaInfo::parse_media_info("unsupportedscheme://");
    assert!(
        matches!(result, Err(MediaInfoError::ParseError { .. })),
        "Expected parse error for unsupported URL scheme"
    );
}

// =============================================================================
// Unicode handling
// =============================================================================

/// Verifies Unicode character handling in parsed output.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_unicode_in_parsed_output() {
    let mi =
        MediaInfo::parse_media_info(&test_file("sample.mkv")).expect("Failed to parse sample.mkv");

    let general = &mi.general_tracks()[0];

    let expected_title = "Dès Noël où un zéphyr haï me vêt de glaçons \
                          würmiens je dîne d’exquis rôtis de bœuf au kir à \
                          l’aÿ d’âge mûr & cætera !";

    assert_eq!(
        general.get_string("title"),
        Some(expected_title),
        "Title should contain Unicode characters"
    );
}

/// Verifies parsing files with Unicode names.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_unicode_filename() {
    let mi = MediaInfo::parse_media_info(&test_file("accentué.txt"))
        .expect("Failed to parse Unicode filename");

    assert_eq!(mi.tracks().len(), 1, "Expected 1 track from accentué.txt");
}

// =============================================================================
// Legacy stream display option
// =============================================================================

/// Verifies legacy_stream_display option changes output format.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_legacy_stream_display() {
    let mi_normal = MediaInfo::parse_media_info(&test_file("aac_he_v2.aac"))
        .expect("Failed to parse aac_he_v2.aac");

    let opts = ParseOptions::new().legacy_stream_display(true);
    let mi_legacy = MediaInfo::parse_media_info_with_options(&test_file("aac_he_v2.aac"), &opts)
        .expect("Failed to parse with legacy_stream_display");

    let audio_normal = &mi_normal.audio_tracks()[0];
    let audio_legacy = &mi_legacy.audio_tracks()[0];

    assert_eq!(
        audio_normal.get_int("channel_s"),
        Some(2),
        "Normal channel_s should be 2"
    );
    assert_eq!(
        audio_legacy.get_string("channel_s"),
        Some("2 / 1 / 1"),
        "Legacy channel_s should be '2 / 1 / 1'"
    );
}

// =============================================================================
// Parse speed option
// =============================================================================

/// Verifies parse_speed option affects output detail.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_speed() {
    let opts = ParseOptions::new().parse_speed(1.0);
    let mi = MediaInfo::parse_media_info_with_options(
        &test_file("vbr_requires_parsespeed_1.mp4"),
        &opts,
    )
    .expect("Failed to parse with parse_speed=1");

    assert_eq!(
        mi.tracks()[2].get_string("stream_size"),
        Some("3353 / 45"),
        "stream_size should have specific value with parse_speed=1"
    );
}

// =============================================================================
// Thread Safety Tests
// =============================================================================

/// Verifies parsing from multiple threads produces consistent results.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_thread_safety() {
    use std::sync::{Arc, Mutex};
    use std::thread;

    let path = test_file("sample.mp4");

    let expected = MediaInfo::parse_media_info(&path).expect("Failed to parse expected result");
    let expected_data = expected.to_data();

    let results = Arc::new(Mutex::new(Vec::new()));
    let mut handles = vec![];

    for _ in 0..100 {
        let path_clone = path.clone();
        let results_clone = Arc::clone(&results);

        let handle = thread::spawn(move || {
            if let Ok(mi) = MediaInfo::parse_media_info(&path_clone) {
                let data = mi.to_data();
                results_clone.lock().unwrap().push(data);
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread panicked");
    }

    let results_vec = results.lock().unwrap();
    assert_eq!(
        results_vec.len(),
        100,
        "All 100 threads should produce results"
    );

    for (i, result) in results_vec.iter().enumerate() {
        assert_eq!(
            result, &expected_data,
            "Thread {} produced different result",
            i
        );
    }
}

// =============================================================================
// File-like Returns Same Test
// =============================================================================

/// Verifies parsing from file path and reader produces same results.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_filelike_returns_same() {
    let path = test_file("sample.mp4");

    let mi_from_path = MediaInfo::parse_media_info(&path).expect("Failed to parse from path");

    let file = File::open(&path).expect("Failed to open file");
    let mut reader = BufReader::new(file);
    let mi_from_reader =
        MediaInfo::parse_media_info(&mut reader).expect("Failed to parse from reader");

    // Compare non-General tracks (General may have minor differences)
    for (track_path, track_reader) in mi_from_path
        .tracks()
        .iter()
        .zip(mi_from_reader.tracks().iter())
    {
        if track_path.track_type() != "General" {
            assert_eq!(
                track_path.to_data(),
                track_reader.to_data(),
                "Track {} should match between path and reader parsing",
                track_path.track_type()
            );
        }
    }
}

/// Verifies that a non-default `buffer_size` exercises the chunked
/// buffer-protocol loop and still produces results identical to the default.
///
/// A 1 KiB buffer guarantees the reader loop runs many iterations and
/// repeatedly calls `Open_Buffer_Continue`, which is the path most likely to
/// regress if the buffer wiring or seek handling ever drifts.
///
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_buffer_size_small_chunks_match_default() {
    let path = test_file("sample.mp4");

    // Baseline: parse via the default reader buffer size.
    let baseline_file = File::open(&path).expect("Failed to open file for baseline");
    let mut baseline_reader = BufReader::new(baseline_file);
    let baseline =
        MediaInfo::parse_media_info(&mut baseline_reader).expect("Failed to parse baseline reader");

    // Forced small chunks: 1 KiB pushes the buffer-protocol loop through many
    // iterations and triggers seek-back logic when the library asks for it.
    let small_opts = ParseOptions::new().buffer_size(Some(1024));
    let small_file = File::open(&path).expect("Failed to open file for small buffer");
    let mut small_reader = BufReader::new(small_file);
    let small = MediaInfo::parse_media_info_with_options(&mut small_reader, &small_opts)
        .expect("Failed to parse with small buffer_size");

    assert_eq!(
        small.tracks().len(),
        baseline.tracks().len(),
        "small buffer parse should produce the same number of tracks as the default"
    );

    // Compare non-General tracks; the General track can hold reader-specific
    // bookkeeping (file name, file size) that legitimately differs between runs.
    for (small_track, baseline_track) in small.tracks().iter().zip(baseline.tracks().iter()) {
        if small_track.track_type() != "General" {
            assert_eq!(
                small_track.to_data(),
                baseline_track.to_data(),
                "Track {} should match between small and default buffer sizes",
                small_track.track_type()
            );
        }
    }
}

/// Verifies that `buffer_size = None` consumes the reader in a single call
/// without crashing and produces a structurally consistent `MediaInfo`.
///
/// The one-shot and chunked code paths feed the underlying library data in
/// fundamentally different shapes, so the library is free to surface a
/// different set of optional attributes between the two. The contract this
/// test pins down is the stable subset every consumer relies on:
///
///   - the same number of tracks
///   - the same per-track types in the same order
///   - the same `track_id`, `format`, and `duration` on the non-General tracks
///
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_buffer_size_none_reads_in_one_shot() {
    let path = test_file("sample.mp4");

    let baseline_file = File::open(&path).expect("Failed to open file for baseline");
    let mut baseline_reader = BufReader::new(baseline_file);
    let baseline =
        MediaInfo::parse_media_info(&mut baseline_reader).expect("Failed to parse baseline reader");

    let one_shot_opts = ParseOptions::new().buffer_size(None);
    let one_shot_file = File::open(&path).expect("Failed to open file for one-shot");
    let mut one_shot_reader = BufReader::new(one_shot_file);
    let one_shot = MediaInfo::parse_media_info_with_options(&mut one_shot_reader, &one_shot_opts)
        .expect("Failed to parse with buffer_size = None");

    assert_eq!(
        one_shot.tracks().len(),
        baseline.tracks().len(),
        "one-shot reader parse should produce the same number of tracks"
    );

    for (one_track, baseline_track) in one_shot.tracks().iter().zip(baseline.tracks().iter()) {
        // Track types must line up in order — anything else means we lost a
        // track or got it back in a different order.
        assert_eq!(
            one_track.track_type(),
            baseline_track.track_type(),
            "track type at the same index should match between one-shot and default reader paths"
        );

        // Pin the stable identity attributes that every consumer depends on.
        // Other attributes can legitimately differ between code paths because
        // the library may surface more or less detail depending on how data
        // is fed to it.
        if one_track.track_type() != "General" {
            assert_eq!(
                one_track.get_int("track_id"),
                baseline_track.get_int("track_id"),
                "track_id should match between one-shot and default reader paths"
            );
            assert_eq!(
                one_track.get_string("format"),
                baseline_track.get_string("format"),
                "format should match between one-shot and default reader paths"
            );
            assert_eq!(
                one_track.get_int("duration"),
                baseline_track.get_int("duration"),
                "duration should match between one-shot and default reader paths"
            );
        }
    }
}

// =============================================================================
// Track parsing edge cases
// =============================================================================

/// Verifies parsing a file with known track count.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_track_parsing_issue55() {
    let mi = MediaInfo::parse_media_info(&test_file("issue55.flv"))
        .expect("Failed to parse issue55.flv");
    assert_eq!(mi.tracks().len(), 2, "Expected 2 tracks in issue55.flv");
}

// =============================================================================
// Custom mediainfo options
// =============================================================================

/// Verifies custom options are reset to defaults when supported.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_mediainfo_options_reset() {
    let (_version_str, version) = match MediaInfo::library_version(None) {
        Ok(result) => result,
        Err(_) => return,
    };

    if version < rsmediainfo::mediainfo::LibVersion::new(19, 9, 0) {
        return;
    }

    let mut options = std::collections::HashMap::new();
    options.insert("Language".to_string(), "raw".to_string());

    let raw_opts = ParseOptions::new().mediainfo_options(options);
    let raw = MediaInfo::parse_media_info_with_options(&test_file("sample.mkv"), &raw_opts)
        .expect("Failed to parse with custom options");

    let normal = MediaInfo::parse_media_info(&test_file("sample.mkv"))
        .expect("Failed to parse with defaults");

    let raw_track = &raw.tracks()[1];
    let normal_track = &normal.tracks()[1];

    assert_eq!(raw_track.get_string("language"), Some("en"));
    assert_eq!(
        normal_track
            .get_list("other_language")
            .and_then(|list| list.first().map(|s| s.as_str())),
        Some("English")
    );
}

// =============================================================================
// URL Parsing Tests
// =============================================================================

/// Verifies parsing from HTTP URLs.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_parse_url() {
    let data = std::fs::read(test_file("sample.mkv")).expect("Failed to read sample.mkv");

    // Bind to an ephemeral port for a simple one-shot response.
    let server = Server::http("127.0.0.1:0").expect("Failed to start HTTP server");
    let addr = server.server_addr().to_string();

    std::thread::spawn(move || {
        if let Ok(request) = server.recv() {
            let response = Response::from_data(data);
            let _ = request.respond(response);
        }
    });

    let url = format!("http://{}/sample.mkv", addr);
    let mi = MediaInfo::parse_media_info(&url).expect("Failed to parse URL");
    assert_eq!(mi.tracks().len(), 3, "Expected 3 tracks from URL");
}

/// Verifies URL parsing works through a reusable [`MediaInfoContext`].
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_context_url_parse() {
    // Mirror of `test_parse_url` but driven through a shared context
    // so the URL parse path also exercises the reuse-friendly code.
    let data = std::fs::read(test_file("sample.mkv")).expect("Failed to read sample.mkv");

    let server = Server::http("127.0.0.1:0").expect("Failed to start HTTP server");
    let addr = server.server_addr().to_string();

    std::thread::spawn(move || {
        if let Ok(request) = server.recv() {
            let response = Response::from_data(data);
            let _ = request.respond(response);
        }
    });

    let url = format!("http://{}/sample.mkv", addr);
    let ctx = MediaInfoContext::new().expect("Failed to construct context");
    let mi = ctx
        .parse_media_info(url.as_str())
        .expect("Failed to parse URL through context");
    assert_eq!(
        mi.tracks().len(),
        3,
        "Expected 3 tracks from URL via context"
    );
}

/// Verifies parsing from many threads through a shared context produces consistent results.
#[test]
#[ignore = "Requires libmediainfo installation"]
fn test_thread_safety_context() {
    use std::sync::{Arc, Mutex};
    use std::thread;

    let path = test_file("sample.mp4");
    let ctx = Arc::new(MediaInfoContext::new().expect("Failed to construct context"));

    let expected = ctx
        .parse_media_info_path(&path)
        .expect("Failed to parse expected result");
    let expected_data = expected.to_data();

    let results = Arc::new(Mutex::new(Vec::new()));
    let mut handles = vec![];

    for _ in 0..100 {
        let path_clone = path.clone();
        let ctx_clone = Arc::clone(&ctx);
        let results_clone = Arc::clone(&results);

        let handle = thread::spawn(move || {
            if let Ok(mi) = ctx_clone.parse_media_info_path(&path_clone) {
                let data = mi.to_data();
                results_clone.lock().unwrap().push(data);
            }
        });
        handles.push(handle);
    }

    for handle in handles {
        handle.join().expect("Thread panicked");
    }

    let results_vec = results.lock().unwrap();
    assert_eq!(
        results_vec.len(),
        100,
        "All 100 threads should produce results through the shared context"
    );

    for (i, result) in results_vec.iter().enumerate() {
        assert_eq!(
            result, &expected_data,
            "Thread {} produced different result through the shared context",
            i
        );
    }
}
