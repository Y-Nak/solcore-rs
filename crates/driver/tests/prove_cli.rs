use std::{
    collections::BTreeSet,
    fs::{self, File, FileTimes},
    path::{Path, PathBuf},
    process::{Command, Output},
    time::{Duration, SystemTime},
};

use serde_json::Value;
use tempfile::TempDir;

const SOURCE: &str = include_str!("fixtures/prove/src/main.sol");
const MANIFEST: &str = include_str!("fixtures/prove/solcore.toml");
const PROOFS: &str = include_str!("fixtures/prove/proofs/Main.lean");
const LAKEFILE: &str = include_str!("fixtures/prove/proofs/lakefile.toml");
const LEAN_TOOLCHAIN: &str = include_str!("fixtures/prove/proofs/lean-toolchain");
const STD_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../std");

#[test]
fn prove_refreshes_generated_files_without_rewriting_unchanged_files() {
    let project = project();
    let root = project.path();
    let proofs = root.join("proofs");
    let generated = proofs.join(".solcore");
    let sol = generated.join("Sol");

    // Start in a subdirectory and use the driver's default std resolution.
    let output = run(prove(&proofs).arg("--no-build"));
    assert_success(&output);
    assert_eq!(stderr(&output), "solcore prove: 4 files written\n");
    assert_names(&generated, &["Sol"]);
    assert_names(
        &sol,
        &["Main.lean", "Std.lean", "main.sail.json", "std.sail.json"],
    );
    let main = check_loader(&sol, "main", "Main", Some(("std", "Std")));
    let std = check_loader(&sol, "std", "Std", None);
    assert_eq!(
        fs::read_to_string(sol.join("main.sail.json")).unwrap(),
        include_str!("fixtures/sail/128minierc20.sail.json"),
    );
    assert_eq!(
        fs::read_to_string(sol.join("std.sail.json")).unwrap(),
        include_str!("fixtures/sail/std.sail.json"),
    );

    let old_time = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    let files =
        ["Main.lean", "Std.lean", "main.sail.json", "std.sail.json"].map(|name| sol.join(name));
    for file in &files {
        File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_times(FileTimes::new().set_modified(old_time))
            .unwrap();
    }
    fs::write(generated.join("stale.sail.json"), "old").unwrap();
    fs::write(sol.join("Stale.lean"), "old").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&proofs, generated.join("stale-link")).unwrap();

    let output = run(prove(root).arg("--no-build"));
    assert_success(&output);
    assert!(stderr(&output).contains("0 files written"));
    for file in &files {
        assert_eq!(fs::metadata(file).unwrap().modified().unwrap(), old_time);
    }
    assert_names(&generated, &["Sol"]);
    assert_names(
        &sol,
        &["Main.lean", "Std.lean", "main.sail.json", "std.sail.json"],
    );

    fs::write(
        root.join("src/main.sol"),
        SOURCE.replace("uint256(42)", "uint256(43)"),
    )
    .unwrap();
    let output = run(prove(root).args(["--no-build", "--std-root", STD_ROOT]));
    assert_success(&output);
    assert!(stderr(&output).contains("2 files written"));
    assert_ne!(
        check_loader(&sol, "main", "Main", Some(("std", "Std"))),
        main
    );
    assert_eq!(check_loader(&sol, "std", "Std", None), std);
    for file in [&files[1], &files[3]] {
        assert_eq!(fs::metadata(file).unwrap().modified().unwrap(), old_time);
    }
    assert_eq!(
        fs::read_to_string(proofs.join("Main.lean")).unwrap(),
        PROOFS
    );
    assert_eq!(
        fs::read_to_string(proofs.join("lakefile.toml")).unwrap(),
        LAKEFILE
    );
    assert_eq!(
        fs::read_to_string(proofs.join("lean-toolchain")).unwrap(),
        LEAN_TOOLCHAIN
    );
}

#[test]
fn prove_omits_the_dependency_import_when_the_document_has_none() {
    let project = project();
    let root = project.path();
    fs::write(
        root.join("src/main.sol"),
        "pragma solcore;\nfunction identity(x: word) returns (word) { return x; }\n",
    )
    .unwrap();

    assert_success(&run(prove(root).arg("--no-build")));
    let sol = root.join("proofs/.solcore/Sol");
    check_loader(&sol, "main", "Main", None);
    check_loader(&sol, "std", "Std", None);
}

