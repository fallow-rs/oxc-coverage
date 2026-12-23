//! Reading a source map, and resolution of its `sources` entries to coverage
//! file paths.

use std::collections::BTreeSet;

use srcmap_sourcemap::{OutOfRangeNames, ParseOptions, SourceMap};

/// Separators of a POSIX path, a URL, and a Windows path.
const SEPARATORS: [char; 2] = ['/', '\\'];

/// Parse source map JSON. Returns `None` when the map is not usable.
///
/// A map with `null` as `names` or as a name, or with a name index that is out of
/// range, stays usable, as in `@jridgewell/trace-mapping`. Coverage does not read
/// the names, and a rejected map would leave the file without its original
/// positions.
pub fn parse_source_map(json: &str) -> Option<SourceMap> {
    let options =
        ParseOptions { out_of_range_names: OutOfRangeNames::Unnamed, lenient_names: true };
    SourceMap::from_json_with_options(json, &options).ok()
}

/// Whether at least one `sources` entry resolves to a coverage path.
pub fn has_resolved_source(sm: &SourceMap) -> bool {
    sm.sources.iter().any(|source| !source.is_empty())
}

/// Coverage path for one `sources` entry of the map of `generated_path`, `None`
/// when the entry is absent or empty.
///
/// A path that starts with a `.` or `..` segment is relative to the directory of
/// the generated file, as in `istanbul-lib-source-maps`. Without this step,
/// `../src/index.ts` of two packages is one path, and the remap adds the counters
/// of two files. With an absolute `sourceRoot`, such a path is relative to that
/// root. Any other path stays as the map gives it.
pub fn resolve_source_path(sm: &SourceMap, source: u32, generated_path: &str) -> Option<String> {
    let path = join_source_root(sm, source)?;
    Some(if is_dot_path(&path) { resolve_dot_path(&path, generated_path) } else { path })
}

fn is_dot_path(path: &str) -> bool {
    matches!(path.split(SEPARATORS).next(), Some("." | ".."))
}

/// Whether `root` is `/...`, `C:\...` or `\\server\...`. A path that starts with `//`
/// can be a server name, so it does not count.
fn is_absolute_path(root: &str) -> bool {
    let path = match root.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => &root[2..],
        _ => root,
    };
    path.starts_with(SEPARATORS) && !path.starts_with("//")
}

fn join_source_root(sm: &SourceMap, source: u32) -> Option<String> {
    let source = sm.sources.get(source as usize)?;
    if source.is_empty() {
        return None;
    }
    let root = sm.source_root.as_deref().unwrap_or("");
    if root.is_empty() {
        return Some(source.clone());
    }

    // `srcmap-sourcemap::from_json` pre-joins `sourceRoot` and each source via
    // literal concatenation (spec-strict). `istanbul-lib-source-maps` inserts
    // a `/` separator when `sourceRoot` lacks one. Strip the literal prefix
    // and re-join with Istanbul's separator rule so coverage paths match what
    // existing reporters expect.
    let bare = source.strip_prefix(root).unwrap_or(source.as_str());
    // `/r/dist/../src/index.ts` and `/r/src/index.ts` are one file.
    if is_dot_path(bare) && is_absolute_path(root) {
        let separator = if root.contains('\\') { '\\' } else { '/' };
        return Some(resolve_dot_path(bare, &format!("{root}{separator}")));
    }
    if root.ends_with('/') || bare.starts_with('/') {
        Some(format!("{root}{bare}"))
    } else {
        Some(format!("{root}/{bare}"))
    }
}

/// Join `path` to the directory of `generated_path` without file system access.
///
/// The result has no `.` segment, and a `..` segment only at the start of a
/// relative path. The separator is the last one of `generated_path`.
fn resolve_dot_path(path: &str, generated_path: &str) -> String {
    let directory_len = generated_path.rfind(SEPARATORS).map_or(0, |index| index + 1);
    let directory = &generated_path[..directory_len];
    let separator = if directory.ends_with('\\') { "\\" } else { "/" };
    let (root, folders) = directory.split_at(root_len(directory));
    let mut segments: Vec<&str> = Vec::new();
    for segment in folders.split(SEPARATORS).chain(path.split(SEPARATORS)) {
        match segment {
            "" | "." => {}
            ".." if segments.last().is_some_and(|last| *last != "..") => {
                segments.pop();
            }
            // The parent of a root is the root.
            ".." if !root.is_empty() => {}
            _ => segments.push(segment),
        }
    }
    format!("{root}{}", segments.join(separator))
}

/// Length of the part of `directory` that `..` cannot remove: `/`, `C:\`,
/// `\\server\share\`, or `https://host/`. It is `0` for a relative directory.
/// `directory` is empty or ends with a separator.
fn root_len(directory: &str) -> usize {
    let after_segments = |start: usize, count: usize| {
        directory[start..]
            .match_indices(SEPARATORS)
            .nth(count - 1)
            .map_or(directory.len(), |(index, _)| start + index + 1)
    };
    if let Some(scheme_len) = directory.find("://") {
        after_segments(scheme_len + 3, 1)
    } else if directory.starts_with(r"\\") {
        after_segments(2, 2)
    } else if directory.starts_with(SEPARATORS) {
        1
    } else if directory.as_bytes().get(1) == Some(&b':') {
        after_segments(2, 1)
    } else {
        0
    }
}

/// The one coverage path every `sources` entry resolves to, or `None` when the
/// map declares several distinct sources.
pub fn sole_resolved_source_path(sm: &SourceMap, generated_path: &str) -> Option<String> {
    let mut paths: BTreeSet<String> = sm
        .sources
        .iter()
        .enumerate()
        .filter_map(|(source, _)| {
            let source = u32::try_from(source).ok()?;
            resolve_source_path(sm, source, generated_path)
        })
        .collect();
    if paths.len() != 1 {
        return None;
    }
    paths.pop_first()
}
