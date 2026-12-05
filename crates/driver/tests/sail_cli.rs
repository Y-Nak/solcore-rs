use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use dir_test::{Fixture, dir_test};
use serde_json::Value;

#[path = "support/sail.rs"]
mod sail;

#[test]
fn only_the_current_flag_emits_sail_documents() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("main.sol");
    fs::write(&entry, "pragma solcore;\n").unwrap();
    let previous_flag = concat!("--emit-", "k");
    let output = Command::new(env!("CARGO_BIN_EXE_solcore"))
        .arg(previous_flag)
        .arg(&entry)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains(&format!("unknown option `{previous_flag}`"))
    );
    let docs = emit_sail_documents(&entry);
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
    assert_eq!(main["format"], "solcore.sail/1");
}

#[test]
fn ownable_matches_golden_documents() {
    check_golden_documents("ownable");
}

#[test]
fn minierc20_matches_golden_documents() {
    check_golden_documents("128minierc20");
}

#[test]
fn constructor_field_initializers_are_field_writes_in_declaration_scope() {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/e2e/contract-field-initializer-constructor/main.sol");
    let docs = emit_sail_documents(&input);
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
    let constructor = &main["contracts"][0]["constructor"];
    let init = main["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| &f["name"] == constructor)
        .unwrap();
    assert_eq!(
        init["origin"],
        serde_json::json!({"source": {"module": ["main"]}})
    );
    let body = init["body"].as_array().unwrap();
    let written = &body[3];
    assert_eq!(written["form"]["fieldWrite"], "saved");
    assert!(written.get("origin").is_none());
    let assign = &written["means"][0]["e"]["callee"];
    assert_eq!(assign["trait"], "std:std.Assign");
    assert_eq!(assign["method"], "assign");
    for (stmt, name) in body[..3].iter().zip(["base", "previous", "overwritten"]) {
        let field = format!("main:main.C.{name}");
        assert_eq!(stmt["form"]["fieldWrite"], name);
        assert_eq!(
            stmt["origin"]["generated"],
            serde_json::json!({
                "kind": "ContractFieldInitializer", "from": field,
            })
        );
        let call = &stmt["means"][0]["e"];
        assert_eq!(&call["callee"], assign);
        assert_eq!(call["args"][0]["callee"]["name"], format!("{field}.ref"));
    }
    assert_eq!(
        body[1]["means"][0]["e"]["args"][1]["form"]["fieldRead"],
        "base"
    );
    assert_eq!(
        body[2]["means"][0]["e"]["args"][1]["callee"]["name"],
        "main:main.seed"
    );
    assert_eq!(body[4]["k"], "match");
}

#[test]
fn imported_tuple_result_alias_has_a_complete_adapter_and_runtime() {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/e2e/abi-tuple-imported-alias/main.sol");
    let docs = emit_sail_documents(&input);
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
    let functions = main["functions"].as_array().unwrap();
    let [.., adapter, runtime] = functions.as_slice() else {
        panic!("missing dispatch functions");
    };
    assert_eq!(adapter["name"], "main:main.C.$solcore$dispatch$adapter$a");
    assert_eq!(
        adapter["origin"]["generated"],
        serde_json::json!({"kind": "ContractDispatchAdapter", "from": "main:main.C"})
    );
    assert!(adapter["body"].is_array());
    assert!(runtime["body"].is_array());
    let contract = &main["contracts"][0];
    assert_eq!(contract["methods"][0]["function"], "main:main.C.a");
    assert_eq!(contract["runtime"], runtime["name"]);
}

#[test]
fn returning_fixture_names_its_payable_fallback() {
    let input =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sail/returning/main.sol");
    let docs = emit_sail_documents(&input);
    let text = &docs["main.sail.json"];
    let main: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        main["contracts"][0]["fallback"],
        serde_json::json!({"function": "main:main.Returning.fallback", "payable": true}),
    );
    assert_eq!(text, include_str!("fixtures/sail/returning/main.sail.json"));
}

#[test]
fn nonpayable_and_default_fallbacks_are_distinct() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("main.sol");
    fs::write(
        &input,
        "pragma solcore;
import * from std;
import * from std.dispatch;
contract Declared { fallback() {} }
contract Defaulted {}
",
    )
    .unwrap();
    let docs = emit_sail_documents(&input);
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
    let contracts = main["contracts"].as_array().unwrap();
    let contract = |name| contracts.iter().find(|c| c["name"] == name).unwrap();
    assert_eq!(
        contract("main:main.Declared")["fallback"],
        serde_json::json!({"function": "main:main.Declared.fallback", "payable": false}),
    );
    assert!(contract("main:main.Defaulted").get("fallback").is_none());
}

