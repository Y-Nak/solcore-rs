use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
};

use serde_json::{Value, value::RawValue};

use crate::{
    args::{Args, ProveArgs},
    manifest::{Manifest, Package},
    paths::absolutize,
};

pub(crate) struct ProofBuild {
    dir: PathBuf,
    no_build: bool,
    /// The package is std itself: its loader loads std's document instead of checking it
    /// against the std that solcore-lean ships.
    std_package: bool,
}

/// What `solcore prove` compiles before it writes the proofs' generated files.
pub(crate) enum ProveTarget {
    Program(Box<Args>, ProofBuild),
    /// std's document alone, from std's root.
    Std(PathBuf, ProofBuild),
}

impl ProofBuild {
    pub(crate) fn configure(options: ProveArgs) -> Result<ProveTarget, String> {
        let manifest = Manifest::load(options.manifest_path.as_deref())?;
        let mut build = Self {
            dir: manifest.proof_dir,
            no_build: options.no_build,
            std_package: false,
        };
        match manifest.package {
            Package::Main { entry, libraries } => {
                validate_library_names(libraries.iter().map(|(name, _)| name.as_str()))?;
                let args = Args::for_prove(entry, options.std_root, libraries)?;
                Ok(ProveTarget::Program(Box::new(args), build))
            }
            Package::Std { root } => {
                // `--std-root` stands in for the manifest's directory, as for a program.
                let root = match options.std_root {
                    Some(path) => absolutize(&path)
                        .map_err(|err| format!("failed to resolve `{}`: {err}", path.display()))?,
                    None => root,
                };
                if !root.is_dir() {
                    return Err(format!("std root `{}` is not a directory", root.display()));
                }
                build.std_package = true;
                Ok(ProveTarget::Std(root, build))
            }
        }
    }

    /// Write std's document and loader for std's own proofs, then build them.
    pub(crate) fn run_std(&self, std_root: &Path) -> Result<i32, String> {
        let args = Args::for_std_prove(std_root.to_owned());
        let document = crate::emit::sail_std_document(std_root, &args)?;
        self.run(vec![document])
    }

    pub(crate) fn run(&self, documents: Vec<specialize::SailDocument>) -> Result<i32, String> {
        let generated_dir = self.dir.join(".solcore");
        let written =
            sync_generated_files(&generated_dir, documents, self.std_package).map_err(|err| {
                format!(
                    "failed to update generated proofs in `{}`: {err}",
                    generated_dir.display()
                )
            })?;
        eprintln!("solcore prove: {written} files written");
        if self.no_build {
            return Ok(0);
        }
        self.lake_build()
    }

    fn lake_build(&self) -> Result<i32, String> {
        if !["lakefile.toml", "lakefile.lean"]
            .iter()
            .any(|file| self.dir.join(file).is_file())
        {
            return Err(format!(
                "no lakefile found in `{}` (expected lakefile.toml or lakefile.lean)",
                self.dir.display()
            ));
        }
        let status = Command::new("lake")
            .arg("build")
            .current_dir(&self.dir)
            .status();
        match status {
            Ok(status) => Ok(exit_code(status)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err("could not find `lake` on PATH".to_owned())
            }
            Err(err) => Err(format!(
                "failed to run `lake build` in `{}`: {err}",
                self.dir.display()
            )),
        }
    }
}

fn exit_code(status: ExitStatus) -> i32 {
    if let Some(code) = status.code() {
        return code;
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return 128 + signal;
        }
    }
    1
}

fn module_segment(library: &str) -> String {
    let mut chars = library.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn validate_library_names<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut modules = BTreeMap::new();
    for library in ["main", "std"].into_iter().chain(names) {
        let name = module_segment(library);
        let mut chars = name.chars();
        if !chars.next().is_some_and(is_lean_id_first) || !chars.all(is_lean_id_rest) {
            return Err(format!(
                "library name `{library}` does not give a Lean identifier"
            ));
        }
        if let Some(other) = modules.insert(name.clone(), library) {
            return Err(format!(
                "libraries `{other}` and `{library}` both map to Lean module `Sol.{name}`"
            ));
        }
    }
    Ok(())
}

// Lean's unescaped identifier characters, from Init.Meta.Defs (isIdFirst and isIdRest).
fn is_lean_id_first(ch: char) -> bool {
    ch.is_ascii_alphabetic()
        || ch == '_'
        || matches!(ch as u32,
        0x3b1..=0x3ba | 0x3bc..=0x3c9 | 0x391..=0x39f | 0x3a1..=0x3a2 | 0x3a4..=0x3a9
        | 0x3ca..=0x3fb | 0x1f00..=0x1ffe | 0x2100..=0x214f | 0x1d49c..=0x1d59f
        | 0xc0..=0xd6 | 0xd8..=0xf6 | 0xf8..=0xff | 0x100..=0x17f)
}

