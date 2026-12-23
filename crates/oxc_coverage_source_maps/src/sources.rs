//! Resolution of a source map's `sources` entries to coverage file paths.

use std::collections::BTreeSet;

use srcmap_sourcemap::SourceMap;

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
/// of two files. Any other path stays as the map gives it.
pub fn resolve_source_path(sm: &SourceMap, source: u32, generated_path: &str) -> Option<String> {
    let path = join_source_root(sm, source)?;
    let is_dot_path = matches!(path.split('/').next(), Some("." | ".."));
    Some(if is_dot_path { resolve_dot_path(&path, generated_path) } else { path })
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
    if root.ends_with('/') || bare.starts_with('/') {
        Some(format!("{root}{bare}"))
    } else {
        Some(format!("{root}/{bare}"))
    }
}

/// Join `path` to the directory of `generated_path` without file system access.
fn resolve_dot_path(path: &str, generated_path: &str) -> String {
    let separator_index = generated_path.rfind(['/', '\\']);
    let (mut resolved, separator) = separator_index.map_or((String::new(), '/'), |index| {
        (generated_path[..=index].to_owned(), char::from(generated_path.as_bytes()[index]))
    });
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => enter_parent(&mut resolved, separator),
            _ => {
                resolved.push_str(segment);
                resolved.push(separator);
            }
        }
    }
    resolved.truncate(resolved.trim_end_matches(separator).len());
    resolved
}

/// Change `directory` to its parent. `directory` is empty or ends with a
/// separator. A root is its own parent, and a relative directory gets a `..`
/// segment when it has no other segment to remove.
fn enter_parent(directory: &mut String, separator: char) {
    loop {
        let path = directory.trim_end_matches(['/', '\\']);
        let start = path.rfind(['/', '\\']).map_or(0, |index| index + 1);
        match &path[start..] {
            "" if !directory.is_empty() => return,
            drive if drive.ends_with(':') => return,
            "" | ".." => {
                directory.push_str("..");
                directory.push(separator);
                return;
            }
            "." => directory.truncate(start),
            _ => {
                directory.truncate(start);
                return;
            }
        }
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
