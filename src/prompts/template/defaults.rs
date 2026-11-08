//! Private, opt-in field defaults scoped to an exact template and its host script.
use anyhow::{bail, ensure, Context as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const MAX_BYTES: usize = 256 * 1024;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedFields {
    version: u8,
    fields: Vec<(String, String)>,
}

#[derive(Debug)]
pub(super) struct Defaults {
    file: PathBuf,
    revision: Option<[u8; 32]>,
}

fn check_scope(path: &Path) -> anyhow::Result<()> {
    if let Some(p) = crate::runtime_policy::owned_evaluation() {
        p.require_owned_path(path)?;
    }
    Ok(())
}
fn read(path: &Path) -> anyhow::Result<Option<String>> {
    check_scope(path)?;
    if let Some(dir) = path.parent() {
        match fs::symlink_metadata(dir) {
            Ok(m) => ensure!(
                m.is_dir() && !m.file_type().is_symlink(),
                "invalid defaults directory"
            ),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
    }
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(m) => ensure!(
            m.is_file() && !m.file_type().is_symlink() && m.len() <= MAX_BYTES as u64,
            "invalid defaults file"
        ),
    }
    Ok(Some(crate::atomic_file::read_private_file(path)?))
}
fn revision(data: Option<&str>) -> Option<[u8; 32]> {
    data.map(|s| Sha256::digest(s.as_bytes()).into())
}

impl Defaults {
    pub(super) fn open(
        root: &Path,
        owner: &str,
        template: &str,
        names: &[&str],
    ) -> anyhow::Result<(Self, Option<Vec<String>>)> {
        ensure!(!owner.is_empty(), "no script identity");
        let mut hash = Sha256::new();
        hash.update(b"script-kit-template-defaults-v1\0");
        hash.update((owner.len() as u64).to_be_bytes());
        hash.update(owner.as_bytes());
        hash.update(template.as_bytes());
        let file = root
            .join("db")
            .join("template-defaults")
            .join(format!("{:x}.json", hash.finalize()));
        let bytes = read(&file)?;
        let values = bytes
            .as_deref()
            .map(|raw| -> anyhow::Result<Vec<String>> {
                let doc: SavedFields = serde_json::from_str(raw)
                    .map_err(|_| anyhow::anyhow!("invalid template defaults record"))?;
                ensure!(
                    doc.version == 1
                        && doc
                            .fields
                            .iter()
                            .map(|(k, _)| k.as_str())
                            .eq(names.iter().copied()),
                    "template fields do not match"
                );
                Ok(doc.fields.into_iter().map(|(_, v)| v).collect())
            })
            .transpose()?;
        Ok((
            Self {
                file,
                revision: revision(bytes.as_deref()),
            },
            values,
        ))
    }
    pub(super) fn saved(&self) -> bool {
        self.revision.is_some()
    }
    pub(super) fn write(&mut self, fields: Option<Vec<(String, String)>>) -> anyhow::Result<()> {
        check_scope(&self.file)?;
        let dir = self.file.parent().context("defaults directory missing")?;
        crate::atomic_file::ensure_private_directory(dir)?;
        let lock = dir.join(".writer.lock");
        check_scope(&lock)?;
        let mut options = fs::OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        let owner = options.open(lock)?;
        owner.try_lock().context("template defaults busy")?;
        if revision(read(&self.file)?.as_deref()) != self.revision {
            bail!("the saved defaults changed in another form");
        }
        match fields {
            Some(fields) => {
                let raw = serde_json::to_string(&SavedFields { version: 1, fields })?;
                ensure!(raw.len() <= MAX_BYTES, "field defaults exceed size limit");
                crate::atomic_file::write_private_atomic(&self.file, raw.as_bytes())?;
                self.revision = revision(Some(&raw));
            }
            None => {
                if self.saved() {
                    fs::remove_file(&self.file)?;
                }
                self.revision = None;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reusable_fields_are_private_to_one_script_and_template_and_stale_forms_cannot_overwrite_them(
    ) {
        let root = tempfile::tempdir().unwrap();
        let open = |who, template| Defaults::open(root.path(), who, template, &["host"]).unwrap();
        let (mut first, none) = open("script A", "Hi {{host}}");
        assert!(none.is_none());
        assert!(!root.path().join("db").exists());
        let (mut stale, _) = open("script A", "Hi {{host}}");
        first
            .write(Some(vec![("host".into(), "Meadow".into())]))
            .unwrap();
        assert!(stale
            .write(Some(vec![("host".into(), "Late".into())]))
            .is_err());
        let (mut reopened, fields) = open("script A", "Hi {{host}}");
        assert_eq!(fields.unwrap(), ["Meadow"]);
        assert!(open("script B", "Hi {{host}}").1.is_none());
        assert!(open("script A", "Bye {{host}}").1.is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&reopened.file).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        reopened.write(None).unwrap();
        assert!(open("script A", "Hi {{host}}").1.is_none());
    }
}
