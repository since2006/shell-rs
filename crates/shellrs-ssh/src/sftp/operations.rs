//! One-shot remote file operations: delete, rename, move, create, link,
//! change permissions and owners. Trees are walked with an explicit stack and symbolic links
//! are never followed.

use super::{EntryKind, FileMetadata, RemoteOperation, RemotePath, SftpError, client::RemoteFs};
use anyhow::{Result, bail};

pub(crate) async fn run<F: RemoteFs>(fs: &F, operation: &RemoteOperation) -> Result<()> {
    match operation {
        RemoteOperation::Delete { paths } => {
            for path in paths {
                delete_tree(fs, path).await?;
            }
            Ok(())
        }
        RemoteOperation::Rename { from, to } => {
            if fs.metadata(to).await?.is_some() {
                bail!(SftpError::Exists {
                    name: to.file_name().into()
                });
            }
            fs.rename(from, to).await
        }
        RemoteOperation::CreateDirectory { path } => {
            if fs.metadata(path).await?.is_some() {
                bail!(SftpError::Exists {
                    name: path.file_name().into()
                });
            }
            fs.mkdir(path).await
        }
        RemoteOperation::CreateDirectories { path } => {
            let mut missing = Vec::new();
            let mut current = path.clone();
            loop {
                match fs.stat(&current).await? {
                    Some(metadata) if metadata.kind() == EntryKind::Directory => break,
                    Some(_) => bail!(SftpError::NotAFolder {
                        path: current.to_string()
                    }),
                    None if current.is_root() => break,
                    None => {
                        let parent = current.parent();
                        missing.push(current);
                        current = parent;
                    }
                }
            }
            for directory in missing.iter().rev() {
                fs.mkdir(directory).await?;
            }
            Ok(())
        }
        RemoteOperation::CreateFile { path } => {
            let handle = fs.open(path, true).await?;
            fs.close(&handle).await
        }
        RemoteOperation::CreateSymlink { path, target } => {
            if fs.metadata(path).await?.is_some() {
                bail!(SftpError::Exists {
                    name: path.file_name().into()
                });
            }
            fs.symlink(target, path).await
        }
        RemoteOperation::Move { paths, into } => {
            match fs.stat(into).await? {
                Some(metadata) if metadata.kind() == EntryKind::Directory => {}
                Some(_) => bail!(SftpError::NotAFolder {
                    path: into.to_string()
                }),
                None => bail!(SftpError::RemoteFolderMissing {
                    path: into.to_string()
                }),
            }
            for path in paths {
                let to = into.join(path.file_name())?;
                if fs.metadata(&to).await?.is_some() {
                    bail!(SftpError::Exists {
                        name: to.file_name().into()
                    });
                }
                fs.rename(path, &to).await?;
            }
            Ok(())
        }
        RemoteOperation::SetProperties {
            paths,
            edit,
            owner,
            recursive,
            add_x_to_dirs,
        } => {
            // Parents first, so a change that grants access lets the walk in.
            // A child's mode and ids come with its listing; only the items
            // chosen are looked up.
            let mut stack: Vec<(RemotePath, Option<Listed>)> = paths
                .iter()
                .rev()
                .map(|path| (path.clone(), None))
                .collect();
            while let Some((path, listed)) = stack.pop() {
                let (metadata, ids) = match listed {
                    Some(listed) => listed,
                    None => {
                        let Some(metadata) = fs.metadata(&path).await? else {
                            continue;
                        };
                        let ids = if owner.is_empty() {
                            None
                        } else {
                            fs.ids(&path).await?
                        };
                        (metadata, ids)
                    }
                };
                if metadata.kind() == EntryKind::Symlink {
                    continue;
                }
                let is_dir = metadata.kind() == EntryKind::Directory;
                let mode = metadata
                    .permissions()
                    .map(|mode| (mode, edit.apply(mode, is_dir, *add_x_to_dirs)))
                    .filter(|(mode, next)| next != mode)
                    .map(|(_, next)| next & 0o7777);
                let ids = owner.apply(ids);
                if mode.is_some() || ids.is_some() {
                    fs.set_properties(&path, mode, ids).await?;
                }
                if *recursive && is_dir {
                    let mut children = fs.read_dir(&path).await?;
                    children.sort_by(|a, b| b.name().cmp(a.name()));
                    for child in children {
                        let listed = (child.metadata().clone(), child.ids());
                        stack.push((path.join(child.name())?, Some(listed)));
                    }
                }
            }
            Ok(())
        }
    }
}

/// An item's metadata and `(uid, gid)` as its directory's listing gave them.
type Listed = (FileMetadata, Option<(u32, u32)>);

/// Delete a path and, for a directory, everything under it: children before
/// their directory. A link is removed as a link.
pub(super) async fn delete_tree<F: RemoteFs>(fs: &F, root: &RemotePath) -> Result<()> {
    let mut stack = vec![(root.clone(), false)];
    while let Some((path, emptied)) = stack.pop() {
        if emptied {
            fs.rmdir(&path).await?;
            continue;
        }
        match fs.metadata(&path).await? {
            None => {}
            Some(metadata) if metadata.kind() == EntryKind::Directory => {
                stack.push((path.clone(), true));
                for child in fs.read_dir(&path).await? {
                    stack.push((path.join(child.name())?, false));
                }
            }
            Some(_) => fs.remove(&path).await?,
        }
    }
    Ok(())
}
