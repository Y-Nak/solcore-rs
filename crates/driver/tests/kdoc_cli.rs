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

#[test]
fn function_values_keep_type_arguments_that_appear_only_in_constraints() {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../specialize/tests/fixtures/function_value_evidence/main.sol");
    let docs = emit_k_documents(&input);
    let main: Value = serde_json::from_str(&docs["main.k.json"]).unwrap();
    for (caller, expected) in [
        (
            "main:a.localA",
            serde_json::json!([{"adt":"main:a.AWord","args":[]},{"builtin":"word"}]),
        ),
        (
            "main:b.localB",
            serde_json::json!([{"adt":"main:b.BWord","args":[]},{"builtin":"bool"}]),
        ),
        (
            "main:base.genericValue",
            serde_json::json!([{"var":0},{"var":1}]),
        ),
    ] {
        let function = main["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|function| function["name"] == caller)
            .unwrap();
        let reference = &function["body"][0]["init"];
        assert_eq!(reference["name"], "main:base.run");
        assert_eq!(reference["tyArgs"], expected, "{caller}");
    }
}

#[test]
fn unreachable_std_errors_and_warnings_stop_k_emission() {
    let dir = tempfile::tempdir().unwrap();
    let std_root = dir.path().join("std");
    fs::create_dir_all(std_root.join("nested")).unwrap();
    fs::write(
        std_root.join("owner.sol"),
        "pragma solcore; export { Fee }; trait Fee<t> { function fee(x: t) returns (word); }",
    )
    .unwrap();
    let entry = dir.path().join("main.sol");
    fs::write(
        &entry,
        "pragma solcore; function f() returns (word) { return 1; }",
    )
    .unwrap();
    for (source, expected) in [
        (
            "function broken() returns (word) { return missing; }",
            "missing",
        ),
        (
            "import { Fee } from std.owner;
             impl Fee<word> { function fee(x: word) returns (word) { return x; } }",
            "error[SC0246]",
        ),
        (
            "enum Flag { Off, On }
             function pick(x: Flag) returns (word) {
                 match (x) {
                     case Flag.Off { return 0; }
                     case Flag.Off { return 1; }
                     default { return 0; }
                 }
             }",
            "warning[SC0303]",
        ),
    ] {
        fs::write(
            std_root.join("nested/broken.sol"),
            format!("pragma solcore;\n{source}"),
        )
        .unwrap();
        let mut cli = Command::new(env!("CARGO_BIN_EXE_solcore-driver"));
        cli.arg("--std-root")
            .arg(&std_root)
            .arg(&entry)
            .current_dir(dir.path());
        assert!(cli.output().unwrap().status.success());
        let output = cli.arg("--emit-k").output().unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!output.status.success());
        assert!(
            error.contains("cannot emit K for std.nested.broken") && error.contains(expected),
            "{error}"
        );
        assert!(!dir.path().join("std.k.json").exists());
        assert!(!dir.path().join("main.k.json").exists());
    }
}

#[dir_test(dir: "$CARGO_MANIFEST_DIR/../../tests/e2e", glob: "**/main.sol")]
fn k_documents_are_well_formed(fixture: Fixture<&str>) {
    let docs = emit_k_documents(Path::new(fixture.path()));
    assert!(
        docs["std.k.json"] == include_str!("fixtures/kdoc/std.k.json"),
        "{} emitted a different std document",
        fixture.path()
    );
    check_documents(&docs);
}

#[test]
fn storage_index_with_comptime_key_has_the_instantiated_lidx_signature() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("main.sol");
    fs::write(
        &entry,
        "pragma solcore;
import * from std;
import * from std.dispatch;
contract Example {
    balances: mapping(address => uint256);
    function set(comptime key: address, value: uint256) { balances[key] = value; }
}
",
    )
    .unwrap();
    let docs = emit_k_documents(&entry);
    assert!(docs["main.k.json"].contains(r#""k":"fn","name":"std:std.lidx""#));
    check_documents(&docs);
}

fn check_documents(docs: &BTreeMap<String, String>) {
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
