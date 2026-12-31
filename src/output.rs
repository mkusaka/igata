//! Publish generated files only after every function has been validated.
//! Staging occurs on the destination filesystem so renames can replace files
//! without truncating them or writing through hard links.
use crate::Res;
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, ErrorKind, Read, Write},
    path::{Component, Path, PathBuf},
};

#[cfg(any(target_os = "macos", test))]
fn system_alias(link: &Path, target: &Path) -> bool {
    // Only permit Apple's exact aliases, including the relative spelling.
    matches!(
        (link.to_str(), target.to_str()),
        (Some("/tmp"), Some("private/tmp" | "/private/tmp"))
            | (Some("/var"), Some("private/var" | "/private/var"))
    )
}

#[cfg(target_os = "macos")]
fn trusted_alias(path: &Path) -> Res<bool> {
    use std::os::unix::fs::MetadataExt;
    if path != Path::new("/tmp") && path != Path::new("/var") {
        return Ok(false);
    }
    let link = fs::symlink_metadata(path)?;
    if !link.is_symlink() || link.uid() != 0 {
        return Ok(false);
    }
    let target = fs::read_link(path)?;
    if !system_alias(path, &target) {
        return Ok(false);
    }
    for component in [PathBuf::from("/private"), Path::new("/").join(target)] {
        let meta = fs::symlink_metadata(component)?;
        if !meta.is_dir() || meta.uid() != 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

fn exists(path: &Path, directory: bool) -> Res<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.is_symlink() => Err("refusing a symlink in generated output".into()),
        Ok(m) if (directory && m.is_dir()) || (!directory && m.is_file()) => Ok(true),
        Ok(_) => Err("unexpected file type in generated output".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn matches(path: &Path, mut source: impl BufRead, mut len: usize) -> Res<bool> {
    let mut file = File::open(path)?;
    if file.metadata()?.len() != len as u64 {
        return Ok(false);
    }
    let mut buf = [0u8; 16384];
    while len != 0 {
        let available = source.fill_buf()?;
        let n = available.len().min(buf.len()).min(len);
        if n == 0 {
            return Ok(false);
        }
        file.read_exact(&mut buf[..n])?;
        if buf[..n] != available[..n] {
            return Ok(false);
        }
        source.consume(n);
        len -= n;
    }
    Ok(true)
}

/// A generated part can be large even when its functions are lowered in
/// bounded batches. Append directly to the private staging directory.
pub(super) struct SourcePart {
    writer: BufWriter<File>,
    staged: PathBuf,
    pub(super) len: usize,
}

impl SourcePart {
    pub(super) fn push(&mut self, code: &str) -> Res<()> {
        self.writer.write_all(code.as_bytes())?;
        self.len += code.len();
        Ok(())
    }
}

struct Change {
    destination: PathBuf,
    staged: PathBuf,
    backup: Option<PathBuf>,
}

pub(super) struct Output {
    root: PathBuf,
    stage: PathBuf,
    // Includes unchanged files so recipe packages can use an exact allowlist.
    pub(super) files: Vec<PathBuf>,
    pending: Vec<Change>,
    next_part: usize,
    keep_stage: bool,
}

impl Output {
    pub(super) fn new(root: &Path) -> Res<Self> {
        // Inspect each parent before descending. Only OS-owned aliases are permitted.
        let mut parent = PathBuf::new();
        for component in root.components() {
            parent.push(component);
            #[cfg(windows)]
            if matches!(component, Component::Prefix(_)) {
                continue;
            }
            #[cfg(target_os = "macos")]
            if parent != root && trusted_alias(&parent)? {
                continue;
            }
            exists(&parent, true)?;
        }
        fs::create_dir_all(root)?;
        let marker = root.join(".igata-generated");
        if fs::read_dir(root)?.next().is_some()
            && !(exists(&marker, false)? && matches(&marker, b"1\n".as_slice(), 2)?)
        {
            return Err("refusing to overwrite an unrelated directory".into());
        }
        exists(&root.join("src"), true)?;
        let stage = root.join(".igata-writing");
        let builder = &mut fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        // Exclusive creation also prevents two Igata writers from interleaving.
        builder.create(&stage)?;
        let mut result = Self {
            root: root.into(),
            stage,
            files: vec![],
            pending: vec![],
            next_part: 0,
            keep_stage: false,
        };
        result.put(&marker, b"1\n")?;
        Ok(result)
    }

    fn preflight(&self, path: &Path, create: bool) -> Res<bool> {
        let relative = path.strip_prefix(&self.root)?;
        if relative.as_os_str().is_empty()
            || path.starts_with(&self.stage)
            || relative
                .components()
                .any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err("invalid generated file path".into());
        }
        let mut parent = self.root.clone();
        for c in relative
            .parent()
            .ok_or("missing generated file parent")?
            .components()
        {
            parent.push(c);
            if !exists(&parent, true)? && create {
                fs::create_dir(&parent)?;
            }
        }
        exists(path, false)
    }

    pub(super) fn put(&mut self, path: &Path, bytes: impl AsRef<[u8]>) -> Res<()> {
        let bytes = bytes.as_ref();
        let old = self.preflight(path, false)?;
        self.files.push(path.strip_prefix(&self.root)?.to_owned());
        if old && matches(path, bytes, bytes.len())? {
            return Ok(());
        }
        let staged = self.stage.join(format!("new-{}", self.pending.len()));
        fs::write(&staged, bytes)?;
        self.queue_change(path, staged, old)
    }

    pub(super) fn source_part(&mut self) -> Res<SourcePart> {
        let staged = self.stage.join(format!("part-{}", self.next_part));
        self.next_part += 1;
        let file = File::create_new(&staged)?;
        Ok(SourcePart {
            writer: BufWriter::with_capacity(32 * 1024, file),
            staged,
            len: 0,
        })
    }

    pub(super) fn put_source_part(&mut self, path: &Path, part: SourcePart) -> Res<()> {
        let SourcePart {
            writer,
            staged,
            len,
        } = part;
        let file = writer.into_inner()?;
        if file.metadata()?.len() != len as u64 {
            return Err("incomplete staged source part".into());
        }
        drop(file);
        let old = self.preflight(path, false)?;
        self.files.push(path.strip_prefix(&self.root)?.to_owned());
        let same = old && matches(path, BufReader::new(File::open(&staged)?), len)?;
        if same {
            fs::remove_file(staged)?;
            return Ok(());
        }
        self.queue_change(path, staged, old)
    }

    fn queue_change(&mut self, path: &Path, staged: PathBuf, old: bool) -> Res<()> {
        let backup = if old {
            let backup = self.stage.join(format!("previous-{}", self.pending.len()));
            if fs::hard_link(path, &backup).is_err() {
                fs::copy(path, &backup)?;
            }
            Some(backup)
        } else {
            None
        };
        self.pending.push(Change {
            destination: path.into(),
            staged,
            backup,
        });
        Ok(())
    }

    pub(super) fn commit(mut self) -> Res<()> {
        // Resolve and create every parent before publishing even the first file.
        for change in &self.pending {
            if self.preflight(&change.destination, true)? != change.backup.is_some() {
                return Err("destination changed during generation".into());
            }
        }
        for (index, c) in self.pending.iter().enumerate() {
            if let Err(err) = fs::rename(&c.staged, &c.destination) {
                for old in self.pending[..index].iter().rev() {
                    let result = match &old.backup {
                        Some(backup) => fs::rename(backup, &old.destination),
                        None => fs::remove_file(&old.destination),
                    };
                    if result.is_err() {
                        self.keep_stage = true;
                    }
                }
                if self.keep_stage {
                    return Err(
                        "publish failed and rollback was incomplete, inspect .igata-writing".into(),
                    );
                }
                return Err(err.into());
            }
        }
        Ok(())
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        if !self.keep_stage {
            let _ = fs::remove_dir_all(&self.stage);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_temporary_alias_pairs_match() {
        for (link, target, expected) in [
            ("/tmp", "private/tmp", true),
            ("/var", "/private/var", true),
            ("tmp", "private/tmp", false),
            ("/tmp/work", "private/tmp", false),
            ("/var", "private/tmp", false),
            ("/tmp", "private/../tmp", false),
            ("/tmp", "/private/tmp/guest", false),
        ] {
            assert_eq!(system_alias(Path::new(link), Path::new(target)), expected);
        }
    }

    #[test]
    fn streamed_parts_skip_identical_output_and_reject_truncation() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("igata-stream-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let destination = root.join("src/part0.rs");
        let body = "a".repeat(65_537);
        for _ in 0..2 {
            let mut output = Output::new(&root).unwrap();
            let mut part = output.source_part().unwrap();
            part.push(&body[..17]).unwrap();
            part.push(&body[17..]).unwrap();
            let previous = fs::metadata(&destination).ok();
            output.put_source_part(&destination, part).unwrap();
            if let Some(previous) = previous {
                assert!(output.pending.is_empty());
                assert_eq!(
                    fs::metadata(&destination).unwrap().modified().unwrap(),
                    previous.modified().unwrap()
                );
            }
            assert!(output.files.contains(&PathBuf::from("src/part0.rs")));
            output.commit().unwrap();
        }
        let mut output = Output::new(&root).unwrap();
        let mut part = output.source_part().unwrap();
        part.push("replacement").unwrap();
        part.writer.flush().unwrap();
        part.writer.get_ref().set_len(0).unwrap();
        assert!(output.put_source_part(&destination, part).is_err());
        assert!(output.pending.is_empty());
        drop(output);
        assert_eq!(fs::read_to_string(destination).unwrap(), body);
        assert!(!root.join(".igata-writing").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nested_crates_and_publish_rollback() {
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("igata-stage-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let support = root.join("src/support/Cargo.toml");
        let part = root.join("src/part1/src/lib.rs");
        let mut stage = Output::new(&root).unwrap();
        stage.put(&support, b"original").unwrap();
        stage.put(&part, b"code").unwrap();
        // A verbatim Windows root normalizes parent components during
        // PathBuf::join. Construct the actual invalid spelling without that
        // normalization; test the production Component::ParentDir gate.
        let old_join = root.join("src/../unrelated");
        let old_join_has_parent = old_join
            .strip_prefix(&root)
            .unwrap()
            .components()
            .any(|c| c == Component::ParentDir);
        let mut raw = root.as_os_str().to_os_string();
        let sep = std::path::MAIN_SEPARATOR_STR;
        raw.push(sep);
        raw.push("src");
        raw.push(sep);
        raw.push("..");
        raw.push(sep);
        raw.push("unrelated");
        let invalid = PathBuf::from(raw);
        let raw_has_parent = invalid
            .strip_prefix(&root)
            .unwrap()
            .components()
            .any(|c| c == Component::ParentDir);
        #[cfg(windows)]
        let root_verbatim = matches!(
            root.components().next(),
            Some(Component::Prefix(p))
                if matches!(p.kind(), std::path::Prefix::Verbatim(_)
                    | std::path::Prefix::VerbatimDisk(_) | std::path::Prefix::VerbatimUNC(_, _))
        );
        #[cfg(not(windows))]
        let root_verbatim = false;
        println!(
            "IGATA_OUTPUT_PATH_SHAPE root_verbatim={root_verbatim} old_join_has_parent={old_join_has_parent} raw_has_parent={raw_has_parent}"
        );
        assert!(raw_has_parent);
        #[cfg(windows)]
        assert!(root_verbatim && !old_join_has_parent);
        #[cfg(not(windows))]
        assert!(old_join_has_parent);
        assert!(stage.put(&invalid, b"no").is_err());
        assert!(!root.join("unrelated").exists());
        stage.commit().unwrap();
        assert_eq!(fs::read(&part).unwrap(), b"code");
        let mut stage = Output::new(&root).unwrap();
        stage.put(&support, b"edited").unwrap();
        stage.put(&part, b"changed").unwrap();
        fs::remove_file(&stage.pending[1].staged).unwrap();
        assert!(stage.commit().is_err());
        assert_eq!(fs::read(&support).unwrap(), b"original");
        assert_eq!(fs::read(&part).unwrap(), b"code");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("src/support"), root.join("src/part2")).unwrap();
            let mut stage = Output::new(&root).unwrap();
            assert!(
                stage
                    .put(&root.join("src/part2/Cargo.toml"), b"invalid")
                    .is_err()
            );
        }
        fs::remove_dir_all(root).unwrap();
    }
}
