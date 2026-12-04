use std::{
    env, fs, io,
    path::{Component, Path, PathBuf},
};

use toml_edit::{Document, Item, TableLike};

use crate::paths::absolutize;

pub(crate) struct Manifest {
    pub(crate) entry: PathBuf,
    pub(crate) proof_dir: PathBuf,
    pub(crate) libraries: Vec<(String, PathBuf)>,
}

impl Manifest {
    pub(crate) fn load(explicit: Option<&Path>) -> Result<Self, String> {
        let path = match explicit {
            Some(path) => absolutize(path)
                .map_err(|err| format!("failed to resolve manifest `{}`: {err}", path.display()))?,
            None => find_manifest()?,
        };
        let source = fs::read_to_string(&path)
            .map_err(|err| format!("failed to read manifest `{}`: {err}", path.display()))?;
        Self::parse(&source, path.parent().unwrap_or(&path))
            .map_err(|err| format!("invalid manifest `{}`: {err}", path.display()))
    }

    fn parse(source: &str, root: &Path) -> Result<Self, String> {
        let doc = Document::parse(source).map_err(|err| err.to_string())?;
        let top = doc.as_table();
        check_keys(top, "", &["package", "libraries", "prove"])?;

        let package = table(top, "package")?.ok_or("missing [package] table")?;
        check_keys(package, "package.", &["name", "entry"])?;
        if package
            .get("name")
            .and_then(Item::as_str)
            .is_none_or(str::is_empty)
        {
            return Err("`package.name` must be a nonempty string".to_owned());
        }
        let entry = resolve_path(root, package.get("entry"), "package.entry", "src/main.sol")?;

        let prove = table(top, "prove")?;
        if let Some(prove) = prove {
            check_keys(prove, "prove.", &["dir"])?;
        }
        let proof_dir = resolve_path(
            root,
            prove.and_then(|prove| prove.get("dir")),
            "prove.dir",
            "proofs",
        )?;

        let mut libraries = Vec::new();
        if let Some(table) = table(top, "libraries")? {
            for (name, item) in table.iter() {
                let path = resolve_path(root, Some(item), &format!("libraries.{name}"), "")?;
                libraries.push((name.to_owned(), path));
            }
        }
        Ok(Self {
            entry,
            proof_dir,
            libraries,
        })
    }
}

fn find_manifest() -> Result<PathBuf, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("failed to read current directory: {err}"))?;
    for dir in cwd.ancestors() {
        let path = dir.join("solcore.toml");
        match fs::symlink_metadata(&path) {
            Ok(_) => return Ok(path),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            Err(err) => {
                return Err(format!(
                    "failed to find manifest `{}`: {err}",
                    path.display()
                ));
            }
        }
    }
    Err(format!(
        "could not find solcore.toml in `{}` or any parent directory. Use --manifest-path PATH to specify it",
        cwd.display()
    ))
}

fn table<'a>(parent: &'a dyn TableLike, key: &str) -> Result<Option<&'a dyn TableLike>, String> {
    parent
        .get(key)
        .map(|item| {
            item.as_table_like()
                .ok_or_else(|| format!("`{key}` must be a table"))
        })
        .transpose()
}

fn check_keys(table: &dyn TableLike, prefix: &str, allowed: &[&str]) -> Result<(), String> {
    for (key, _) in table.iter() {
        if !allowed.contains(&key) {
            return Err(format!("unknown key `{prefix}{key}`"));
        }
    }
    Ok(())
}

fn resolve_path(
    root: &Path,
    item: Option<&Item>,
    key: &str,
    default: &str,
) -> Result<PathBuf, String> {
    let value = match item {
        Some(item) => item
            .as_str()
            .ok_or_else(|| format!("`{key}` must be a path string"))?,
        None => default,
    };
    let path = Path::new(value);
    if value.is_empty()
        || matches!(
            path.components().next(),
            Some(Component::Prefix(_) | Component::RootDir)
        )
    {
        return Err(format!(
            "`{key}` must be a nonempty path relative to the manifest"
        ));
    }
    absolutize(&root.join(path)).map_err(|err| format!("failed to resolve `{key}`: {err}"))
}
