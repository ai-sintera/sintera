use std::ffi::CString;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sintera_domain::{ExecutionPolicy, hex};
use sintera_providers::CancellationToken;

use crate::ToolArtifact;
use crate::path::{GuardedRoot, PathAccess, PathKind, SafePath, open_at, validate_path};

pub(crate) fn read(
    root: &GuardedRoot,
    path: &SafePath,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<Value, &'static str> {
    let content = read_text(root, path, policy.limits.max_file_bytes, cancellation)?;
    Ok(json!({"path": path.text, "content": content, "truncated": false}))
}

fn read_text(
    root: &GuardedRoot,
    path: &SafePath,
    maximum: u64,
    cancellation: &CancellationToken,
) -> Result<String, &'static str> {
    if cancellation.is_cancelled() {
        return Err("cancelled");
    }
    let root_descriptor = root.open()?;
    let descriptor = open_at(&root_descriptor, &path.relative, libc::O_RDONLY, 0)?;
    let mut file = File::from(descriptor);
    let metadata = file.metadata().map_err(|_| "io_failed")?;
    if !metadata.is_file() {
        return Err("unsafe_filename");
    }
    if metadata.nlink() != 1 {
        return Err("hard_link");
    }
    if metadata.len() > maximum {
        return Err("output_limit_exceeded");
    }
    let mut bytes = Vec::with_capacity(metadata.len().min(8192) as usize);
    let mut buffer = [0_u8; 8192];
    loop {
        if cancellation.is_cancelled() {
            return Err("cancelled");
        }
        let read = file.read(&mut buffer).map_err(|_| "io_failed")?;
        if read == 0 {
            break;
        }
        if (bytes.len() + read) as u64 > maximum {
            return Err("output_limit_exceeded");
        }
        bytes.extend_from_slice(&buffer[..read]);
    }
    String::from_utf8(bytes).map_err(|_| "non_utf8_content")
}

pub(crate) fn write(
    root: &GuardedRoot,
    path: &SafePath,
    content: &str,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<(Value, Vec<ToolArtifact>), &'static str> {
    if content.len() as u64 > policy.limits.max_file_bytes {
        return Err("output_limit_exceeded");
    }
    if cancellation.is_cancelled() {
        return Err("cancelled");
    }
    let parent = open_parent(root, path, true)?;
    let name = path.relative.file_name().ok_or("unsafe_filename")?;
    let name_path = Path::new(name);
    let existing = match open_at(&parent, name_path, libc::O_PATH, 0) {
        Ok(descriptor) => {
            let metadata = File::from(descriptor).metadata().map_err(|_| "io_failed")?;
            if !metadata.is_file() {
                return Err("unsafe_filename");
            }
            if metadata.nlink() != 1 {
                return Err("hard_link");
            }
            Some(metadata)
        }
        Err("not_found") => None,
        Err(reason) => return Err(reason),
    };
    let sha256 = hex(&Sha256::digest(content.as_bytes()));
    let temporary_name = format!(
        ".sintera-write-{}-{}-{}.tmp",
        std::process::id(),
        sintera_domain::OffsetDateTime::now_utc().unix_timestamp_nanos(),
        &sha256[..16]
    );
    let temporary_path = Path::new(&temporary_name);
    let mut file = File::from(open_at(
        &parent,
        temporary_path,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL,
        0o600,
    )?);
    let result = (|| {
        if let Some(metadata) = &existing {
            file.set_permissions(fs::Permissions::from_mode(metadata.mode() & 0o777))
                .map_err(|_| "io_failed")?;
        }
        file.write_all(content.as_bytes())
            .map_err(|_| "io_failed")?;
        file.flush().map_err(|_| "io_failed")?;
        if cancellation.is_cancelled() {
            return Err("cancelled");
        }
        rename_at(
            &parent,
            temporary_path,
            name_path,
            if existing.is_some() {
                0
            } else {
                libc::RENAME_NOREPLACE
            },
        )
    })();
    if result.is_err() {
        let name = CString::new(temporary_name.as_bytes()).map_err(|_| "path_escape")?;
        // SAFETY: parent is a live directory and temporary_name is one owned normal component.
        unsafe { libc::unlinkat(parent.as_raw_fd(), name.as_ptr(), 0) };
    }
    result?;
    Ok((
        json!({"path": path.text, "bytes_written": content.len(), "written": true}),
        vec![ToolArtifact {
            path: path.text.clone(),
            sha256,
        }],
    ))
}

