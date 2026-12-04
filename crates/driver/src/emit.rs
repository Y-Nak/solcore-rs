use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use hir::{
    diag::{Diagnostic, DiagnosticCode, DiagnosticLevel},
    input::SourceFile,
};
use nameres::{Db as _, LibraryId, ModuleId, ModuleTree, module_id_from_key, module_key_for_path};

use crate::{
    args::{Args, EmitTarget},
    db::DriverDb,
    diagnostics::render_diagnostics,
    paths::{module_fs_snapshot_for_roots, source_file_for_path},
};

#[derive(Debug)]
pub(crate) enum BackendFailure {
    Diagnostics(Vec<Diagnostic>),
    Message(String),
}

pub(crate) fn maybe_emit_abi_outputs(
    db: &DriverDb,
    entry: ModuleId<'_>,
    args: &Args,
) -> Result<(), String> {
    if !args.emit_abi {
        return Ok(());
    }

    let outputs = compiler::collect_contract_abis(db, entry, compiler::AbiLibraryScope::Main)
        .map_err(|errors| {
            errors
                .into_iter()
                .map(format_abi_collection_error)
                .collect::<Vec<_>>()
                .join("\n")
        })?;
    for (name, abi) in outputs {
        let filename = format!("{name}.abi");
        write_output_file(&PathBuf::from(filename), args.output_dir.as_deref(), &abi)?;
    }
    Ok(())
}

/// Writes the complete std document and the reachable application libraries.
pub(crate) fn maybe_emit_k_outputs(
    db: &DriverDb,
    entry_file: SourceFile,
    args: &Args,
) -> Result<(), String> {
    if !args.emit_k {
        return Ok(());
    }
    for document in k_documents(db, entry_file, args)? {
        let filename = format!("{}.k.json", document.library);
        write_output_file(
            &PathBuf::from(filename),
            args.output_dir.as_deref(),
            &document.text,
        )?;
        eprintln!(
            "k: {}: {} functions with a body, {} without ({})",
            document.library,
            document.written,
            document.refused.len(),
            document.hash
        );
        let mut forms = std::collections::BTreeMap::<&str, usize>::new();
        for (_, form) in &document.refused {
            *forms.entry(form.as_str()).or_default() += 1;
        }
        let mut forms = forms.into_iter().collect::<Vec<_>>();
        forms.sort_by(|left, right| right.1.cmp(&left.1));
        for (form, count) in forms {
            eprintln!("k:   {count:5}  {form}");
        }
    }
    Ok(())
}

pub(crate) fn k_documents(
    db: &DriverDb,
    entry_file: SourceFile,
    args: &Args,
) -> Result<Vec<specialize::KDocument>, String> {
    use sha2::{Digest, Sha256};

    let module = parser::parse_file_to_hir(db, entry_file).module(db);
    let sha256 = |bytes: &[u8]| {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    };
    let std_db = load_k_std(db.module_tree().std_root(db))?;
    let mut tolerated = BTreeMap::new();
    let checked = check_k_std(&std_db, &mut tolerated);
    if !tolerated.is_empty() {
        let count: usize = tolerated.values().map(Vec::len).sum();
        let modules = tolerated.keys().cloned().collect::<Vec<_>>().join(", ");
        eprintln!(
            "k: tolerated {count} std diagnostics ({}) in {modules}",
            DiagnosticCode::TYPECK_ORPHAN_INSTANCE
        );
    }
    checked.map_err(|(module, errors)| {
        format!(
            "cannot emit K for {module}:\n{}",
            render_diagnostics(&std_db, &errors, args),
        )
    })?;
    Ok(specialize::k_documents(db, module, &std_db, &sha256))
}

fn check_k_std(
    db: &DriverDb,
    tolerated: &mut BTreeMap<String, Vec<Diagnostic>>,
) -> Result<(), (String, Vec<Diagnostic>)> {
    for (key, &file) in db.module_file_snapshot().files(db) {
        let id = module_id_from_key(db, key);
        let (orphans, errors): (Vec<_>, Vec<_>) = nameres::module_diagnostics_with_bodies(db, id)
            .into_iter()
            .chain(hir_ty::infer::check_module_types(db, id))
            .map(|diagnostic| diagnostic.lower(db))
            .filter(|diagnostic| diagnostic.level == DiagnosticLevel::Error)
            .partition(|diagnostic| {
                key.library == LibraryId::Std
                    && diagnostic.code.as_deref() == Some(DiagnosticCode::TYPECK_ORPHAN_INSTANCE)
                    && diagnostic.primary_file(db) == Some(file)
            });
        if !orphans.is_empty() {
            tolerated.insert(id.display(db).to_string(), orphans);
        }
        if !errors.is_empty() {
            return Err((id.display(db).to_string(), errors));
        }
    }
    Ok(())
}

/// A separate database keeps application definitions out of std inference,
/// and keeps the extra std modules out of the application's frontend and backends.
fn load_k_std(root: &Path) -> Result<DriverDb, String> {
    let mut db = DriverDb::new();
    db.module_tree = Some(ModuleTree::new(
        &db,
        PathBuf::new(),
        root.to_owned(),
        Default::default(),
    ));
    let mut error = None;
    let snapshot = module_fs_snapshot_for_roots(&db, [root], |path, err| {
        error.get_or_insert_with(|| format!("cannot enumerate std at `{}`: {err}", path.display()));
    });
    if let Some(error) = error {
        return Err(error);
    }
    db.module_fs_snapshot = Some(snapshot);
    let mut files = rustc_hash::FxHashMap::default();
    for path in snapshot.existing_files(&db) {
        let key = module_key_for_path(LibraryId::Std, root, path)
            .ok_or_else(|| format!("invalid std module path `{}`", path.display()))?;
        let source = fs::read_to_string(path)
            .map_err(|err| format!("cannot read std module `{}`: {err}", path.display()))?;
        let file = source_file_for_path(&db, path, source)?;
        files.insert(key, file);
    }
    db.module_files = files;
    db.sync_module_file_snapshot();
    Ok(db)
}

