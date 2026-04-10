//! Public-API unit tests for the `MediaInfo`, `LibVersion`, and `ParseOptions`
//! types.
//!
//! These tests focus on small, deterministic, library-independent behaviors:
//! version string parsing, feature flag detection, builder patterns, structural
//! XML parsing, equality, and source dispatch. Tests that exercise the
//! underlying media library live in the integration suite alongside this file.

use rsmediainfo::mediainfo::LibVersion;
use rsmediainfo::{
    EncodingErrorMode, MediaInfo, MediaInfoError, MediaInfoInput, MediaInfoSource, ParseOptions,
    ReadSeek,
};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// LibVersion
// ---------------------------------------------------------------------------

#[test]
fn test_lib_version_parsing() {
    let v = LibVersion::parse("20.09").unwrap();
    assert_eq!(v.major, 20);
    assert_eq!(v.minor, 9);
    assert_eq!(v.patch, 0);

    let v = LibVersion::parse("21.3.0").unwrap();
    assert_eq!(v.major, 21);
    assert_eq!(v.minor, 3);
    assert_eq!(v.patch, 0);
}

#[test]
fn test_lib_version_comparison() {
    assert!(LibVersion::new(20, 9, 0) > LibVersion::new(17, 10, 0));
    assert!(LibVersion::new(18, 3, 0) >= LibVersion::new(18, 3, 0));
    assert!(LibVersion::new(17, 9, 0) < LibVersion::new(17, 10, 0));
}

#[test]
fn test_lib_version_features() {
    let v17 = LibVersion::new(17, 9, 0);
    assert!(!v17.supports_cover_data());
    assert!(!v17.supports_reset());
    assert_eq!(v17.xml_option_name(), "XML");

    let v18 = LibVersion::new(18, 3, 0);
    assert!(v18.supports_cover_data());
    assert!(!v18.supports_reset());
    assert_eq!(v18.xml_option_name(), "OLDXML");

    let v20 = LibVersion::new(20, 3, 0);
    assert!(v20.supports_cover_data());
    assert!(v20.supports_reset());
    assert!(v20.is_thread_safe());
}

// ---------------------------------------------------------------------------
// ParseOptions
// ---------------------------------------------------------------------------

#[test]
fn test_parse_options_builder() {
    let opts = ParseOptions::new()
        .parse_speed(0.8)
        .cover_data(true)
        .full(false)
        .buffer_size(Some(128 * 1024));

    assert_eq!(opts.parse_speed, 0.8);
    assert!(opts.cover_data);
    assert!(!opts.full);
    assert_eq!(opts.buffer_size, Some(128 * 1024));
}

#[test]
fn test_parse_options_encoding_errors_builder() {
    // Walk every encoding mode through the builder so a future addition cannot
    // silently break the chain.
    let opts_strict = ParseOptions::new().encoding_errors(EncodingErrorMode::Strict);
    assert_eq!(opts_strict.encoding_errors, EncodingErrorMode::Strict);

    let opts_replace = ParseOptions::new().encoding_errors(EncodingErrorMode::Replace);
    assert_eq!(opts_replace.encoding_errors, EncodingErrorMode::Replace);

    let opts_ignore = ParseOptions::new().encoding_errors(EncodingErrorMode::Ignore);
    assert_eq!(opts_ignore.encoding_errors, EncodingErrorMode::Ignore);

    let opts_backslash = ParseOptions::new().encoding_errors(EncodingErrorMode::BackslashReplace);
    assert_eq!(
        opts_backslash.encoding_errors,
        EncodingErrorMode::BackslashReplace
    );

    let opts_xmlcharref = ParseOptions::new().encoding_errors(EncodingErrorMode::XmlCharRefReplace);
    assert_eq!(
        opts_xmlcharref.encoding_errors,
        EncodingErrorMode::XmlCharRefReplace
    );
}

#[test]
fn test_parse_options_default_encoding_errors() {
    // Strict is the conservative default and must remain so.
    let opts = ParseOptions::default();
    assert_eq!(opts.encoding_errors, EncodingErrorMode::Strict);
}

#[test]
fn test_parse_options_library_search_dir_builder() {
    let opts = ParseOptions::new().library_search_dir("/tmp");
    assert!(opts.library_search_dir.is_some());
}

// ---------------------------------------------------------------------------
// MediaInfo construction from XML
// ---------------------------------------------------------------------------

#[test]
fn test_mediainfo_from_xml() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>Matroska</Format>
</track>
<track type="Video">
<Format>AVC</Format>
</track>
</File>"#;

    let mi = MediaInfo::from_xml(xml).unwrap();
    assert_eq!(mi.tracks().len(), 2);
    assert_eq!(mi.general_tracks().len(), 1);
    assert_eq!(mi.video_tracks().len(), 1);
    assert_eq!(mi.audio_tracks().len(), 0);
}

#[test]
fn test_mediainfo_track_filters() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General"><Format>MKV</Format></track>
<track type="Video"><Format>AVC</Format></track>
<track type="Audio"><Format>AAC</Format></track>
<track type="Text"><Format>SRT</Format></track>
<track type="Other"><Format>Chapters</Format></track>
<track type="Image"><Format>JPEG</Format></track>
<track type="Menu"><Format>DVD</Format></track>
</File>"#;

    let mi = MediaInfo::from_xml(xml).unwrap();
    assert_eq!(mi.general_tracks().len(), 1);
    assert_eq!(mi.video_tracks().len(), 1);
    assert_eq!(mi.audio_tracks().len(), 1);
    assert_eq!(mi.text_tracks().len(), 1);
    assert_eq!(mi.other_tracks().len(), 1);
    assert_eq!(mi.image_tracks().len(), 1);
    assert_eq!(mi.menu_tracks().len(), 1);
}

