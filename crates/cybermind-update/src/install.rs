//! Puts the files of a new version in place of the old ones.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use zip::ZipArchive;

const NEW: &str = ".cybermind-new";
const OLD: &str = ".cybermind-old";

/// Where the running app is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    /// An app bundle on a Mac, replaced as a whole.
    Bundle(PathBuf),
    /// A folder with programs, replaced one by one: Windows does not allow
    /// moving the folder of a running program.
    Folder(PathBuf),
}

impl Installed {
    pub fn of(program: &Path) -> Option<Installed> {
        let is_bundle = |path: &&Path| path.extension().is_some_and(|e| e == "app");
        match program.ancestors().find(is_bundle) {
            Some(bundle) => Some(Installed::Bundle(bundle.to_owned())),
            None => Some(Installed::Folder(program.parent()?.to_owned())),
        }
    }

    /// The folder in which files are created and moved.
    fn workplace(&self) -> Result<&Path> {
        match self {
            Installed::Bundle(bundle) => bundle.parent().context("the app has no folder"),
            Installed::Folder(folder) => Ok(folder),
        }
    }

    /// Whether this user may change the installed files. System packages are
    /// updated by the system instead.
    pub fn is_writable(&self) -> bool {
        let Ok(folder) = self.workplace() else {
            return false;
        };
        let probe = folder.join(NEW);
        fs::remove_dir_all(&probe).ok();
        let writable = fs::create_dir(&probe).is_ok();
        fs::remove_dir(&probe).ok();
        writable
    }

    /// Installs an archive that was checked. If it fails, the old version is
    /// still there.
    pub fn replace(&self, archive: &[u8]) -> Result<()> {
        let folder = self.workplace()?;
        let (new, old) = (folder.join(NEW), folder.join(OLD));
        for leftover in [&new, &old] {
            if leftover.exists() {
                fs::remove_dir_all(leftover)?;
            }
        }
        fs::create_dir(&new).context("the folder of the app cannot be changed")?;
        let moved = unpack(archive, &new).and_then(|()| {
            fs::create_dir(&old)?;
            self.swap(&new, &old)
        });
        fs::remove_dir_all(&new).ok();
        // Only if it is empty, as it is when everything was moved back.
        fs::remove_dir(&old).ok();
        moved
    }

    fn swap(&self, new: &Path, old: &Path) -> Result<()> {
        // What moves where: the archive has one folder at its top.
        let top = only_entry(new)?;
        let moves: Vec<(PathBuf, PathBuf)> = match self {
            Installed::Bundle(bundle) => vec![(top, bundle.clone())],
            Installed::Folder(folder) => fs::read_dir(top)?
                .map(|entry| {
                    let entry = entry?;
                    Ok((entry.path(), folder.join(entry.file_name())))
                })
                .collect::<Result<_>>()?,
        };
        let mut done: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
        for (from, to) in moves {
            if let Err(error) = exchange(&from, &to, old, &mut done) {
                undo(done);
                return Err(error).context("the new version could not be put in place");
            }
        }
        // Fails on Windows while the old version runs; see `clean_up`.
        fs::remove_dir_all(old).ok();
        Ok(())
    }

    /// Removes what the last update could not.
    pub fn clean_up(&self) {
        if let Ok(folder) = self.workplace() {
            fs::remove_dir_all(folder.join(OLD)).ok();
        }
    }
}

fn exchange(
    from: &Path,
    to: &Path,
    old: &Path,
    done: &mut Vec<(PathBuf, Option<PathBuf>)>,
) -> Result<()> {
    let mut saved = None;
    if to.symlink_metadata().is_ok() {
        let place = old.join(to.file_name().context("no name")?);
        fs::rename(to, &place)?;
        saved = Some(place);
    }
    done.push((to.to_owned(), saved));
    fs::rename(from, to)?;
    Ok(())
}

fn undo(done: Vec<(PathBuf, Option<PathBuf>)>) {
    for (place, saved) in done.into_iter().rev() {
        if place.is_dir() {
            fs::remove_dir_all(&place).ok();
        } else {
            fs::remove_file(&place).ok();
        }
        if let Some(saved) = saved {
            fs::rename(saved, place).ok();
        }
    }
}

fn only_entry(folder: &Path) -> Result<PathBuf> {
    let mut entries = fs::read_dir(folder)?;
    let first = entries.next().context("the update is empty")??;
    ensure!(entries.next().is_none(), "the update has the wrong form");
    Ok(first.path())
}

fn unpack(archive: &[u8], folder: &Path) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(archive))?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.enclosed_name().context("a file has a bad name")?;
        ensure!(!entry.is_symlink(), "the update has the wrong form");
        let path = folder.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        std::io::copy(&mut entry, &mut fs::File::create(&path)?)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(mode & 0o777))?;
        }
    }
    Ok(())
}