pub(crate) fn patch(
    root: &GuardedRoot,
    path: &SafePath,
    old_string: &str,
    new_string: &str,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
) -> Result<(Value, Vec<ToolArtifact>), &'static str> {
    let current = read_text(root, path, policy.limits.max_file_bytes, cancellation)?;
    let occurrences = current.match_indices(old_string).count();
    if occurrences != 1 {
        return Err("patch_mismatch");
    }
    let updated = current.replacen(old_string, new_string, 1);
    if updated.len() as u64 > policy.limits.max_file_bytes {
        return Err("output_limit_exceeded");
    }
    write(root, path, &updated, policy, cancellation)
}

pub(crate) fn list(
    root: &GuardedRoot,
    path: &SafePath,
    policy: &ExecutionPolicy,
    maximum: u64,
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<Value, &'static str> {
    let mut entries = directory_entries(root, path, policy, maximum, cancellation, deadline)?;
    entries.sort_by(|left, right| left.0.text.cmp(&right.0.text));
    let truncated = entries.len() as u64 > maximum;
    entries.truncate(maximum as usize);
    let entries = entries
        .into_iter()
        .map(|(path, directory)| {
            json!({"path": path.text, "kind": if directory { "directory" } else { "file" }})
        })
        .collect::<Vec<_>>();
    Ok(json!({"path": path.text, "entries": entries, "truncated": truncated}))
}

pub(crate) fn search(
    root: &GuardedRoot,
    path: &SafePath,
    pattern: &str,
    maximum: u64,
    policy: &ExecutionPolicy,
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<Value, &'static str> {
    let mut pending = vec![(path.clone(), path_is_directory(root, path)?)];
    let mut matches = Vec::new();
    let mut visited = 0_u64;
    let mut truncated = false;
    while let Some((current, directory)) = pending.pop() {
        if cancellation.is_cancelled() {
            return Err("cancelled");
        }
        if Instant::now() >= deadline {
            return Err("timeout");
        }
        visited += 1;
        if visited > 4096 {
            return Err("output_limit_exceeded");
        }
        if directory {
            let entries = directory_entries(root, &current, policy, 4096, cancellation, deadline)?;
            pending.extend(entries);
            continue;
        }
        let content = match read_text(root, &current, policy.limits.max_file_bytes, cancellation) {
            Ok(content) => content,
            Err("non_utf8_content") => continue,
            Err(reason) => return Err(reason),
        };
        for (line_index, line) in content.lines().enumerate() {
            if let Some(column) = line.find(pattern) {
                if matches.len() as u64 == maximum {
                    truncated = true;
                    break;
                }
                let text = line.chars().take(256).collect::<String>();
                matches.push(json!({
                    "path": current.text,
                    "line": line_index + 1,
                    "column": column + 1,
                    "text": text,
                }));
            }
        }
        if truncated {
            break;
        }
    }
    Ok(json!({"path": path.text, "pattern": pattern, "matches": matches, "truncated": truncated}))
}

fn path_is_directory(root: &GuardedRoot, path: &SafePath) -> Result<bool, &'static str> {
    if path.is_root {
        return Ok(true);
    }
    let descriptor = root.open()?;
    let file = File::from(open_at(&descriptor, &path.relative, libc::O_RDONLY, 0)?);
    let metadata = file.metadata().map_err(|_| "io_failed")?;
    Ok(metadata.is_dir())
}

