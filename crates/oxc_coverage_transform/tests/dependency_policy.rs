//! The kernel stays free of the dependencies and the extensions of
//! `oxc_coverage_instrument`.

use std::fs;
use std::path::{Path, PathBuf};

/// The crates the kernel can use.
const ALLOWED_DEPENDENCIES: [&str; 7] = [
    "oxc_allocator",
    "oxc_ast",
    "oxc_ast_visit",
    "oxc_semantic",
    "oxc_span",
    "oxc_syntax",
    "oxc_traverse",
];

/// Text that marks code that belongs outside the kernel: a path that leaves
/// the kernel directory, the Istanbul data model, serialization, source maps,
/// and the fallow extensions of `oxc_coverage_instrument`.
const FORBIDDEN_TEXT: [&str; 12] = [
    "crate::",
    "cfg(feature",
    "oxc_coverage_",
    "FileCoverage",
    "serde",
    "sha2",
    "source_map",
    "sourcemap",
    "wall_time",
    "WallTime",
    "fallow",
    "x_fallow",
];

fn kernel_files() -> Vec<PathBuf> {
    let directory =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../oxc_coverage_instrument/src/kernel");
    let mut files: Vec<PathBuf> = fs::read_dir(&directory)
        .expect("kernel directory")
        .map(|entry| entry.expect("kernel directory entry").path())
        .collect();
    files.sort();
    assert!(files.iter().any(|file| file.ends_with("mod.rs")), "kernel root is present");
    files
}

#[test]
fn manifest_lists_only_the_kernel_dependencies() {
    let manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .expect("manifest");
    // `lines` accepts both line endings, so a Windows checkout with CRLF
    // reads the same table.
    let mut lines = manifest.lines();
    assert!(lines.any(|line| line == "[dependencies]"), "dependencies table");
    let names: Vec<&str> = lines
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once(" = ").map(|(name, _)| name.trim()))
        .collect();
    assert_eq!(names, ALLOWED_DEPENDENCIES);
}

#[test]
fn kernel_sources_name_nothing_outside_the_kernel() {
    for file in kernel_files() {
        let text = fs::read_to_string(&file).expect("kernel file");
        for forbidden in FORBIDDEN_TEXT {
            let line = text.lines().position(|line| line.contains(forbidden));
            assert_eq!(
                line.map(|index| index + 1),
                None,
                "{} contains `{forbidden}`",
                file.display()
            );
        }
    }
}

#[test]
fn kernel_sources_use_each_listed_dependency() {
    let sources: Vec<String> =
        kernel_files().iter().map(|file| fs::read_to_string(file).expect("kernel file")).collect();
    for dependency in ALLOWED_DEPENDENCIES {
        let path = format!("{dependency}::");
        assert!(
            sources.iter().any(|text| text.contains(&path)),
            "no kernel file uses `{dependency}`"
        );
    }
}