#[test]
fn derived_generic_is_an_ordinary_impl_in_the_adts_library() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("main.sol");
    fs::write(
        &entry,
        r#"pragma solcore;
import { Choice, Rep } from @shapes.types;
import * from std.Generic;
function convert<a>(x: Choice<a>) returns (Rep<a>) { return Generic.from(x); }
function concrete(x: Rep<word>) returns (Choice<word>) { return Generic.to(x); }
"#,
    )
    .unwrap();
    let library = concat!(
        "shapes=",
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/sail/generic"
    );
    let docs = emit_sail_with_args(&entry, &["--lib", library]);
    check_sail_documents(&docs, None);
    let shapes: Value = serde_json::from_str(&docs["shapes.sail.json"]).unwrap();
    let impls = shapes["impls"].as_array().unwrap();
    // The other ADTs have zero constructors or an explicit opt-out.
    assert_eq!(impls.len(), 1);
    let instance = &impls[0];
    assert_eq!(instance["name"], "shapes:types.Choice.impl#Generic");
    assert_eq!(instance["typeParams"], serde_json::json!(["a"]));
    assert_eq!(instance["head"]["trait"], "std:Generic.Generic");
    assert_eq!(instance["default"], false);
    assert_eq!(instance["preds"], serde_json::json!([]));
    assert_eq!(instance["methods"].as_array().unwrap().len(), 2);
    let functions = shapes["functions"].as_array().unwrap();
    for (i, method, reference) in [(0, "from", "referenceFrom"), (1, "to", "referenceTo")] {
        let slot = &instance["methods"][i];
        assert_eq!(slot["method"], method);
        let generated = functions
            .iter()
            .find(|f| f["name"] == slot["function"])
            .unwrap();
        let source = functions
            .iter()
            .find(|f| f["name"] == format!("shapes:types.{reference}"))
            .unwrap();
        assert!(source["body"].is_array());
        for key in ["typeParams", "preds", "params", "ret", "body"] {
            assert_eq!(generated[key], source[key], "{method} {key}");
        }
    }
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
    assert_eq!(main["impls"], serde_json::json!([]));
    for (name, ty) in [
        ("convert", serde_json::json!({"var": 0})),
        ("concrete", serde_json::json!({"builtin": "word"})),
    ] {
        let caller = main["functions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["name"] == format!("main:main.{name}"))
            .unwrap();
        assert_eq!(
            caller["body"][0]["value"]["callee"]["evidence"],
            serde_json::json!({"impl": instance["name"], "tyArgs": [ty], "sub": []})
        );
    }
}

#[test]
fn std_definitions_and_intrinsic_bodies_are_complete() {
    let doc: Value = serde_json::from_str(include_str!("fixtures/sail/std.sail.json")).unwrap();
    let refused: Vec<_> = ["adts", "traits", "impls", "functions", "contracts"]
        .iter()
        .flat_map(|section| doc[section].as_array().unwrap())
        .filter_map(|def| Some((&def["name"], def.get("refused")?)))
        .collect();
    assert!(refused.is_empty(), "refused std definitions: {refused:?}");

    let mut intrinsics = BTreeMap::new();
    for decl in include_str!("../../../std/std.sol")
        .split("\nfunction ")
        .skip(1)
    {
        let name = decl.split(['(', '<']).next().unwrap();
        if specialize::MonoIntrinsic::from_std_name(name).is_some() {
            let body = decl.split_once('{').unwrap().1.trim_start();
            intrinsics.insert(name, body.starts_with("unimplemented();"));
        }
    }
    assert_eq!(intrinsics.len(), 14);
    assert_eq!(
        intrinsics
            .values()
            .filter(|&&placeholder| placeholder)
            .count(),
        5
    );
    let emitted: BTreeMap<_, _> = doc["functions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| {
            Some((
                f.get("intrinsic")?.as_str().unwrap(),
                f.get("body").is_none(),
            ))
        })
        .collect();
    assert_eq!(
        emitted, intrinsics,
        "only std's placeholder bodies may be omitted"
    );
}

#[test]
fn generic_struct_fields_and_repeated_superclass_slots() {
    let dir = tempfile::tempdir().unwrap();
    let entry = dir.path().join("main.sol");
    fs::write(
        &entry,
        r#"pragma solcore;
import * from std;
struct Record<a> { tag: word; length: a; }
function readLength<a>(x: Record<a>) returns (a) { return x.length; }
function materialize() returns (memory<string>) { return concatLit("a", "b"); }
trait Parent<t> {}
trait Both<a, b> where a: Parent, b: Parent {}
impl<t> Both<t, t> where t: Parent {}
"#,
    )
    .unwrap();
    let docs = emit_sail_documents(&entry);
    check_sail_documents(&docs, None);
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
    let functions = main["functions"].as_array().unwrap();
    let function = |name| functions.iter().find(|f| f["name"] == name).unwrap();
    let project = &function("main:main.readLength")["body"][0]["value"];
    assert_eq!(project["k"], "project");
    assert_eq!(project["field"], 1);
    assert_eq!(project["ty"], serde_json::json!({"var": 0}));
    assert_eq!(
        function("main:main.materialize")["refused"],
        "a string made by a call and then converted"
    );
    assert_eq!(
        main["impls"][0]["supers"],
        serde_json::json!([{"given": 0}, {"given": 0}])
    );
}

