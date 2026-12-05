use anyhow::{bail, Context, Result};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

#[derive(Debug)]
pub(crate) struct LocalizedFileError(pub &'static str);
impl std::fmt::Display for LocalizedFileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(crate::i18n::text(self.0))
    }
}
impl std::error::Error for LocalizedFileError {}

pub fn reduced_paths(paths: &[String], remote: bool) -> Vec<String> {
    let mut paths = paths.to_vec();
    paths.sort();
    paths.dedup();
    paths
        .iter()
        .filter(|path| {
            !paths.iter().any(|parent| {
                parent != *path
                    && if remote {
                        path.strip_prefix(parent.trim_end_matches('/'))
                            .is_some_and(|tail| tail.starts_with('/'))
                    } else {
                        Path::new(path).starts_with(Path::new(parent))
                    }
            })
        })
        .cloned()
        .collect()
}
pub fn archive_name(name: &str) -> Result<String> {
    let name = name.trim();
    crate::files::remote_child("/", name)?;
    Ok(if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        name.to_owned()
    } else {
        format!("{name}.tar.gz")
    })
}
pub fn copy_local(source: &Path, destination: &Path, overwrite: bool) -> Result<()> {
    copy_local_cancellable(
        source,
        destination,
        overwrite,
        true,
        &AtomicBool::new(false),
    )
}
pub(crate) fn write_backup(
    destination: &Path,
    copy: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    let parent = destination
        .parent()
        .context(LocalizedFileError("msg.19d11a1a74494250"))?;
    let home = parent.parent().context(LocalizedFileError("msg.19d11a1a74494250"))?
        .canonicalize()?;
    let parent = home.join("backups");
    let name = destination.file_name().context(LocalizedFileError("msg.19d11a1a74494250"))?;
    let destination = parent.join(name);
    let home = &home;
    let _home_guard = guard_destination(home)?;
    match fs::create_dir(&parent) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    let _backup_guard = guard_destination(&parent)?;
    let staging = tempfile::Builder::new().prefix(".qz-backup-").tempdir_in(&parent)?;
    let staged = staging.path().join("data");
    copy(&staged)?;
    publish_backup(&staged, &destination)
}

