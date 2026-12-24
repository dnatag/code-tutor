//! Reading and writing the files of this tool.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// The files in a folder whose names end in `ending`, in order.
pub fn in_folder(folder: &Path, ending: &str) -> Result<Vec<PathBuf>> {
    let entries = fs::read_dir(folder).with_context(|| format!("Can't read {}", folder.display()))?;
    let mut paths = entries.map(|entry| Ok(entry?.path())).collect::<Result<Vec<_>>>()?;
    paths.retain(|path| path.file_name().is_some_and(|name| name.to_string_lossy().ends_with(ending)));
    paths.sort();
    Ok(paths)
}

pub fn read<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let text = fs::read_to_string(path).with_context(|| format!("Can't read {}", path.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} isn't as expected", path.display()))
}

pub fn write(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, serde_json::to_string_pretty(value)? + "\n")
        .with_context(|| format!("Can't write {}", path.display()))
}

/// Whether one of the texts after `--only` is in the name.
pub fn is_wanted(name: &str, only: &[String]) -> bool {
    only.iter().any(|part| name.contains(part.as_str()))
}
