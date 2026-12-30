//! Puts the files of a new version in place of the old ones.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use zip::ZipArchive;

const NEW: &str = ".cybermind-new";
const OLD: &str = ".cybermind-old";
/// All files of a new version together, unpacked.
const LARGEST_VERSION: u64 = 2_000_000_000;

/// The running app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub place: Place,
    /// The program, seen from the bundle or folder.
    program: PathBuf,
}

/// Where the app is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// An app bundle on a Mac, replaced as a whole.
    Bundle(PathBuf),
    /// A folder with programs, replaced one by one: Windows does not allow
    /// moving the folder of a running program.
    Folder(PathBuf),
}

impl Installed {
    pub fn of(program: &Path) -> Option<Installed> {
        let is_bundle = |path: &&Path| path.extension().is_some_and(|e| e == "app");
        let (top, place) = match program.ancestors().find(is_bundle) {
            Some(bundle) => (bundle, Place::Bundle(bundle.to_owned())),
            None => {
                let folder = program.parent()?;
                (folder, Place::Folder(folder.to_owned()))
            }
        };
        let program = program.strip_prefix(top).ok()?.to_owned();
        Some(Installed { place, program })
    }

    /// The folder in which files are created and moved.
    fn workplace(&self) -> Result<&Path> {
        match &self.place {
            Place::Bundle(bundle) => bundle.parent().context("the app has no folder"),
            Place::Folder(folder) => Ok(folder),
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
        let moved = unpack(archive, &new, LARGEST_VERSION).and_then(|()| {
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
        ensure!(
            top.join(&self.program).is_file(),
            "the update does not contain the app"
        );
        let moves: Vec<(PathBuf, PathBuf)> = match &self.place {
            Place::Bundle(bundle) => vec![(top, bundle.clone())],
            Place::Folder(folder) => fs::read_dir(top)?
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

fn unpack(archive: &[u8], folder: &Path, largest: u64) -> Result<()> {
    let mut archive = ZipArchive::new(Cursor::new(archive))?;
    let mut left = largest;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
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
        #[cfg(unix)]
        let mode = entry.unix_mode();
        // The size that the archive names may be wrong.
        let mut content = entry.take(left + 1);
        let size = std::io::copy(&mut content, &mut fs::File::create(&path)?)?;
        left = left
            .checked_sub(size)
            .context("the update is larger than expected")?;
        #[cfg(unix)]
        if let Some(mode) = mode {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(mode & 0o777))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;

    use super::*;

    #[test]
    fn unpacking_stops_at_the_largest_size() {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in ["A/one", "A/two"] {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(&[0; 50_000]).unwrap();
        }
        let archive = zip.finish().unwrap().into_inner();
        let folder = tempfile::tempdir().unwrap();
        unpack(&archive, folder.path(), 100_000).unwrap();
        let error = unpack(&archive, folder.path(), 60_000).unwrap_err();
        assert!(error.to_string().contains("larger"), "{error}");
        let written = fs::metadata(folder.path().join("A/two")).unwrap().len();
        assert_eq!(written, 10_001);
    }
}