#[cfg(windows)]
fn publish_backup(staged: &Path, destination: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileW;
    let wide = |path: &Path| path.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
    if unsafe { MoveFileW(wide(staged).as_ptr(), wide(destination).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn publish_backup(staged: &Path, destination: &Path) -> Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let staged = CString::new(staged.as_os_str().as_bytes())?;
    let destination = CString::new(destination.as_os_str().as_bytes())?;
    if unsafe { libc::renameat2(libc::AT_FDCWD, staged.as_ptr(), libc::AT_FDCWD, destination.as_ptr(), libc::RENAME_NOREPLACE) } != 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn publish_backup(staged: &Path, destination: &Path) -> Result<()> {
    if staged.is_dir() {
        fs::create_dir(destination)?;
        copy_local(staged, destination, false)
    } else {
        fs::hard_link(staged, destination)?;
        Ok(())
    }
}

pub fn copy_local_cancellable(
    source: &Path,
    destination: &Path,
    overwrite: bool,
    preserve_time: bool,
    cancel: &AtomicBool,
) -> Result<()> {
    copy_local_with_progress(source, destination, overwrite, preserve_time, cancel, None)
}

#[derive(Default)]
pub(crate) struct CopyProgress {
    done: AtomicU64,
    total: AtomicU64,
    file_done: AtomicU64,
    file_total: AtomicU64,
}

impl CopyProgress {
    pub(crate) fn amounts(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }
    pub(crate) fn file_amounts(&self) -> (u64, u64) {
        (
            self.file_done.load(Ordering::Relaxed),
            self.file_total.load(Ordering::Relaxed),
        )
    }
}

pub(crate) fn local_copy_size(path: &Path, cancelled: &impl Fn() -> bool, depth: usize) -> Result<u64> {
    if cancelled() {
        bail!(LocalizedFileError("msg.3ec9783cba7c1d4b"));
    }
    if depth >= 128 {
        bail!(LocalizedFileError("msg.20a70e3706fd52aa"));
    }
    let metadata = fs::symlink_metadata(path)?;
    if crate::sftp::local_link(&metadata) {
        bail!(crate::tr_format!("msg.a464d23b49e3d1ab", path.display()));
    }
    if metadata.is_file() {
        return Ok(metadata.len());
    }
    if !metadata.is_dir() {
        bail!(LocalizedFileError("msg.d9a68856153e815b"));
    }
    let mut total = 0u64;
    for entry in fs::read_dir(path)? {
        total = total.saturating_add(local_copy_size(&entry?.path(), cancelled, depth + 1)?);
    }
    Ok(total)
}

pub(crate) fn copy_local_with_progress(
    source: &Path,
    destination: &Path,
    overwrite: bool,
    preserve_time: bool,
    cancel: &AtomicBool,
    progress: Option<&CopyProgress>,
) -> Result<()> {
    if source == destination {
        bail!(LocalizedFileError("msg.50675c6dc6af8d45"));
    }
    if crate::sftp::local_link(&fs::symlink_metadata(source)?) {
        bail!(LocalizedFileError("msg.af6f902e0515b407"));
    }
    let source = source.canonicalize()?;
    if destination.exists() && destination.canonicalize()? == source {
        bail!(LocalizedFileError("msg.50675c6dc6af8d45"));
    }
    let parent = destination
        .parent()
        .context(LocalizedFileError("msg.19d11a1a74494250"))?
        .canonicalize()?;
    if parent.starts_with(&source) {
        bail!(LocalizedFileError("msg.a4158a9a7f9da8fc"));
    }
    let _guards = guard_destination(
        destination
            .parent()
            .context(LocalizedFileError("msg.19d11a1a74494250"))?,
    )?;
    if let Some(progress) = progress {
        let total = local_copy_size(&source, &|| cancel.load(Ordering::Relaxed), 0)?;
        progress.total.store(total, Ordering::Relaxed);
    }
    copy_inner(&source, destination, overwrite, preserve_time, cancel, progress, 0)
}
fn copy_inner(
    source: &Path,
    destination: &Path,
    overwrite: bool,
    preserve_time: bool,
    cancel: &AtomicBool,
    progress: Option<&CopyProgress>,
    depth: usize,
) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        bail!(LocalizedFileError("msg.3ec9783cba7c1d4b"));
    }
    reject_link(destination)?;
    if depth >= 128 {
        bail!(LocalizedFileError("msg.20a70e3706fd52aa"));
    }
    let metadata = fs::symlink_metadata(source)?;
    if crate::sftp::local_link(&metadata) {
        bail!(crate::tr_format!("msg.a464d23b49e3d1ab", source.display()));
    }
    if metadata.is_dir() {
        if destination.exists() {
            if !destination.is_dir() {
                bail!(LocalizedFileError("msg.b4be0c8928aa4f2f"));
            }
        } else {
            fs::create_dir(destination)?;
        }
        let _guard = guard_destination(destination)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!(LocalizedFileError("msg.d729ae2a568cc47b")))?;
            copy_inner(
                &entry.path(),
                &crate::files::local_child(destination, &name)?,
                overwrite,
                preserve_time,
                cancel,
                progress,
                depth + 1,
            )?;
        }
    } else if metadata.is_file() {
        let parent = destination
            .parent()
            .context(LocalizedFileError("msg.19d11a1a74494250"))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        let mut input = fs::File::open(source)?;
        if let Some(progress) = progress {
            progress.file_done.store(0, Ordering::Relaxed);
            progress.file_total.store(metadata.len(), Ordering::Relaxed);
        }
        let mut buffer = [0u8; 65536];
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!(LocalizedFileError("msg.3ec9783cba7c1d4b"));
            }
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            temporary.write_all(&buffer[..n])?;
            if let Some(progress) = progress {
                progress.done.fetch_add(n as u64, Ordering::Relaxed);
                progress.file_done.fetch_add(n as u64, Ordering::Relaxed);
            }
        }
        if preserve_time {
            filetime::set_file_handle_times(
                temporary.as_file(),
                Some(filetime::FileTime::from_last_access_time(&metadata)),
                Some(filetime::FileTime::from_last_modification_time(&metadata)),
            )?;
        }
        temporary.as_file().sync_all()?;
        if cancel.load(Ordering::Relaxed) {
            bail!(LocalizedFileError("msg.3ec9783cba7c1d4b"));
        }
        reject_link(destination)?;
        if overwrite {
            temporary
                .persist(destination)
                .map_err(|error| error.error)?;
        } else {
            temporary
                .persist_noclobber(destination)
                .map_err(|error| error.error)?;
        }
    } else {
        bail!(LocalizedFileError("msg.d9a68856153e815b"));
    }
    if metadata.is_dir() && preserve_time {
        filetime::set_file_times(
            destination,
            filetime::FileTime::from_last_access_time(&metadata),
            filetime::FileTime::from_last_modification_time(&metadata),
        )?;
    }
    Ok(())
}
fn reject_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if crate::sftp::local_link(&meta) => {
            bail!(crate::tr_format!("msg.02c99a8b76f9b39b", path.display()))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub(crate) fn guard_destination(path: &Path) -> Result<Vec<fs::File>> {
    let mut guards = Vec::new();
    let ancestors: Vec<_> = path.ancestors().collect();
    for ancestor in ancestors.into_iter().rev() {
        reject_link(ancestor)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            let handle = fs::OpenOptions::new()
                .read(true)
                .share_mode(3)
                .custom_flags(0x02000000 | 0x00200000)
                .open(ancestor)?;
            if crate::sftp::local_link(&handle.metadata()?) {
                bail!(LocalizedFileError("msg.8d4377bd56c697fd"));
            }
            guards.push(handle);
        }
    }
    Ok(guards)
}
pub fn remove_local(path: &Path) -> Result<()> {
    if !path.is_absolute() || path.parent().is_none() {
        bail!(LocalizedFileError("msg.64f23bb721a1b2b4"));
    }
    let metadata = fs::symlink_metadata(path)?;
    if crate::sftp::local_link(&metadata) {
        fs::remove_file(path)?;
    } else if metadata.is_dir() {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}
pub fn compress_local(paths: &[String], destination: &Path) -> Result<()> {
    let paths = reduced_paths(paths, false);
    let parent = destination
        .parent()
        .context(LocalizedFileError("msg.1b51dacd1778e7bb"))?;
    let temporary = tempfile::NamedTempFile::new_in(parent)?;
    let mut base = Path::new(
        paths
            .first()
            .context(LocalizedFileError("msg.0783f5c587a12b5b"))?,
    )
    .parent()
    .context(LocalizedFileError("msg.a9cd1c1c8870bd6f"))?
    .to_path_buf();
    while paths.iter().any(|path| !Path::new(path).starts_with(&base)) {
        base = base
            .parent()
            .context(LocalizedFileError("msg.55e23cf602f3b2c5"))?
            .to_path_buf();
    }
    let mut command = Command::new("tar");
    command
        .arg("-czf")
        .arg(temporary.path())
        .arg("-C")
        .arg(&base)
        .arg("--");
    for path in &paths {
        command.arg(Path::new(path).strip_prefix(&base)?);
    }
    let output = command.output()?;
    if !output.status.success() {
        bail!(crate::tr_format!(
            "msg.bbe5e2ea50ed3dfe",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    temporary
        .persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}
pub fn extract_local(path: &Path) -> Result<()> {
    let mut name = path.as_os_str().to_os_string();
    name.push(".extracted");
    let destination = PathBuf::from(name);
    fs::create_dir(&destination)?;
    let output = Command::new("tar")
        .arg("-xkf")
        .arg(path)
        .arg("-C")
        .arg(&destination)
        .output()?;
    if !output.status.success() {
        bail!(crate::tr_format!(
            "msg.bbe5e2ea50ed3dfe",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    Ok(())
}
pub(crate) fn search_names(
    root: &str,
    query: &str,
    cancelled: impl Fn() -> bool,
    mut list: impl FnMut(&str) -> Result<Vec<crate::sftp::Entry>>,
) -> Result<(Vec<crate::sftp::Entry>, Vec<String>)> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        bail!(LocalizedFileError("msg.eaeb08a8b80d46df"));
    }
    let mut pending = vec![(root.to_owned(), 0usize)];
    let mut visited = std::collections::HashSet::new();
    let mut found = Vec::new();
    let mut warnings = Vec::new();
    let mut scanned = 0usize;
    while let Some((directory, depth)) = pending.pop() {
        if cancelled() {
            bail!(LocalizedFileError("msg.c1a883622f70b797"));
        }
        if !visited.insert(directory.clone()) {
            continue;
        }
        if depth > 128 {
            if warnings.len() < 100 {
                warnings.push(crate::tr_format!(
                    "msg.9688f02acfe6a55a",
                    directory = directory
                ));
            }
            continue;
        }
        let entries = match list(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                if warnings.len() < 100 {
                    warnings.push(format!("{directory}: {error}"));
                }
                continue;
            }
        };
        for entry in entries {
            if cancelled() {
                bail!(LocalizedFileError("msg.c1a883622f70b797"));
            }
            scanned += 1;
            if scanned > 1_000_000 || found.len() >= 20_000 {
                warnings.push(crate::i18n::text("msg.0741a1290969f2af").into());
                pending.clear();
                break;
            }
            if entry.name.to_lowercase().contains(&query) {
                found.push(entry.clone());
            }
            if entry.directory {
                pending.push((entry.path, depth + 1));
            }
        }
    }
    found.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    Ok((found, warnings))
}
pub(crate) fn search_local(
    root: &str,
    query: &str,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(Vec<crate::sftp::Entry>, Vec<String>)> {
    search_names(
        root,
        query,
        || cancel.load(std::sync::atomic::Ordering::Relaxed),
        |directory| {
            std::fs::read_dir(directory)?
                .map(|item| {
                    let item = item?;
                    let stat = std::fs::symlink_metadata(item.path())?;
                    let link = crate::sftp::local_link(&stat);
                    Ok(crate::sftp::Entry {
                        path: item.path().to_string_lossy().into_owned(),
                        name: item.file_name().to_string_lossy().into_owned(),
                        directory: !link && stat.is_dir(),
                        regular: !link && stat.is_file(),
                        size: Some(stat.len()),
                        mode: None,
                        modified: None,
                    })
                })
                .collect()
        },
    )
}




pub(crate) fn verify_same_tree(source: &Path, staged: &Path, cancel: &AtomicBool) -> Result<()> {
    use std::io::Read;
    if cancel.load(Ordering::Relaxed) {
        bail!(LocalizedFileError("msg.37f35410635b4fad"));
    }
    let metadata = std::fs::symlink_metadata(source)?;
    
    if crate::sftp::local_link(&metadata) {
        bail!(LocalizedFileError("msg.68827dfe8d538a9c"));
    }
    if metadata.is_dir() {
        let mut source_names = std::fs::read_dir(source)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<std::io::Result<Vec<_>>>()?;
        let mut staged_names = std::fs::read_dir(staged)?
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect::<std::io::Result<Vec<_>>>()?;
        source_names.sort();
        staged_names.sort();
        if source_names != staged_names {
            bail!(LocalizedFileError("msg.325f8411acbf5079"));
        }
        for name in source_names {
            verify_same_tree(&source.join(&name), &staged.join(&name), cancel)?;
        }
    } else {
        if !metadata.is_file() || metadata.len() != std::fs::metadata(staged)?.len() {
            bail!(LocalizedFileError("msg.325f8411acbf5079"));
        }
        let mut left = std::fs::File::open(source)?;
        let mut right = std::fs::File::open(staged)?;
        let mut a = [0u8; 65536];
        let mut b = [0u8; 65536];
        let expected = metadata.len();
        let mut compared = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                bail!(LocalizedFileError("msg.37f35410635b4fad"));
            }
            let n = left.read(&mut a)?;
            right.read_exact(&mut b[..n])?;
            if a[..n] != b[..n] {
                bail!(LocalizedFileError("msg.325f8411acbf5079"));
            }
            if n == 0 {
                break;
            }
            compared += n as u64;
        }
        if compared != expected
            || left.metadata()?.len() != expected
            || right.metadata()?.len() != expected
            || right.read(&mut b[..1])? != 0
        {
            bail!(LocalizedFileError("msg.325f8411acbf5079"));
        }
    }
    Ok(())
}

#[cfg(windows)]
pub(crate) fn remove_verified_local(
    source: &Path,
    staged: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, FILE_DISPOSITION_INFO,
    };
    fn collect(
        source: &Path,
        staged: &Path,
        cancel: &AtomicBool,
        nodes: &mut Vec<fs::File>,
    ) -> Result<()> {
        if cancel.load(Ordering::Relaxed) {
            bail!(LocalizedFileError("msg.37f35410635b4fad"));
        }
        let metadata = fs::symlink_metadata(source)?;
        if crate::sftp::local_link(&metadata) {
            bail!(LocalizedFileError("msg.68827dfe8d538a9c"));
        }
        let mut options = fs::OpenOptions::new();
        options
            .read(true)
            .access_mode(0x80000000 | 0x00010000)
            .share_mode(if metadata.is_dir() { 3 } else { 1 })
            .custom_flags(0x02000000 | 0x00200000);
        let mut handle = options.open(source)?;
        let pinned = handle.metadata()?;
        if crate::sftp::local_link(&pinned) || pinned.is_dir() != metadata.is_dir() {
            bail!(LocalizedFileError("msg.325f8411acbf5079"));
        }
        if pinned.is_dir() {
            let names = |path: &Path| -> Result<Vec<std::ffi::OsString>> {
                let mut names = fs::read_dir(path)?
                    .map(|e| e.map(|e| e.file_name()))
                    .collect::<io::Result<Vec<_>>>()?;
                names.sort();
                Ok(names)
            };
            let expected = names(staged)?;
            if names(source)? != expected {
                bail!(LocalizedFileError("msg.325f8411acbf5079"));
            }
            for name in &expected {
                collect(&source.join(name), &staged.join(name), cancel, nodes)?;
            }
            if names(source)? != expected {
                bail!(LocalizedFileError("msg.325f8411acbf5079"));
            }
        } else {
            let mut expected = fs::File::open(staged)?;
            let length = expected.metadata()?.len();
            if !pinned.is_file() || pinned.len() != length {
                bail!(LocalizedFileError("msg.325f8411acbf5079"));
            }
            let mut a = [0u8; 65536];
            let mut b = [0u8; 65536];
            let mut count = 0u64;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    bail!(LocalizedFileError("msg.37f35410635b4fad"));
                }
                let n = handle.read(&mut a)?;
                if n == 0 {
                    break;
                }
                expected.read_exact(&mut b[..n])?;
                if a[..n] != b[..n] {
                    bail!(LocalizedFileError("msg.325f8411acbf5079"));
                }
                count += n as u64;
            }
            if count != length || expected.read(&mut b[..1])? != 0 {
                bail!(LocalizedFileError("msg.325f8411acbf5079"));
            }
        }
        nodes.push(handle);
        Ok(())
    }
    let mut nodes = Vec::new();
    collect(source, staged, cancel, &mut nodes)?;
    
    if cancel.load(Ordering::Relaxed) {
        bail!(LocalizedFileError("msg.37f35410635b4fad"));
    }
    for handle in nodes {
        let disposition = FILE_DISPOSITION_INFO { DeleteFile: 1 };
        if unsafe {
            SetFileInformationByHandle(
                handle.as_raw_handle() as _,
                FileDispositionInfo,
                &disposition as *const _ as _,
                std::mem::size_of_val(&disposition) as u32,
            )
        } == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        drop(handle);
    }
    Ok(())
}



#[cfg(not(windows))]
pub(crate) fn remove_verified_local(
    source: &Path,
    staged: &Path,
    cancel: &AtomicBool,
) -> Result<()> {
    verify_same_tree(source, staged, cancel)?;
    bail!(LocalizedFileError("msg.325f8411acbf5079"))
}
