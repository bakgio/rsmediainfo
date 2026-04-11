# 0.2.0 (April 11, 2026)

### Added
- `MediaInfoContext` — reusable parse context that loads the MediaInfo shared
  library once and reuses it across every parse call. Wrap it in `Arc` and
  share it across a worker pool for batch workloads; parse calls are still
  serialized internally to keep the library's global option store
  deterministic.
- `MediaInfo::reset_default_context()` — rare-path escape hatch that drops
  the cached process-wide default context so the next free-function parse
  rebuilds it from scratch. Useful when recovering from a load failure or
  picking up a newly installed library mid-process.
- `MediaInfoError::LibraryMismatch` — returned when a context parse call is
  given a `library_file` or `library_search_dir` override that would require
  a different shared library than the one the context already loaded.

### Changed
- Free `MediaInfo::parse*` functions now route through a lazily initialized
  process-wide default context when no `library_file`/`library_search_dir`
  override is set. Callers that pin an explicit library path still go
  through the per-call load path, preserving v0.1.0 behavior verbatim.
- The library stays mapped into the process after the first successful
  parse (instead of being dlclosed at the end of every call). This matches
  the behavior other language wrappers rely on and is the whole reason the
  reuse path is faster.

# 0.1.0 (April 11, 2026)

- Initial crate release