#[test]
fn function_values_keep_type_arguments_that_appear_only_in_constraints() {
    let input = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../specialize/tests/fixtures/function_value_evidence/main.sol");
    let docs = emit_sail_documents(&input);
    let main: Value = serde_json::from_str(&docs["main.sail.json"]).unwrap();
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
fn unreachable_std_errors_and_warnings_stop_sail_emission() {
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
        let output = cli.arg("--emit-sail").output().unwrap();
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!output.status.success());
        assert!(
            error.contains("cannot emit SAIL document for std.nested.broken")
                && error.contains(expected),
            "{error}"
        );
        assert!(!dir.path().join("std.sail.json").exists());
        assert!(!dir.path().join("main.sail.json").exists());
    }
}

#[dir_test(dir: "$CARGO_MANIFEST_DIR/../../tests/e2e", glob: "**/main.sol")]
fn sail_documents_are_well_formed(fixture: Fixture<&str>) {
    let docs = emit_sail_documents(Path::new(fixture.path()));
    assert!(
        docs["std.sail.json"] == include_str!("fixtures/sail/std.sail.json"),
        "{} emitted a different std document",
        fixture.path()
    );
    // Here the caller's Q dictionary can select a different StorageSize default.
    let unresolved = Path::new(fixture.path())
        .ends_with("superclass-default-across-modules/main.sol")
        .then_some("main:lib.impl#B<Box($0)>");
    check_sail_documents(&docs, unresolved);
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
    let docs = emit_sail_documents(&entry);
    assert!(docs["main.sail.json"].contains(r#""k":"fn","name":"std:std.lidx""#));
    check_sail_documents(&docs, None);
}

fn check_sail_documents(docs: &BTreeMap<String, String>, unresolved: Option<&str>) {
    let docs: BTreeMap<_, _> = docs
        .iter()
        .map(|(file, text)| {
            let doc: Value = serde_json::from_str(text)
                .unwrap_or_else(|err| panic!("{file} is invalid JSON: {err}"));
            let library = sail::string(&doc["library"]);
            assert_eq!(file, &format!("{library}.sail.json"));
            (library.to_owned(), doc)
        })
        .collect();
    for doc in docs.values() {
        for f in doc["functions"].as_array().unwrap() {
            if f["origin"]["generated"]["kind"] == "ContractDispatchAdapter" {
                assert!(
                    f["body"].is_array(),
                    "incomplete ABI adapter {}: {}",
                    f["name"],
                    f["refused"]
                );
            }
        }
    }
    let refused: Vec<_> = docs
        .values()
        .flat_map(|doc| doc["impls"].as_array().unwrap())
        .filter(|imp| imp.get("refused").is_some())
        .map(|imp| sail::string(&imp["name"]))
        .collect();
    assert_eq!(
        refused,
        unresolved.into_iter().collect::<Vec<_>>(),
        "refused impls"
    );
    sail::check_sail_documents(&docs);
}

fn check_golden_documents(fixture: &str) {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let input = manifest.join(format!("../../tests/e2e/{fixture}/main.sol"));
    let docs = emit_sail_documents(&input);
    assert_eq!(
        docs.keys().collect::<Vec<_>>(),
        ["main.sail.json", "std.sail.json"]
    );
    for (file, actual) in docs {
        let golden = manifest.join("tests/fixtures/sail");
        let path = if file == "std.sail.json" {
            golden.join(file)
        } else {
            golden.join(format!("{fixture}.sail.json"))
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

fn emit_sail_documents(input: &Path) -> BTreeMap<String, String> {
    emit_sail_with_args(input, &[])
}

fn emit_sail_with_args(input: &Path, args: &[&str]) -> BTreeMap<String, String> {
    let dir = tempfile::tempdir().expect("create SAIL document output directory");
    let std_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../std");
    let output = Command::new(env!("CARGO_BIN_EXE_solcore-driver"))
        .args(["--emit-sail", "--color=never", "--std-root"])
        .arg(std_root)
        .args(args)
        .arg("--output-dir")
        .arg(dir.path())
        .arg(input)
        .output()
        .expect("run driver with --emit-sail");
    assert!(
        output.status.success(),
        "{} exited with {}\nstdout:\n{}\nstderr:\n{}",
        input.display(),
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let docs: BTreeMap<_, _> = fs::read_dir(dir.path())
        .expect("list SAIL documents")
        .map(|entry| {
            let entry = entry.expect("read SAIL document directory entry");
            let file = entry.file_name().into_string().expect("UTF-8 filename");
            assert!(file.ends_with(".sail.json"), "unexpected output {file}");
            let text = fs::read_to_string(entry.path()).expect("read SAIL document");
            (file, text)
        })
        .collect();
    assert!(
        docs.contains_key("main.sail.json"),
        "{} emitted no main document",
        input.display()
    );
    docs
}
