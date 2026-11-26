use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::{Path, PathBuf},
};
/// Build a plain tar of regular files and directories. Symlinks and special files are excluded.
pub fn pack(source: &Path) -> Result<(tempfile::TempDir, PathBuf)> {
    let tmp = tempfile::tempdir()?;
    let root = fs::canonicalize(source)?;
    ensure!(
        !tmp.path().starts_with(&root),
        "Choose a folder outside the temporary directory’s ancestors"
    );
    let name = root
        .file_name()
        .and_then(|n| n.to_str())
        .context("Folder needs a name")?;
    let path = tmp.path().join(format!("{name}.tar"));
    let mut tar = tar::Builder::new(fs::File::create(&path)?);
    tar.follow_symlinks(false);
    for entry in walkdir::WalkDir::new(&root)
        .follow_links(false)
        .sort_by_file_name()
    {
        let entry = entry?;
        let dest = Path::new(name).join(entry.path().strip_prefix(&root)?);
        if entry.file_type().is_dir() {
            tar.append_dir(dest, entry.path())?
        } else if entry.file_type().is_file() {
            tar.append_path_with_name(entry.path(), dest)?
        }
    }
    tar.finish()?;
    Ok((tmp, path))
}