fn directory_entries(
    root: &GuardedRoot,
    path: &SafePath,
    policy: &ExecutionPolicy,
    maximum: u64,
    cancellation: &CancellationToken,
    deadline: Instant,
) -> Result<Vec<(SafePath, bool)>, &'static str> {
    let root_descriptor = root.open()?;
    let directory = if path.is_root {
        root_descriptor.try_clone().map_err(|_| "io_failed")?
    } else {
        open_at(
            &root_descriptor,
            &path.relative,
            libc::O_RDONLY | libc::O_DIRECTORY,
            0,
        )?
    };
    let descriptor_path = PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()));
    let entries = fs::read_dir(descriptor_path).map_err(|_| "io_failed")?;
    let mut output = Vec::new();
    let mut visited = 0_u64;
    for entry in entries {
        if cancellation.is_cancelled() {
            return Err("cancelled");
        }
        if Instant::now() >= deadline {
            return Err("timeout");
        }
        visited += 1;
        if visited > 4096 {
            return Err("output_limit_exceeded");
        }
        let entry = entry.map_err(|_| "io_failed")?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "unsafe_filename")?;
        let child_text = if path.is_root {
            name
        } else {
            format!("{}/{name}", path.text)
        };
        let child = match validate_path(
            &child_text,
            policy,
            PathAccess::Read,
            PathKind::FileOrDirectory,
        ) {
            Ok(child) => child,
            Err(_) => continue,
        };
        let file_type = entry.file_type().map_err(|_| "io_failed")?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() || file_type.is_file() {
            output.push((child, file_type.is_dir()));
            if output.len() as u64 > maximum {
                break;
            }
        }
    }
    Ok(output)
}

fn rename_at(
    directory: &std::os::fd::OwnedFd,
    source: &Path,
    destination: &Path,
    flags: u32,
) -> Result<(), &'static str> {
    let source = CString::new(source.as_os_str().as_bytes()).map_err(|_| "path_escape")?;
    let destination =
        CString::new(destination.as_os_str().as_bytes()).map_err(|_| "path_escape")?;
    // SAFETY: both names are live C strings and directory is a live parent descriptor.
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            directory.as_raw_fd(),
            source.as_ptr(),
            directory.as_raw_fd(),
            destination.as_ptr(),
            flags,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(crate::path::io_reason(std::io::Error::last_os_error()))
    }
}

fn open_parent(
    root: &GuardedRoot,
    path: &SafePath,
    create: bool,
) -> Result<std::os::fd::OwnedFd, &'static str> {
    let mut current = root.open()?;
    let Some(parent) = path.relative.parent() else {
        return Ok(current);
    };
    for component in parent.components() {
        let std::path::Component::Normal(name) = component else {
            return Err("path_escape");
        };
        match open_at(
            &current,
            Path::new(name),
            libc::O_RDONLY | libc::O_DIRECTORY,
            0,
        ) {
            Ok(next) => current = next,
            Err("not_found") if create => {
                let c_name = CString::new(name.as_bytes()).map_err(|_| "path_escape")?;
                // SAFETY: current is a live directory descriptor and name is a bounded normal component.
                let result = unsafe { libc::mkdirat(current.as_raw_fd(), c_name.as_ptr(), 0o700) };
                if result != 0 {
                    let error = std::io::Error::last_os_error();
                    if error.raw_os_error() != Some(libc::EEXIST) {
                        return Err(crate::path::io_reason(error));
                    }
                }
                current = open_at(
                    &current,
                    Path::new(name),
                    libc::O_RDONLY | libc::O_DIRECTORY,
                    0,
                )?;
            }
            Err(reason) => return Err(reason),
        }
    }
    Ok(current)
}

pub(crate) fn ensure_directory(root: &GuardedRoot, path: &SafePath) -> Result<(), &'static str> {
    if path.is_root {
        return root.check();
    }
    let descriptor = open_parent(root, path, true)?;
    let name = path.relative.file_name().ok_or("unsafe_filename")?;
    match open_at(
        &descriptor,
        Path::new(name),
        libc::O_RDONLY | libc::O_DIRECTORY,
        0,
    ) {
        Ok(_) => Ok(()),
        Err("not_found") => {
            let c_name = CString::new(name.as_bytes()).map_err(|_| "path_escape")?;
            // SAFETY: descriptor is a live parent directory and name is a normal component.
            let result = unsafe { libc::mkdirat(descriptor.as_raw_fd(), c_name.as_ptr(), 0o700) };
            if result == 0 {
                Ok(())
            } else if std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST) {
                open_at(
                    &descriptor,
                    Path::new(name),
                    libc::O_RDONLY | libc::O_DIRECTORY,
                    0,
                )
                .map(|_| ())
            } else {
                Err("io_failed")
            }
        }
        Err(reason) => Err(reason),
    }
}