fn is_lean_id_rest(ch: char) -> bool {
    is_lean_id_first(ch)
        || ch.is_ascii_digit()
        || matches!(ch, '\'' | '!' | '?')
        || matches!(ch as u32, 0x2080..=0x2089 | 0x2090..=0x209c | 0x1d62..=0x1d6a | 0x2c7c)
}

fn lean_loader(
    doc: &specialize::SailDocument,
    json: &str,
    segment: &str,
    std_package: bool,
) -> io::Result<String> {
    // Read the dependency metadata without deserializing the program trees.
    let header: BTreeMap<&str, &RawValue> = serde_json::from_str(&doc.text)?;
    let format = header
        .get("format")
        .and_then(|value| serde_json::from_str::<String>(value.get()).ok());
    if format.as_deref() != Some(specialize::SailDocument::FORMAT) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "expected SAIL document format {} in {json}",
                specialize::SailDocument::FORMAT
            ),
        ));
    }
    let depends = header.get("depends").ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{json} has no `depends` field"),
        )
    })?;
    let dependencies: Vec<Value> = serde_json::from_str(depends.get())?;
    let mut loader = String::from("import Solcore.Prove.Project.Load\n");
    let dependency = match dependencies.as_slice() {
        [] => None,
        [dependency] => Some(dependency["library"].as_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{json} has an invalid dependency name"),
            )
        })?),
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{json} has {} dependencies, but the Lean loader takes at most one dependency",
                    dependencies.len()
                ),
            ));
        }
    };
    if doc.library == "std" && !std_package {
        loader.push_str(&format!(
            "import Solcore.Prove.Std\n\nsolcore_check_std hash \"{}\"\n",
            doc.hash
        ));
    } else {
        if let Some(dependency) = dependency {
            loader.push_str(&format!("import Sol.{}\n", module_segment(dependency)));
        }
        loader.push_str(&format!(
            "\nsolcore_load_project Sol.{segment} from \"{json}\" hash \"{}\"\n",
            doc.hash
        ));
    }
    Ok(loader)
}

fn sync_generated_files(
    dir: &Path,
    documents: Vec<specialize::SailDocument>,
    std_package: bool,
) -> io::Result<usize> {
    let mut files = Vec::with_capacity(documents.len() * 2);
    for doc in documents {
        let segment = module_segment(&doc.library);
        let json = format!("{}.sail.json", doc.library);
        let loader = lean_loader(&doc, &json, &segment, std_package)?;
        files.extend([(json, doc.text), (format!("{segment}.lean"), loader)]);
    }
    let expected: BTreeSet<_> = files.iter().map(|(file, _)| OsStr::new(file)).collect();
    let mut retained = BTreeSet::new();

    fs::create_dir_all(dir.parent().expect("generated directory has a parent"))?;
    ensure_generated_dir(dir)?;
    prune(dir, |name, kind| name == "Sol" && kind.is_dir())?;
    let sol = dir.join("Sol");
    ensure_generated_dir(&sol)?;
    prune(&sol, |name, kind| {
        let keep = kind.is_file() && expected.contains(name);
        if keep {
            retained.insert(name.to_os_string());
        }
        keep
    })?;

    let mut written = 0;
    for (file, content) in &files {
        let file = OsStr::new(file);
        let path = sol.join(file);
        let changed = match fs::read(&path) {
            Ok(bytes) => {
                // A case-insensitive filesystem can identify distinct library names as one file.
                if !retained.contains(file)
                    && !fs::read_dir(&sol)?
                        .any(|entry| entry.is_ok_and(|entry| entry.file_name() == file))
                {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("`{}` aliases another generated file", path.display()),
                    ));
                }
                bytes != content.as_bytes()
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => true,
            Err(err) => return Err(err),
        };
        if changed {
            let mut temp = tempfile::NamedTempFile::new_in(&sol)?;
            temp.write_all(content.as_bytes())?;
            temp.persist(&path)?;
            written += 1;
        }
    }
    Ok(written)
}

fn ensure_generated_dir(dir: &Path) -> io::Result<()> {
    match fs::create_dir(dir) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            if fs::symlink_metadata(dir)?.is_dir() {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("expected a generated directory at `{}`", dir.display()),
                ))
            }
        }
        Err(err) => Err(err),
    }
}

fn prune(dir: &Path, mut keep: impl FnMut(&OsStr, fs::FileType) -> bool) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if keep(&entry.file_name(), kind) {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::FileTypeExt;
            if kind.is_symlink_dir() {
                fs::remove_dir(entry.path())?;
                continue;
            }
        }
        if kind.is_dir() {
            fs::remove_dir_all(entry.path())?;
        } else {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loader_rejects_the_previous_document_format() {
        let doc = specialize::SailDocument {
            library: "main".into(),
            text: serde_json::json!({
                "format": concat!("solcore.", "k/1"),
                "depends": [],
            })
            .to_string(),
            hash: String::new(),
            written: 0,
            without_body: 0,
            refused: Vec::new(),
        };
        let error = lean_loader(&doc, "main.sail.json", "Main", false).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("solcore.sail/1"));
    }
}