#[test]
fn explicit_manifest_resolves_paths_and_prunes_unreachable_libraries() {
    let project = project();
    let root = project.path();
    fs::write(
        root.join("custom.toml"),
        "\
[package]
name = 'custom'
entry = 'src/entry.sol'
[libraries]
extra = 'libs/extra'
[prove]
dir = 'unused/../lean'
",
    )
    .unwrap();
    let entry = root.join("src/entry.sol");
    let source = "pragma solcore;\nfunction f() returns (word) { return 1; }\n";
    fs::write(
        &entry,
        "pragma solcore;\nimport { g } from @extra.util;\nfunction f() returns (word) { return g(); }\n",
    )
    .unwrap();
    fs::create_dir_all(root.join("libs/extra")).unwrap();
    fs::write(root.join("libs/extra/unreachable.sol"), "invalid").unwrap();
    fs::write(
        root.join("libs/extra/util.sol"),
        "pragma solcore;\nexport { g };\nfunction g() returns (word) { return 1; }\n",
    )
    .unwrap();

    let invoke =
        || run(prove(&root.join("proofs")).args(["--manifest-path=../custom.toml", "--no-build"]));
    assert_success(&invoke());
    assert!(!root.join("proofs/.solcore").exists());
    assert!(!root.join("unused").exists());
    let sol = root.join("lean/.solcore/Sol");
    assert_names(
        &sol,
        &[
            "Extra.lean",
            "Main.lean",
            "Std.lean",
            "extra.sail.json",
            "main.sail.json",
            "std.sail.json",
        ],
    );
    check_loader(&sol, "extra", "Extra", None);
    check_loader(&sol, "main", "Main", Some(("extra", "Extra")));
    let std = check_loader(&sol, "std", "Std", None);

    fs::write(entry, source).unwrap();
    assert_success(&invoke());
    assert_names(
        &sol,
        &["Main.lean", "Std.lean", "main.sail.json", "std.sail.json"],
    );
    assert_eq!(check_loader(&sol, "std", "Std", None), std);
}

#[test]
fn prove_rejects_a_document_with_two_dependencies_before_writing_files() {
    let project = project();
    let root = project.path();
    fs::write(
        root.join("solcore.toml"),
        format!("{MANIFEST}\n[libraries]\nextra = 'libs/extra'\n"),
    )
    .unwrap();
    fs::create_dir_all(root.join("libs/extra")).unwrap();
    fs::write(
        root.join("libs/extra/util.sol"),
        "pragma solcore;\nexport { g };\nfunction g() returns (word) { return 1; }\n",
    )
    .unwrap();
    fs::write(
        root.join("src/main.sol"),
        "\
pragma solcore;
import * from std;
import { g } from @extra.util;
function f() returns (uint256) { return uint256(g()); }
",
    )
    .unwrap();

    let output = run(prove(root).arg("--no-build"));
    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(
        error.contains(
            "main.sail.json has 2 dependencies, but the Lean loader takes at most one dependency"
        ),
        "{error}"
    );
    assert!(!root.join("proofs/.solcore").exists());
}

#[test]
fn prove_refuses_missing_or_invalid_manifests() {
    let empty = tempfile::tempdir().unwrap();
    let missing = run(prove(empty.path()).arg("--no-build"));
    assert_eq!(missing.status.code(), Some(1));
    assert!(stderr(&missing).contains("could not find solcore.toml"));

    let project = project();
    let root = project.path();
    for (config, diagnostic) in [
        ("typo = 'src/main.sol'", "unknown key `package.typo`"),
        ("[prove]\noutput = 'lean'", "unknown key `prove.output`"),
        ("[typo]", "unknown key `typo`"),
        (
            "[libraries]\nbad-name = 'libs/bad'",
            "library name `bad-name` does not give a Lean identifier",
        ),
        (
            "[libraries]\nfoo = 'libs/one'\nFoo = 'libs/two'",
            "both map to Lean module `Sol.Foo`",
        ),
        (
            "[libraries]\nMain = 'libs/one'",
            "both map to Lean module `Sol.Main`",
        ),
    ] {
        fs::write(root.join("solcore.toml"), format!("{MANIFEST}\n{config}\n")).unwrap();
        let output = run(prove(root).arg("--no-build"));
        assert_eq!(output.status.code(), Some(1));
        assert!(stderr(&output).contains(diagnostic), "{}", stderr(&output));
        assert!(!root.join("proofs/.solcore").exists());
    }
}

