use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use dir_test::{Fixture, dir_test};
use serde_json::Value;

#[path = "support/kdoc.rs"]
mod kdoc;

#[test]
fn ownable_matches_golden_documents() {
    check_golden_documents("ownable");
}

#[test]
fn minierc20_matches_golden_documents() {
    check_golden_documents("128minierc20");
}

#[dir_test(dir: "$CARGO_MANIFEST_DIR/../../tests/e2e", glob: "**/main.sol")]
fn k_documents_are_well_formed(fixture: Fixture<&str>) {
    let docs = emit_k_documents(Path::new(fixture.path()));
    let docs = docs
        .iter()
        .map(|(file, text)| {
            let doc: Value = serde_json::from_str(text)
                .unwrap_or_else(|err| panic!("{file} is invalid JSON: {err}"));
            let library = kdoc::string(&doc["library"]);
            assert_eq!(file, &format!("{library}.k.json"));
            (library.to_owned(), doc)
        })
        .collect();
    kdoc::check_documents(&docs);
}

fn check_golden_documents(fixture: &str) {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let input = manifest.join(format!("../../tests/e2e/{fixture}/main.sol"));
    let docs = emit_k_documents(&input);
    assert_eq!(
        docs.keys().collect::<Vec<_>>(),
        ["main.k.json", "std.k.json"]
    );
    for (file, actual) in docs {
        let golden = manifest.join("tests/fixtures/kdoc");
        let path = if file == "std.k.json" {
            golden.join(file)
        } else {
            golden.join(format!("{fixture}.k.json"))
        };
        let expected = fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("cannot read {}: {err}", path.display()));
        if actual != expected {
            let line = actual
                .split_inclusive('\n')
                .zip(expected.split_inclusive('\n'))
                .position(|(actual, expected)| actual != expected)
                .unwrap_or_else(|| actual.lines().count().min(expected.lines().count()));
            panic!(
                "{} differs from the golden file at line {}",
                path.display(),
                line + 1
            );
        }
    }
}

fn emit_k_documents(input: &Path) -> BTreeMap<String, String> {
    let dir = tempfile::tempdir().expect("create K document output directory");
    let std_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let output = Command::new(env!("CARGO_BIN_EXE_solcore-driver"))
        .args(["--emit-k", "--color=never", "--std-root"])
        .arg(std_root)
        .arg("--output-dir")
        .arg(dir.path())
        .arg(input)
        .output()
        .expect("run driver with --emit-k");
    assert!(
        output.status.success(),
        "{} exited with {}\nstdout:\n{}\nstderr:\n{}",
        input.display(),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let docs: BTreeMap<_, _> = fs::read_dir(dir.path())
        .expect("list K documents")
        .map(|entry| {
            let entry = entry.expect("read K document directory entry");
            let file = entry.file_name().into_string().expect("UTF-8 filename");
            assert!(file.ends_with(".k.json"), "unexpected output {file}");
            let text = fs::read_to_string(entry.path()).expect("read K document");
            (file, text)
        })
        .collect();
    assert!(
        docs.contains_key("main.k.json"),
        "{} emitted no main document",
        input.display()
    );
    docs
}