#[test]
fn test_mediainfo_to_json() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>Matroska</Format>
</track>
</File>"#;

    let mi = MediaInfo::from_xml(xml).unwrap();
    let json = mi.to_json().unwrap();

    let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(parsed.get("tracks").is_some());
}

#[test]
fn test_to_data_preserves_attribute_insertion_order() {
    // Attributes must come back from `to_data` in the exact order they were
    // first encountered in the source XML. This guards `to_data` and the
    // underlying attribute storage against any future regression that swaps
    // them out for an unordered map.
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>Matroska</Format>
<Title>Example</Title>
<Duration>3000</Duration>
<File_size>12345</File_size>
<Comment>An example file</Comment>
</track>
</File>"#;

    let mi = MediaInfo::from_xml(xml).unwrap();
    let general = &mi.general_tracks()[0];
    let data = general.to_data();

    // The track type is always emitted first.
    let keys: Vec<&str> = data.keys().map(|k| k.as_str()).collect();
    assert_eq!(
        keys,
        vec![
            "track_type",
            "format",
            "title",
            "duration",
            "file_size",
            "comment"
        ]
    );
}

#[test]
fn test_to_json_emits_keys_in_insertion_order() {
    // The textual JSON output should preserve the same key order as
    // `to_data`, which mirrors the order of the source XML elements.
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>MKV</Format>
<Title>First</Title>
<Duration>1000</Duration>
</track>
</File>"#;

    let mi = MediaInfo::from_xml(xml).unwrap();
    let json = mi.to_json().unwrap();

    // The key order in the serialized text must match the order they appear
    // in the underlying maps. We check the relative positions of the keys to
    // avoid coupling the test to incidental whitespace or escaping choices.
    let pos_track_type = json.find("\"track_type\"").expect("track_type missing");
    let pos_format = json.find("\"format\"").expect("format missing");
    let pos_title = json.find("\"title\"").expect("title missing");
    let pos_duration = json.find("\"duration\"").expect("duration missing");

    assert!(
        pos_track_type < pos_format,
        "track_type should come before format"
    );
    assert!(pos_format < pos_title, "format should come before title");
    assert!(
        pos_title < pos_duration,
        "title should come before duration"
    );
}

#[test]
fn test_mediainfo_equality() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General"><Format>MKV</Format></track>
</File>"#;

    let mi1 = MediaInfo::from_xml(xml).unwrap();
    let mi2 = MediaInfo::from_xml(xml).unwrap();
    assert_eq!(mi1, mi2);
}

#[test]
fn test_from_xml_with_encoding_strict() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>MKV</Format>
</track>
</File>"#;

    let mi = MediaInfo::from_xml_with_encoding(xml, EncodingErrorMode::Strict).unwrap();
    assert_eq!(mi.tracks().len(), 1);
    assert_eq!(mi.general_tracks()[0].get_string("format"), Some("MKV"));
}

#[test]
fn test_from_xml_with_encoding_ignore() {
    let xml = r#"<?xml version="1.0"?>
<File>
<track type="General">
<Format>MP4</Format>
</track>
</File>"#;

    let mi = MediaInfo::from_xml_with_encoding(xml, EncodingErrorMode::Ignore).unwrap();
    assert_eq!(mi.tracks().len(), 1);
    assert_eq!(mi.general_tracks()[0].get_string("format"), Some("MP4"));
}

// ---------------------------------------------------------------------------
// MediaInfoSource dispatch
// ---------------------------------------------------------------------------

#[test]
fn test_media_info_source_path_and_url() {
    let path = Path::new("/tmp/sample.mp4");
    let input = path.into_input();
    match input {
        MediaInfoInput::Path(p) => assert_eq!(p, path),
        _ => panic!("expected path input"),
    }

    let path_buf = PathBuf::from("/tmp/sample2.mp4");
    let input = (&path_buf).into_input();
    match input {
        MediaInfoInput::Path(p) => assert_eq!(p, path_buf.as_path()),
        _ => panic!("expected path input"),
    }

    let url = "http://example.com/sample.mp4";
    let input = url.into_input();
    match input {
        MediaInfoInput::Url(u) => assert_eq!(u, url),
        _ => panic!("expected url input"),
    }
}

#[test]
fn test_media_info_source_reader() {
    let mut reader = std::io::Cursor::new(Vec::<u8>::new());
    let input = (&mut reader as &mut dyn ReadSeek).into_input();
    match input {
        MediaInfoInput::Reader(_) => {}
        _ => panic!("expected reader input"),
    }
}

// ---------------------------------------------------------------------------
// Output-mode rejection
// ---------------------------------------------------------------------------

#[test]
fn test_parse_media_info_with_options_rejects_output() {
    let opts = ParseOptions::new().output("JSON");
    let result = MediaInfo::parse_media_info_with_options(Path::new("/tmp/sample.mp4"), &opts);
    assert!(matches!(result, Err(MediaInfoError::InvalidInput(_))));
}

#[test]
fn test_parse_media_info_with_reader_rejects_output() {
    let opts = ParseOptions::new().output("JSON");
    let mut reader = std::io::Cursor::new(Vec::<u8>::new());
    let result = MediaInfo::parse_media_info_with_options(&mut reader, &opts);
    assert!(matches!(result, Err(MediaInfoError::InvalidInput(_))));
}

#[test]
fn test_parse_media_info_with_input_rejects_output() {
    let opts = ParseOptions::new().output("JSON");
    let input = MediaInfoInput::Path(Path::new("/tmp/sample.mp4"));
    let result = MediaInfo::parse_media_info_with_options(input, &opts);
    assert!(matches!(result, Err(MediaInfoError::InvalidInput(_))));
}