#[test]
fn prove_preserves_the_existing_frontend_diagnostic_and_writes_nothing_on_error() {
    let project = project();
    let root = project.path();
    let entry = root.join("src/main.sol");
    fs::write(&entry, "pragma solcore;\nfunction broken(\n").unwrap();
    let proof = run(prove(root).arg("--no-build"));
    let compiler = run(cli(root).args(["--emit-sail", "src/main.sol"]));
    assert_eq!(proof.status.code(), Some(1));
    assert_eq!(proof.status, compiler.status);
    assert!(!proof.stderr.is_empty());
    assert_eq!(proof.stderr, compiler.stderr);
    assert!(!root.join("proofs/.solcore").exists());
}

#[test]
fn prove_reports_missing_lakefile_and_lake_after_generation() {
    let project = project();
    let root = project.path();
    let proofs = root.join("proofs");
    let bin = root.join("empty-bin");
    fs::create_dir(&bin).unwrap();

    fs::remove_file(proofs.join("lakefile.toml")).unwrap();
    let output = run(prove(root).env("PATH", &bin));
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no lakefile found"));
    check_loader(
        &proofs.join(".solcore/Sol"),
        "main",
        "Main",
        Some(("std", "Std")),
    );

    fs::write(proofs.join("lakefile.toml"), LAKEFILE).unwrap();
    let output = run(prove(root).env("PATH", &bin));
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("could not find `lake` on PATH"));
}

#[cfg(unix)]
#[test]
fn prove_runs_lake_in_the_proofs_directory_and_forwards_output_and_status() {
    use std::os::unix::fs::PermissionsExt;

    let project = project();
    let root = project.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let lake = bin.join("lake");
    for code in [0, 37] {
        if code != 0 {
            fs::remove_file(root.join("proofs/lakefile.toml")).unwrap();
            fs::write(root.join("proofs/lakefile.lean"), "import Lake\n").unwrap();
        }
        fs::write(
            &lake,
            format!(
                "\
#!/bin/sh
[ \"$#\" -eq 1 ] && [ \"$1\" = build ] || exit 90
[ -f Main.lean ] && [ -f .solcore/Sol/Main.lean ] || exit 91
echo 'lake stdout'
echo 'lake stderr' >&2
exit {code}
"
            ),
        )
        .unwrap();
        fs::set_permissions(&lake, fs::Permissions::from_mode(0o755)).unwrap();
        let output = run(prove(root).env("PATH", &bin));
        assert_eq!(output.status.code(), Some(code), "{output:?}");
        assert_eq!(output.stdout, b"lake stdout\n");
        assert!(stderr(&output).ends_with("lake stderr\n"));
    }
}

#[test]
fn prove_writes_std_alone_and_loads_it_for_the_std_package() {
    // A copy of std's sources whose directory holds the manifest, as std/solcore.toml does.
    let dir = tempfile::tempdir().unwrap();
    let std = dir.path().join("std");
    copy_sol_files(Path::new(STD_ROOT), &std);
    fs::write(
        std.join("solcore.toml"),
        "[package]\nname = 'std'\nlibrary = 'std'\n",
    )
    .unwrap();
    let proofs = std.join("proofs");
    fs::create_dir(&proofs).unwrap();

    let output = run(prove(&proofs).arg("--no-build"));
    assert_success(&output);
    assert_eq!(stderr(&output), "solcore prove: 2 files written\n");
    let sol = proofs.join(".solcore/Sol");
    assert_names(&sol, &["Std.lean", "std.sail.json"]);
    let text = fs::read_to_string(sol.join("std.sail.json")).unwrap();
    assert_eq!(text, include_str!("fixtures/sail/std.sail.json"));
    let doc: Value = serde_json::from_str(&text).unwrap();
    let hash = doc["hash"].as_str().unwrap();
    assert_eq!(
        fs::read_to_string(sol.join("Std.lean")).unwrap(),
        format!(
            "import Solcore.Prove.Project.Load\n\nsolcore_load_project Sol.Std from \"std.sail.json\" hash \"{hash}\"\n"
        )
    );

    // `--std-root` replaces the manifest's directory: a changed body changes the document.
    let edited = dir.path().join("edited");
    copy_sol_files(Path::new(STD_ROOT), &edited);
    let source = fs::read_to_string(edited.join("std.sol")).unwrap();
    let changed = source.replace(
        "        case false {\n            return true;\n        }\n        case true {\n            return false;",
        "        case false {\n            return false;\n        }\n        case true {\n            return false;",
    );
    assert_ne!(changed, source);
    fs::write(edited.join("std.sol"), changed).unwrap();
    let output = run(prove(&proofs)
        .arg("--no-build")
        .arg("--std-root")
        .arg(&edited));
    assert_success(&output);
    assert_eq!(stderr(&output), "solcore prove: 2 files written\n");
    let doc: Value = serde_json::from_slice(&fs::read(sol.join("std.sail.json")).unwrap()).unwrap();
    assert_ne!(doc["hash"].as_str().unwrap(), hash);
}

#[test]
fn prove_refuses_an_entry_or_libraries_for_the_std_package() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (config, diagnostic) in [
        (
            "library = 'std'\nentry = 'std.sol'",
            "`package.entry` is not allowed for std",
        ),
        (
            "library = 'std'\n[libraries]\nextra = 'libs/extra'",
            "`libraries` is not allowed for std",
        ),
        (
            "library = 'other'",
            "`package.library` must be \"main\" or \"std\"",
        ),
    ] {
        fs::write(
            root.join("solcore.toml"),
            format!("[package]\nname = 'std'\n{config}\n"),
        )
        .unwrap();
        let output = run(prove(root).arg("--no-build"));
        assert_eq!(output.status.code(), Some(1));
        assert!(stderr(&output).contains(diagnostic), "{}", stderr(&output));
        assert!(!root.join("proofs/.solcore").exists());
    }
}