fn format_abi_collection_error(error: compiler::AbiCollectionError) -> String {
    match error {
        compiler::AbiCollectionError::MissingModuleSource { module } => format!(
            "source for reachable module `{}` is unavailable while collecting contract ABIs",
            module.logical_path.join(".")
        ),
        compiler::AbiCollectionError::Render {
            contract, message, ..
        } => format!("failed to render ABI for contract `{contract}`: {message}"),
        compiler::AbiCollectionError::NameCollision {
            name,
            first_module,
            second_module,
        } => {
            let filename = format!("{name}.abi");
            let first_module = first_module.logical_path.join(".");
            let second_module = second_module.logical_path.join(".");
            format!(
                "cannot emit `{filename}` for contracts named `{name}` in both `{first_module}` and `{second_module}`; rename one contract to give each ABI a unique output filename"
            )
        }
    }
}

pub(crate) fn maybe_emit_backend_outputs(
    db: &DriverDb,
    entry_file: SourceFile,
    args: &Args,
) -> Result<Vec<Diagnostic>, BackendFailure> {
    if args.emit_hull.is_none() && args.emit_yul.is_none() && args.emit_sonatina.is_none() {
        return Ok(Vec::new());
    }

    let stdout_backends = [
        ("--emit-hull", &args.emit_hull),
        ("--emit-yul", &args.emit_yul),
        ("--emit-sonatina", &args.emit_sonatina),
    ]
    .into_iter()
    .filter(|(_, target)| matches!(target.as_ref(), Some(EmitTarget::Stdout)))
    .map(|(option, _)| option)
    .collect::<Vec<_>>();
    if stdout_backends.len() > 1 {
        return Err(BackendFailure::Message(format!(
            "cannot write multiple backend outputs to stdout: {}",
            stdout_backends.join(", ")
        )));
    }

    let compiler::CheckedHull {
        program,
        diagnostics,
    } = compiler::build_checked_hull(db, entry_file, args.specialize_options)
        .map_err(BackendFailure::Diagnostics)?;

    if let Some(target) = &args.emit_hull {
        write_emit_output(
            target,
            args.output_dir.as_deref(),
            &hull::pretty_program(db, &program),
        )?;
    }
    if let Some(target) = &args.emit_yul {
        let yul = yul::render_hull_program_object(db, &program, args.emit_yul_object.as_deref())
            .map_err(|err| BackendFailure::Message(format!("Yul translation failed:\n  {err}")))?;
        write_emit_output(target, args.output_dir.as_deref(), &yul)?;
    }
    if let Some(target) = &args.emit_sonatina {
        let sonatina = sonatina::render_hull_program(db, &program).map_err(|err| {
            BackendFailure::Message(format!("Sonatina translation failed:\n  {err}"))
        })?;
        write_emit_output(target, args.output_dir.as_deref(), &sonatina)?;
    }
    Ok(diagnostics)
}

fn write_emit_output(
    target: &EmitTarget,
    output_dir: Option<&Path>,
    content: &str,
) -> Result<(), BackendFailure> {
    match target {
        EmitTarget::Stdout => {
            print!("{content}");
            Ok(())
        }
        EmitTarget::File(path) => {
            write_output_file(path, output_dir, content).map_err(BackendFailure::Message)
        }
    }
}

fn write_output_file(path: &Path, output_dir: Option<&Path>, content: &str) -> Result<(), String> {
    let path = emit_file_path(path, output_dir);
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create `{}`: {err}", parent.display()))?;
    }
    fs::write(&path, content).map_err(|err| format!("failed to write `{}`: {err}", path.display()))
}

fn emit_file_path(path: &Path, output_dir: Option<&Path>) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(output_dir) = output_dir {
        output_dir.join(path)
    } else {
        path.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerated_std_diagnostics_match_the_known_impls() {
        std::thread::Builder::new()
            .stack_size(crate::COMPILER_STACK_SIZE)
            .spawn(|| {
                let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std").canonicalize().unwrap();
                let db = load_k_std(&root).unwrap();
                let mut tolerated = BTreeMap::new();
                check_k_std(&db, &mut tolerated).unwrap();

                let mut actual = Vec::new();
                for (module, diagnostics) in tolerated {
                    for diagnostic in diagnostics {
                        assert_eq!(diagnostic.code.as_deref(), Some("SC0246"));
                        actual.push((module.clone(), diagnostic.message));
                    }
                }
                let mut expected = Vec::new();
                for width in [8, 16, 32, 64, 128, 256] {
                    for op in ["Add", "Sub", "Mul", "Div", "Mod"] {
                        expected.push((
                            "std.unchecked.signed".to_owned(),
                            format!("impl `int{width}: Unchecked{op}` must be defined next to its trait or its type"),
                        ));
                    }
                }
                actual.sort();
                expected.sort();
                assert_eq!(actual, expected);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
