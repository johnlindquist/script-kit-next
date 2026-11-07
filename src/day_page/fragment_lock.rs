//! Script Kit's per-fragment editing lock. Never changes permissions on the Markdown file
//! or claims to prevent edits from other applications.
use super::{DayPageBinding, DayPageDocumentSession};
use anyhow::{anyhow, ensure, Context as _, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
};

struct Marker {
    dir: PathBuf,
    file: PathBuf,
    contents: String,
}
impl Marker {
    fn for_fragment(fragments: &Path, path: &Path) -> Result<Self> {
        ensure!(
            path.parent() == Some(fragments),
            "fragment outside its notebook"
        );
        let key = path
            .file_name()
            .and_then(|n| n.to_str())
            .context("unavailable fragment name")?;
        let digest = format!("{:x}", Sha256::digest(key.as_bytes()));
        let dir = fragments.join(".scriptkit-locks");
        let file = dir.join(&digest);
        if let Some(p) = crate::runtime_policy::owned_evaluation() {
            p.require_owned_path(path)?;
            p.require_owned_path(&file)?;
        }
        if let Ok(m) = fs::symlink_metadata(&dir) {
            ensure!(
                m.is_dir() && !m.file_type().is_symlink(),
                "invalid fragment lock directory"
            );
        }
        Ok(Self {
            dir,
            file,
            contents: format!("script-kit-edit-lock-v1 {digest}\n"),
        })
    }
    fn status(&self) -> Result<bool> {
        match fs::symlink_metadata(&self.file) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
            Ok(m) => {
                ensure!(
                    m.is_file()
                        && !m.file_type().is_symlink()
                        && m.len() == self.contents.len() as u64,
                    "invalid fragment lock"
                );
                ensure!(
                    crate::atomic_file::read_private_file(&self.file)? == self.contents,
                    "fragment lock changed"
                );
                Ok(true)
            }
        }
    }
    fn reserve(&self) -> Result<File> {
        crate::atomic_file::ensure_private_directory(&self.dir)?;
        let mut opt = OpenOptions::new();
        opt.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opt.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let p = self.dir.join(".writer");
        if let Some(policy) = crate::runtime_policy::owned_evaluation() {
            policy.require_owned_path(&p)?;
        }
        let lock = opt.open(p)?;
        lock.try_lock().context("fragment busy")?;
        Ok(lock)
    }
    fn set(&self, on: bool) -> Result<()> {
        let _reservation = self.reserve()?;
        if self.status()? != on {
            if on {
                crate::atomic_file::write_private_atomic(&self.file, self.contents.as_bytes())?;
            } else {
                fs::remove_file(&self.file)?;
            }
        }
        Ok(())
    }
}
impl DayPageDocumentSession {
    fn edit_marker(&self) -> Result<Option<Marker>> {
        match self.binding() {
            DayPageBinding::Fragment { fragment_path, .. } => {
                Marker::for_fragment(&self.substrate().paths().fragments_dir(), fragment_path)
                    .map(Some)
            }
            _ => Ok(None),
        }
    }
    pub fn fragment_edit_locked(&self) -> Result<bool> {
        self.edit_marker()?.map_or(Ok(false), |m| m.status())
    }
    pub fn set_fragment_edit_lock(&self, locked: bool) -> Result<()> {
        self.edit_marker()?
            .ok_or_else(|| anyhow!("no current fragment"))?
            .set(locked)
    }
    pub(super) fn reserve_fragment_save(&self) -> Result<Option<File>> {
        let Some(m) = self.edit_marker()? else {
            return Ok(None);
        };
        let reservation = m.reserve()?;
        ensure!(!m.status()?, "fragment locked for reading");
        Ok(Some(reservation))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_lock_is_private_durable_and_only_for_the_chosen_fragment() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let make = |name: &str| Marker::for_fragment(root, &root.join(name)).unwrap();
        let a = make("a.md");
        let b = make("b.md");
        assert!(!a.status().unwrap());
        a.set(true).unwrap();
        assert!(make("a.md").status().unwrap());
        assert!(!b.status().unwrap());
        let reservation = a.reserve().unwrap();
        assert!(a.set(false).is_err());
        drop(reservation);
        a.set(false).unwrap();
        assert!(!a.status().unwrap());
        assert!(Marker::for_fragment(root, Path::new("/outside/a.md")).is_err());
    }
}