#[test]
fn cli_help_documents_prove_and_emit_sail() {
    let project = project();
    let general = run(cli(project.path()).arg("--help"));
    assert_success(&general);
    let help = String::from_utf8(general.stdout).unwrap();
    assert!(help.contains("prove [OPTIONS]"));
    assert!(help.contains("--emit-sail"));
    let subcommand = run(prove(project.path()).arg("--help"));
    assert_success(&subcommand);
    let help = String::from_utf8(subcommand.stdout).unwrap();
    assert!(help.contains("--manifest-path"));
    assert!(help.contains("--std-root"));
    assert!(help.contains("--no-build"));
}

fn project() -> TempDir {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::create_dir(root.join("proofs")).unwrap();
    fs::write(root.join("src/main.sol"), SOURCE).unwrap();
    fs::write(root.join("solcore.toml"), MANIFEST).unwrap();
    fs::write(root.join("proofs/Main.lean"), PROOFS).unwrap();
    fs::write(root.join("proofs/lakefile.toml"), LAKEFILE).unwrap();
    fs::write(root.join("proofs/lean-toolchain"), LEAN_TOOLCHAIN).unwrap();
    project
}

fn copy_sol_files(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap();
        // std's own proofs project holds no module.
        if path.is_dir() && name != "proofs" {
            copy_sol_files(&path, &to.join(name));
        } else if path.extension().is_some_and(|extension| extension == "sol") {
            fs::copy(&path, to.join(name)).unwrap();
        }
    }
}

fn cli(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_solcore"));
    command.current_dir(dir).env_remove("SOLCORE_STD");
    command
}

fn prove(dir: &Path) -> Command {
    let mut command = cli(dir);
    command.arg("prove");
    command
}

fn run(command: &mut Command) -> Output {
    command.output().expect("run solcore")
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "{}\n{}",
        output.status,
        stderr(output)
    );
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_names(dir: &Path, expected: &[&str]) {
    let files: BTreeSet<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| PathBuf::from(entry.unwrap().file_name()))
        .collect();
    assert_eq!(files, expected.iter().map(PathBuf::from).collect());
}

fn check_loader(
    sol: &Path,
    library: &str,
    segment: &str,
    dependency: Option<(&str, &str)>,
) -> String {
    let json = format!("{library}.sail.json");
    let doc: Value = serde_json::from_slice(&fs::read(sol.join(&json)).unwrap()).unwrap();
    assert_eq!(doc["library"], library);
    let hash = doc["hash"].as_str().unwrap();
    let loader = fs::read_to_string(sol.join(format!("{segment}.lean"))).unwrap();
    let dependencies: Vec<_> = doc["depends"]
        .as_array()
        .unwrap()
        .iter()
        .map(|dep| dep["library"].as_str().unwrap())
        .collect();
    assert_eq!(dependencies, dependency.map(|(name, _)| name).as_slice());
    let expected = if library == "std" {
        format!(
            "import Solcore.Prove.Project.Load\nimport Solcore.Prove.Std\n\nsolcore_check_std hash \"{hash}\"\n"
        )
    } else {
        let import =
            dependency.map_or_else(String::new, |(_, module)| format!("import Sol.{module}\n"));
        format!(
            "import Solcore.Prove.Project.Load\n{import}\nsolcore_load_project Sol.{segment} from \"{json}\" hash \"{hash}\"\n"
        )
    };
    assert_eq!(loader, expected, "{segment}.lean");
    loader
}
