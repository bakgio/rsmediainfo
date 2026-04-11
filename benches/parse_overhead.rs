//! Micro-benchmark comparing the reusable [`MediaInfoContext`] path
//! with the free function path.
//!
//! After the default-context routing landed, the free function path
//! also benefits from library caching — so the two numbers will be
//! very close once the process has warmed up. To measure the original
//! v0.1.0 "fresh dlopen per call" cost, a third benchmark forces a
//! per-call library load by pinning `library_file` in the
//! [`ParseOptions`]. That override bypasses the default-context fast
//! path through the free function path, which reproduces the old
//! behavior without having to check out an older commit.

use criterion::{Criterion, criterion_group, criterion_main};
use rsmediainfo::{MediaInfo, MediaInfoContext, ParseOptions};
use std::path::PathBuf;

fn sample_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/sample.mp4")
}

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

/// Exercises the free function path. After the default-context
/// routing landed this is effectively a reuse benchmark, since the
/// first iteration initializes the cached context and every later
/// iteration goes through it.
fn bench_free_function(c: &mut Criterion) {
    let path = sample_path();
    c.bench_function("free_fn/parse_media_info_path", |b| {
        b.iter(|| MediaInfo::parse_media_info_path(&path).expect("free function parse failed"));
    });
}

/// Exercises the context path directly.
fn bench_context(c: &mut Criterion) {
    let ctx = MediaInfoContext::new().expect("failed to construct context");
    let path = sample_path();
    c.bench_function("context/parse_media_info_path", |b| {
        b.iter(|| {
            ctx.parse_media_info_path(&path)
                .expect("context parse failed")
        });
    });
}

/// Forces a fresh library load on every iteration by pinning
/// `library_file`, which bypasses the cached default context. This
/// reproduces the v0.1.0 "real dlopen per call" behavior so the
/// speedup from the reuse path is measurable.
fn bench_free_function_uncached(c: &mut Criterion) {
    let Some(library_file) = bundled_library_path() else {
        return;
    };
    let path = sample_path();
    let options = ParseOptions::new().library_file(library_file);

    c.bench_function("free_fn/parse_media_info_path_uncached", |b| {
        b.iter(|| {
            MediaInfo::parse_media_info_path_with_options(&path, &options)
                .expect("uncached free function parse failed")
        });
    });
}

criterion_group!(
    benches,
    bench_free_function,
    bench_context,
    bench_free_function_uncached
);
criterion_main!(benches);
