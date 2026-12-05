use std::ffi::CStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Component, Path};

use rustix::fs::{
    AtFlags, CWD, FileType, FlockOperation, Gid, Mode, OFlags, RawMode, RenameFlags, Uid, fchmod,
    fchown, flistxattr, flistxattr_query, flock, fstat, fsync, mkdirat, openat, renameat,
    renameat_with, statat, unlinkat,
};
use std::os::fd::AsFd;

const IGNORED_XATTRS: &[&str] = &["com.apple.provenance"];

pub const SELINUX_LABEL: &str = "security.selinux";

fn missing_attribute(e: rustix::io::Errno) -> bool {
    #[cfg(target_os = "linux")]
    let missing = rustix::io::Errno::NODATA;
    #[cfg(not(target_os = "linux"))]
    let missing = rustix::io::Errno::NOATTR;
    e == missing || e == rustix::io::Errno::NOTSUP || e == rustix::io::Errno::OPNOTSUPP
}

pub fn read_label<Fd: AsFd>(fd: Fd, label: &str) -> io::Result<Option<Vec<u8>>> {
    let size = match rustix::fs::fgetxattr_query(&fd, label) {
        Ok(n) => n,
        Err(e) if missing_attribute(e) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut buf = vec![0u8; size.saturating_add(64)];
    match rustix::fs::fgetxattr(&fd, label, &mut buf[..]) {
        Ok(n) => {
            buf.truncate(n);
            Ok(Some(buf))
        }
        Err(e) if missing_attribute(e) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn carry_label(file: &File, label: &str, value: &[u8]) -> io::Result<()> {
    rustix::fs::fsetxattr(file, label, value, rustix::fs::XattrFlags::empty())
        .map_err(|e| io::Error::other(format!("could not set the {label} label: {e}")))?;
    if read_label(file, label)?.as_deref() != Some(value) {
        return Err(io::Error::other(format!(
            "the staged file does not carry the original {label} label"
        )));
    }
    file.sync_all()
}

pub fn xattr_names<Fd: AsFd>(fd: Fd) -> io::Result<Vec<String>> {
    let size = match flistxattr_query(&fd) {
        Ok(n) => n,
        Err(e) if e == rustix::io::Errno::NOTSUP || e == rustix::io::Errno::OPNOTSUPP => {
            return Ok(Vec::new());
        }
        Err(e) => return Err(e.into()),
    };
    if size == 0 {
        return Ok(Vec::new());
    }
    let mut buf = vec![0u8; size.saturating_add(256)];
    let n = flistxattr(&fd, &mut buf[..])?;
    Ok(buf[..n]
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect())
}

#[cfg(target_os = "macos")]
mod mac_acl {
    use std::ffi::{c_int, c_void};
    use std::os::fd::{AsFd, AsRawFd};

    type Acl = *mut c_void;
    type AclEntry = *mut c_void;

    const ACL_TYPE_EXTENDED: c_int = 0x0000_0100;
    const ACL_FIRST_ENTRY: c_int = 0;

    unsafe extern "C" {
        fn acl_get_fd_np(fd: c_int, kind: c_int) -> Acl;
        fn acl_get_entry(acl: Acl, entry_id: c_int, entry: *mut AclEntry) -> c_int;
        fn acl_free(object: *mut c_void) -> c_int;
    }

    const EINVAL: i32 = 22;

    pub fn has_extended_acl<Fd: AsFd>(fd: Fd) -> std::io::Result<bool> {
        let raw = fd.as_fd().as_raw_fd();
        unsafe {
            let acl = acl_get_fd_np(raw, ACL_TYPE_EXTENDED);
            if acl.is_null() {
                let err = std::io::Error::last_os_error();
                return if err.kind() == std::io::ErrorKind::NotFound {
                    Ok(false)
                } else {
                    Err(err)
                };
            }
            let mut entry: AclEntry = std::ptr::null_mut();
            let result = acl_get_entry(acl, ACL_FIRST_ENTRY, &mut entry);
            let err = std::io::Error::last_os_error();
            acl_free(acl);
            match result {
                0 => Ok(true),
                _ if err.raw_os_error() == Some(EINVAL) => Ok(false),
                _ => Err(err),
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn has_acl<Fd: AsFd>(fd: Fd) -> io::Result<bool> {
    mac_acl::has_extended_acl(fd)
}

#[cfg(not(target_os = "macos"))]
fn has_acl<Fd: AsFd>(fd: Fd) -> io::Result<bool> {
    Ok(xattr_names(&fd)?
        .iter()
        .any(|n| n == "system.posix_acl_access"))
}

fn security_problem<Fd: AsFd>(fd: Fd, special: bool, label: &str) -> io::Result<Option<String>> {
    if special {
        return Ok(Some("has a setuid, setgid or sticky bit".into()));
    }
    if has_acl(&fd)? {
        return Ok(Some("has an access control list".into()));
    }
    let names: Vec<String> = xattr_names(&fd)?
        .into_iter()
        .filter(|n| !IGNORED_XATTRS.contains(&n.as_str()) && n != label)
        .collect();
    if !names.is_empty() {
        return Ok(Some(format!(
            "has extended attributes ({})",
            names.join(", ")
        )));
    }
    Ok(None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Perms {
    pub mode: RawMode,
    pub uid: u32,
    pub gid: u32,
}

impl Perms {
    pub fn mode_octal(&self) -> String {
        format!("{:o}", self.mode)
    }

    pub fn from_parts(mode: &str, uid: u32, gid: u32) -> Option<Perms> {
        let mode = RawMode::from_str_radix(mode, 8).ok()?;
        Some(Perms {
            mode: mode & 0o7777,
            uid,
            gid,
        })
    }
}

const DIR_FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub id: (u64, u64),
}

#[derive(Debug)]
pub enum ReadError {
    Missing,
    Symlink,
    NotRegular,
    TooLarge(u64),
    HardLinked,
    InsideState,
    Io(io::Error),
}

#[derive(Debug)]
pub struct InsideState;

impl std::fmt::Display for InsideState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "is inside the state folder")
    }
}

impl std::error::Error for InsideState {}

pub fn is_inside_state(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<InsideState>())
}

pub type DirId = (u64, u64);

#[allow(clippy::unnecessary_cast)]
fn stat_id(st: &rustix::fs::Stat) -> DirId {
    (st.st_dev as u64, st.st_ino as u64)
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Missing => write!(f, "does not exist"),
            ReadError::Symlink => {
                write!(f, "is a symbolic link; context files must be regular files")
            }
            ReadError::NotRegular => write!(f, "is not a regular file"),
            ReadError::TooLarge(limit) => write!(f, "is larger than the {limit} byte limit"),
            ReadError::HardLinked => write!(
                f,
                "has more than one hard link; context files must have exactly one"
            ),
            ReadError::InsideState => write!(f, "is inside the state folder"),
            ReadError::Io(e) => write!(f, "{e}"),
        }
    }
}

pub fn file_mode() -> Mode {
    Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::ROTH
}

pub fn dir_mode() -> Mode {
    Mode::RWXU | Mode::RGRP | Mode::XGRP | Mode::ROTH | Mode::XOTH
}

pub fn private_dir_mode() -> Mode {
    Mode::RWXU
}

fn kind_of(file_type: FileType) -> EntryKind {
    match file_type {
        FileType::RegularFile => EntryKind::File,
        FileType::Directory => EntryKind::Dir,
        FileType::Symlink => EntryKind::Symlink,
        _ => EntryKind::Other,
    }
}

fn symlink_error(name: &str) -> io::Error {
    io::Error::other(format!("{name} is a symbolic link; refusing to follow it"))
}

fn check_name(name: &str) -> io::Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{name:?} is not a single path component"),
        ));
    }
    Ok(())
}

pub fn finish_perms(file: &File, perms: Perms) -> io::Result<()> {
    let st = fstat(file)?;
    if st.st_uid != perms.uid || st.st_gid != perms.gid {
        fchown(
            file,
            Some(Uid::from_raw(perms.uid)),
            Some(Gid::from_raw(perms.gid)),
        )
        .map_err(|e| {
            io::Error::other(format!(
                "could not restore the original owner and group: {e}"
            ))
        })?;
    }
    fchmod(file, Mode::from_raw_mode(perms.mode))?;
    let st = fstat(file)?;
    if st.st_mode & 0o7777 != perms.mode || st.st_uid != perms.uid || st.st_gid != perms.gid {
        return Err(io::Error::other(
            "the staged file does not carry the original owner, group and mode",
        ));
    }
    file.sync_all()
}

pub fn stage_name() -> String {
    format!(".crgp-stage-{}", random_suffix())
}

pub fn random_suffix() -> String {
    let mut bytes = [0u8; 12];
    if getrandom::fill(&mut bytes).is_err() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        bytes[..8].copy_from_slice(&(nanos as u64).to_le_bytes());
        bytes[8..].copy_from_slice(&std::process::id().to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
thread_local! {
    static SYNCED: std::cell::RefCell<Vec<DirId>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[derive(Debug)]
pub struct Dir {
    fd: OwnedFd,
}

impl Dir {
    pub fn open_root(path: &Path) -> io::Result<Dir> {
        let fd = openat(
            CWD,
            path,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        Ok(Dir { fd })
    }

    pub fn open_absolute(path: &Path, create: bool) -> io::Result<Dir> {
        if !path.is_absolute() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not absolute", path.display()),
            ));
        }
        let mut dir = Dir {
            fd: openat(CWD, "/", DIR_FLAGS, Mode::empty())?,
        };
        for component in path.components() {
            match component {
                Component::RootDir => {}
                Component::Normal(name) => {
                    let name = name.to_str().ok_or_else(|| {
                        io::Error::new(io::ErrorKind::InvalidInput, "path is not UTF-8")
                    })?;
                    dir = if create {
                        dir.create_dir(name, private_dir_mode())?
                    } else {
                        dir.sub(name)?
                    };
                }
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("{} must not contain '.' or '..'", path.display()),
                    ));
                }
            }
        }
        Ok(dir)
    }

    pub fn try_clone(&self) -> io::Result<Dir> {
        Ok(Dir {
            fd: self.fd.try_clone()?,
        })
    }

    pub fn id(&self) -> io::Result<(u64, u64)> {
        let st = fstat(&self.fd)?;
        Ok(stat_id(&st))
    }

    pub fn kind(&self, name: &str) -> io::Result<Option<EntryKind>> {
        check_name(name)?;
        match statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => Ok(Some(kind_of(FileType::from_raw_mode(st.st_mode)))),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn has_extra_links(&self, name: &str) -> io::Result<Option<bool>> {
        check_name(name)?;
        match statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => Ok(Some(st.st_nlink > 1)),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn sub(&self, name: &str) -> io::Result<Dir> {
        check_name(name)?;
        match self.kind(name)? {
            Some(EntryKind::Symlink) => Err(symlink_error(name)),
            Some(EntryKind::Dir) => Ok(Dir {
                fd: openat(&self.fd, name, DIR_FLAGS, Mode::empty())?,
            }),
            Some(_) => Err(io::Error::other(format!("{name} is not a directory"))),
            None => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{name} does not exist"),
            )),
        }
    }

    pub fn create_dir(&self, name: &str, mode: Mode) -> io::Result<Dir> {
        check_name(name)?;
        match mkdirat(&self.fd, name, mode) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {
                let dir = self.sub(name)?;
                dir.sync()?;
                self.sync()?;
                Ok(dir)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn mkdir_exclusive(&self, name: &str, mode: Mode) -> io::Result<bool> {
        check_name(name)?;
        match mkdirat(&self.fd, name, mode) {
            Ok(()) => {
                self.sub(name)?.sync()?;
                self.sync()?;
                Ok(true)
            }
            Err(rustix::io::Errno::EXIST) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub fn sub_path(&self, rel: &str, create: bool) -> io::Result<Dir> {
        let mut dir = self.try_clone()?;
        for part in rel.split('/').filter(|p| !p.is_empty()) {
            dir = if create {
                dir.create_dir(part, dir_mode())?
            } else {
                dir.sub(part)?
            };
        }
        Ok(dir)
    }

    pub fn entries(&self) -> io::Result<Vec<Entry>> {
        let mut reader = rustix::fs::Dir::read_from(&self.fd)?;
        let mut out = Vec::new();
        while let Some(entry) = reader.read() {
            let entry = entry?;
            let raw: &CStr = entry.file_name();
            let bytes = raw.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            let Ok(name) = std::str::from_utf8(bytes) else {
                out.push(Entry {
                    name: String::from_utf8_lossy(bytes).into_owned(),
                    kind: EntryKind::Other,
                    id: (0, 0),
                });
                continue;
            };
            let st = statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW)?;
            out.push(Entry {
                name: name.to_string(),
                kind: kind_of(FileType::from_raw_mode(st.st_mode)),
                id: stat_id(&st),
            });
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }

    pub fn open_read(&self, name: &str, max: u64) -> Result<std::io::Take<File>, ReadError> {
        check_name(name).map_err(ReadError::Io)?;
        match self.kind(name).map_err(ReadError::Io)? {
            None => return Err(ReadError::Missing),
            Some(EntryKind::Symlink) => return Err(ReadError::Symlink),
            Some(EntryKind::File) => {}
            Some(_) => return Err(ReadError::NotRegular),
        }
        let fd = openat(
            &self.fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )
        .map_err(|e| ReadError::Io(e.into()))?;
        let st = fstat(&fd).map_err(|e| ReadError::Io(e.into()))?;
        if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
            return Err(ReadError::NotRegular);
        }
        if st.st_nlink > 1 {
            return Err(ReadError::HardLinked);
        }
        if st.st_size as u64 > max {
            return Err(ReadError::TooLarge(max));
        }
        Ok(File::from(fd).take(max.saturating_add(1)))
    }

    pub fn read_file(&self, name: &str, max: u64) -> Result<Vec<u8>, ReadError> {
        let mut data = Vec::new();
        self.open_read(name, max)?
            .read_to_end(&mut data)
            .map_err(ReadError::Io)?;
        if data.len() as u64 > max {
            return Err(ReadError::TooLarge(max));
        }
        Ok(data)
    }

    pub fn entry_id(&self, name: &str) -> io::Result<Option<DirId>> {
        check_name(name)?;
        match statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => Ok(Some(stat_id(&st))),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn perms(&self, name: &str) -> io::Result<Option<Perms>> {
        check_name(name)?;
        match statat(&self.fd, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(st) => Ok(Some(Perms {
                mode: st.st_mode & 0o7777,
                uid: st.st_uid,
                gid: st.st_gid,
            })),
            Err(rustix::io::Errno::NOENT) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn write_new(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write_new_with(name, bytes, None)
    }

    pub fn metadata_problem(&self, name: &str) -> io::Result<Option<String>> {
        self.metadata_problem_with(name, SELINUX_LABEL)
    }

    pub fn label(&self, name: &str, label: &str) -> io::Result<Option<Vec<u8>>> {
        check_name(name)?;
        if self.kind(name)? != Some(EntryKind::File) {
            return Ok(None);
        }
        let fd = openat(
            &self.fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        read_label(&fd, label)
    }

    pub fn create_carrying(
        &self,
        name: &str,
        bytes: &[u8],
        perms: Option<Perms>,
        label: Option<(&str, &[u8])>,
    ) -> io::Result<()> {
        let Some(p) = perms else {
            return self.write_new_with(name, bytes, None);
        };
        let file = self.create_private(name, bytes)?;
        let finished = finish_perms(&file, p).and_then(|()| match label {
            Some((attr, value)) => carry_label(&file, attr, value),
            None => Ok(()),
        });
        if let Err(e) = finished {
            drop(file);
            self.discard_new(name);
            return Err(e);
        }
        Ok(())
    }

    pub fn metadata_problem_with(&self, name: &str, label: &str) -> io::Result<Option<String>> {
        check_name(name)?;
        if self.kind(name)? != Some(EntryKind::File) {
            return Ok(None);
        }
        let fd = openat(
            &self.fd,
            name,
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK,
            Mode::empty(),
        )?;
        let st = fstat(&fd)?;
        security_problem(&fd, st.st_mode & 0o7000 != 0, label)
    }

    pub fn inherited_acl_problem(&self) -> io::Result<Option<String>> {
        let names = xattr_names(&self.fd)?;
        let default_acl = names.iter().any(|n| n == "system.posix_acl_default");
        if default_acl || (cfg!(target_os = "macos") && has_acl(&self.fd)?) {
            return Ok(Some(
                "its folder carries an access control list that a new file would inherit".into(),
            ));
        }
        Ok(None)
    }

    pub fn create_private(&self, name: &str, bytes: &[u8]) -> io::Result<File> {
        check_name(name)?;
        let fd = openat(
            &self.fd,
            name,
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
            Mode::RUSR | Mode::WUSR,
        )?;
        let mut file = File::from(fd);
        let written = file.write_all(bytes).and_then(|()| file.sync_all());
        if let Err(e) = written {
            drop(file);
            let _ = unlinkat(&self.fd, name, AtFlags::empty());
            return Err(e);
        }
        Ok(file)
    }

    pub fn discard_new(&self, name: &str) {
        let _ = unlinkat(&self.fd, name, AtFlags::empty());
    }

    pub fn write_new_with(&self, name: &str, bytes: &[u8], perms: Option<Perms>) -> io::Result<()> {
        let Some(p) = perms else {
            check_name(name)?;
            let fd = openat(
                &self.fd,
                name,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                file_mode(),
            )?;
            let mut file = File::from(fd);
            file.write_all(bytes)?;
            return file.sync_all();
        };
        let file = self.create_private(name, bytes)?;
        if let Err(e) = finish_perms(&file, p) {
            drop(file);
            self.discard_new(name);
            return Err(e);
        }
        Ok(())
    }

    pub fn stage(&self, bytes: &[u8]) -> io::Result<String> {
        self.stage_with(bytes, None)
    }

    pub fn stage_with(&self, bytes: &[u8], perms: Option<Perms>) -> io::Result<String> {
        loop {
            let name = stage_name();
            match self.write_new_with(&name, bytes, perms) {
                Ok(()) => return Ok(name),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }

    pub fn write_atomic(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        self.write_atomic_with(name, bytes, None)
    }

    pub fn write_atomic_with(
        &self,
        name: &str,
        bytes: &[u8],
        perms: Option<Perms>,
    ) -> io::Result<()> {
        check_name(name)?;
        match self.kind(name)? {
            None | Some(EntryKind::File) => {}
            Some(EntryKind::Symlink) => return Err(symlink_error(name)),
            Some(_) => return Err(io::Error::other(format!("{name} is not a regular file"))),
        }
        let staged = self.stage_with(bytes, perms)?;
        if let Err(e) = self.rename(&staged, name) {
            let _ = self.remove_file(&staged);
            return Err(e);
        }
        self.sync()
    }

    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        check_name(from)?;
        check_name(to)?;
        renameat(&self.fd, from, &self.fd, to)?;
        Ok(())
    }

    pub fn rename_noreplace(&self, from: &str, to: &str) -> io::Result<()> {
        check_name(from)?;
        check_name(to)?;
        renameat_with(&self.fd, from, &self.fd, to, RenameFlags::NOREPLACE)?;
        Ok(())
    }

    pub fn rename_into(&self, from: &str, other: &Dir, to: &str) -> io::Result<()> {
        check_name(from)?;
        check_name(to)?;
        renameat(&self.fd, from, &other.fd, to)?;
        Ok(())
    }

    pub fn remove_file(&self, name: &str) -> io::Result<()> {
        check_name(name)?;
        match self.kind(name)? {
            Some(EntryKind::File) => Ok(unlinkat(&self.fd, name, AtFlags::empty())?),
            Some(EntryKind::Symlink) => Err(symlink_error(name)),
            Some(_) => Err(io::Error::other(format!("{name} is not a regular file"))),
            None => Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{name} does not exist"),
            )),
        }
    }

    pub fn remove_tree(&self, name: &str) -> io::Result<()> {
        check_name(name)?;
        match self.kind(name)? {
            Some(EntryKind::Dir) => {
                let sub = self.sub(name)?;
                for entry in sub.entries()? {
                    match entry.kind {
                        EntryKind::Dir => sub.remove_tree(&entry.name)?,
                        _ => unlinkat(&sub.fd, entry.name.as_str(), AtFlags::empty())?,
                    }
                }
                Ok(unlinkat(&self.fd, name, AtFlags::REMOVEDIR)?)
            }
            Some(_) => Ok(unlinkat(&self.fd, name, AtFlags::empty())?),
            None => Ok(()),
        }
    }

    pub fn sync(&self) -> io::Result<()> {
        #[cfg(test)]
        SYNCED.with(|synced| {
            if let Ok(id) = self.id() {
                synced.borrow_mut().push(id);
            }
        });
        Ok(fsync(&self.fd)?)
    }

    pub fn lock(&self, name: &str) -> io::Result<Lock> {
        check_name(name)?;
        let fd = self.open_lock_file(name)?;
        let st = fstat(&fd)?;
        if FileType::from_raw_mode(st.st_mode) != FileType::RegularFile {
            return Err(io::Error::other(format!("{name} is not a regular file")));
        }
        flock(&fd, FlockOperation::LockExclusive)?;
        Ok(Lock { _fd: fd })
    }

    fn open_lock_file(&self, name: &str) -> io::Result<OwnedFd> {
        let existing = OFlags::RDWR | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mut last = io::Error::from(io::ErrorKind::NotFound);
        for attempt in 0..LOCK_ATTEMPTS {
            match openat(&self.fd, name, existing, Mode::empty()) {
                Ok(fd) => return Ok(fd),
                Err(rustix::io::Errno::NOENT) => {}
                Err(rustix::io::Errno::LOOP) => return Err(symlink_error(name)),
                Err(e) => return Err(e.into()),
            }
            match openat(
                &self.fd,
                name,
                existing | OFlags::CREATE | OFlags::EXCL,
                Mode::RUSR | Mode::WUSR,
            ) {
                Ok(fd) => {
                    self.sync()?;
                    return Ok(fd);
                }
                Err(e) if e == rustix::io::Errno::EXIST || e == rustix::io::Errno::NOENT => {
                    last = e.into();
                    if attempt > 8 {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    } else {
                        std::thread::yield_now();
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(io::Error::new(
            last.kind(),
            format!("could not open the lock file {name} after {LOCK_ATTEMPTS} attempts: {last}"),
        ))
    }
}

const LOCK_ATTEMPTS: usize = 200;

#[derive(Debug)]
pub struct Lock {
    _fd: OwnedFd,
}

pub fn split(rel: &str) -> (Vec<&str>, &str) {
    let mut parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
    let name = parts.pop().unwrap_or("");
    (parts, name)
}

pub fn parent_of(root: &Dir, rel: &str, create: bool) -> io::Result<(Dir, String)> {
    let (parents, name) = split(rel);
    let dir = root.sub_path(&parents.join("/"), create)?;
    Ok((dir, name.to_string()))
}

pub fn read_rel(root: &Dir, rel: &str, max: u64) -> Result<Vec<u8>, ReadError> {
    let (dir, name) = match parent_of(root, rel, false) {
        Ok(found) => found,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ReadError::Missing),
        Err(e) if e.to_string().contains("symbolic link") => return Err(ReadError::Symlink),
        Err(e) => return Err(ReadError::Io(e)),
    };
    dir.read_file(&name, max)
}

pub fn open_guarded(
    root: &Dir,
    parts: &[&str],
    create: bool,
    forbidden: Option<DirId>,
) -> io::Result<Dir> {
    let mut dir = root.try_clone()?;
    if forbidden.is_some() && Some(dir.id()?) == forbidden {
        return Err(io::Error::other(InsideState));
    }
    for part in parts.iter().filter(|p| !p.is_empty()) {
        dir = if create {
            dir.create_dir(part, dir_mode())?
        } else {
            dir.sub(part)?
        };
        if forbidden.is_some() && Some(dir.id()?) == forbidden {
            return Err(io::Error::other(InsideState));
        }
    }
    Ok(dir)
}

pub fn read_guarded(
    root: &Dir,
    rel: &str,
    max: u64,
    forbidden: Option<DirId>,
) -> Result<Vec<u8>, ReadError> {
    let (parents, name) = split(rel);
    let dir = match open_guarded(root, &parents, false, forbidden) {
        Ok(dir) => dir,
        Err(e) if is_inside_state(&e) => return Err(ReadError::InsideState),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ReadError::Missing),
        Err(e) if e.to_string().contains("symbolic link") => return Err(ReadError::Symlink),
        Err(e) => return Err(ReadError::Io(e)),
    };
    dir.read_file(name, max)
}

pub fn kind_rel(root: &Dir, rel: &str) -> Option<EntryKind> {
    let (parents, name) = split(rel);
    if name.is_empty() {
        return Some(EntryKind::Dir);
    }
    let dir = root.sub_path(&parents.join("/"), false).ok()?;
    dir.kind(name).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusive_writes_never_follow_a_planted_symlink() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let victim = outside.path().join("victim.txt");
        std::fs::write(&victim, "original").unwrap();
        std::os::unix::fs::symlink(&victim, root.path().join("planted")).unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        assert!(dir.write_new("planted", b"evil").is_err());
        assert!(dir.write_atomic("planted", b"evil").is_err());
        assert!(dir.read_file("planted", 100).is_err());
        assert!(dir.remove_file("planted").is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "original");
    }

    #[test]
    fn symlinked_directories_are_refused_at_every_component() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("x.md"), "outside").unwrap();
        std::fs::create_dir(root.path().join("real")).unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("real/linked")).unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        assert!(matches!(
            read_rel(&dir, "real/linked/x.md", 100),
            Err(ReadError::Symlink)
        ));
        assert!(dir.sub_path("real/linked", true).is_err());
        assert!(parent_of(&dir, "real/linked/new.md", true).is_err());
        assert!(!outside.path().join("new.md").exists());
    }

    #[test]
    fn atomic_writes_replace_and_leave_no_staging_files() {
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        dir.write_atomic("a.md", b"one").unwrap();
        dir.write_atomic("a.md", b"two").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join("a.md")).unwrap(),
            "two"
        );
        let names: Vec<String> = dir.entries().unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["a.md"]);
    }

    fn synced() -> Vec<DirId> {
        SYNCED.with(|s| std::mem::take(&mut *s.borrow_mut()))
    }

    #[test]
    fn creating_a_directory_syncs_it_and_its_parent() {
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        synced();
        let made = dir.create_dir("new", dir_mode()).unwrap();
        let log = synced();
        let parent = dir.id().unwrap();
        let child = made.id().unwrap();
        let child_at = log.iter().position(|id| *id == child).unwrap();
        let parent_at = log.iter().position(|id| *id == parent).unwrap();
        assert!(child_at < parent_at, "{log:?}");
        assert!(dir.mkdir_exclusive("other", dir_mode()).unwrap());
        assert!(synced().contains(&parent));
        let nested = dir.sub_path("a/b/c", true).unwrap();
        let log = synced();
        let a = dir.sub("a").unwrap().id().unwrap();
        let b = dir.sub_path("a/b", false).unwrap().id().unwrap();
        for id in [parent, a, b, nested.id().unwrap()] {
            assert!(log.contains(&id), "{log:?}");
        }
    }

    #[test]
    fn the_starting_directory_is_checked_against_the_forbidden_identity() {
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        let err = open_guarded(&dir, &[], false, Some(dir.id().unwrap())).unwrap_err();
        assert!(is_inside_state(&err));
    }

    #[test]
    fn writes_can_carry_the_original_permissions() {
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        dir.write_new("a.md", b"x").unwrap();
        let perms = Perms::from_parts("600", 0, 0).map(|p| Perms {
            uid: dir.perms("a.md").unwrap().unwrap().uid,
            gid: dir.perms("a.md").unwrap().unwrap().gid,
            ..p
        });
        dir.write_atomic_with("a.md", b"y", perms).unwrap();
        assert_eq!(dir.perms("a.md").unwrap().unwrap().mode_octal(), "600");
        let wide = Perms::from_parts("640", 0, 0).map(|p| Perms {
            uid: dir.perms("a.md").unwrap().unwrap().uid,
            gid: dir.perms("a.md").unwrap().unwrap().gid,
            ..p
        });
        dir.write_atomic_with("a.md", b"z", wide).unwrap();
        assert_eq!(dir.perms("a.md").unwrap().unwrap().mode_octal(), "640");
    }

    #[test]
    fn an_ownership_change_that_fails_leaves_no_file() {
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        dir.write_new("probe.md", b"x").unwrap();
        let mine = dir.perms("probe.md").unwrap().unwrap();
        if mine.uid == 0 {
            return;
        }
        let foreign = Perms {
            uid: 0,
            gid: 0,
            ..mine
        };
        let err = dir
            .write_new_with("staged.md", b"y", Some(foreign))
            .unwrap_err();
        assert!(err.to_string().contains("owner"), "{err}");
        assert_eq!(dir.kind("staged.md").unwrap(), None);
    }

    #[test]
    fn special_bits_and_extended_attributes_are_reported() {
        use std::os::unix::fs::PermissionsExt;
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        dir.write_new("plain.md", b"x").unwrap();
        assert_eq!(dir.metadata_problem("plain.md").unwrap(), None);
        for (name, mode) in [
            ("setuid.md", 0o4644),
            ("setgid.md", 0o2644),
            ("sticky.md", 0o1644),
        ] {
            dir.write_new(name, b"x").unwrap();
            std::fs::set_permissions(
                root.path().join(name),
                std::fs::Permissions::from_mode(mode),
            )
            .unwrap();
            let actual = std::fs::metadata(root.path().join(name))
                .unwrap()
                .permissions()
                .mode();
            if actual & 0o7000 == 0 {
                continue;
            }
            assert!(
                dir.metadata_problem(name)
                    .unwrap()
                    .unwrap()
                    .contains("setuid"),
                "{name}"
            );
        }
        dir.write_new("tagged.md", b"x").unwrap();
        let file = std::fs::File::open(root.path().join("tagged.md")).unwrap();
        if rustix::fs::fsetxattr(
            &file,
            "user.crgp-test",
            b"1",
            rustix::fs::XattrFlags::empty(),
        )
        .is_ok()
        {
            let problem = dir.metadata_problem("tagged.md").unwrap().unwrap();
            assert!(problem.contains("extended attributes"), "{problem}");
        }
    }

    #[test]
    fn many_threads_create_and_take_the_lock_without_spurious_failures() {
        for _ in 0..20 {
            let root = tempfile::tempdir().unwrap();
            let base = Dir::open_root(root.path()).unwrap();
            let handles: Vec<_> = (0..32)
                .map(|_| {
                    let base = base.try_clone().unwrap();
                    std::thread::spawn(move || {
                        let state = base.create_dir("state", private_dir_mode())?;
                        let lock = state.lock("lock")?;
                        drop(lock);
                        io::Result::Ok(())
                    })
                })
                .collect();
            for h in handles {
                h.join().unwrap().unwrap();
            }
        }
    }

    #[test]
    fn a_symlinked_lock_file_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("target"), "").unwrap();
        std::os::unix::fs::symlink(outside.path().join("target"), root.path().join("lock"))
            .unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        assert!(dir.lock("lock").is_err());
    }

    #[test]
    fn hard_linked_files_are_refused() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.md"), "x").unwrap();
        std::fs::hard_link(root.path().join("a.md"), root.path().join("b.md")).unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        assert!(matches!(
            dir.read_file("b.md", 10),
            Err(ReadError::HardLinked)
        ));
    }

    #[test]
    fn no_replace_renames_refuse_an_existing_target() {
        let root = tempfile::tempdir().unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        dir.write_new("target.md", b"theirs").unwrap();
        let staged = dir.stage(b"ours").unwrap();
        assert!(dir.rename_noreplace(&staged, "target.md").is_err());
        assert_eq!(
            std::fs::read_to_string(root.path().join("target.md")).unwrap(),
            "theirs"
        );
        dir.rename_noreplace(&staged, "fresh.md").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join("fresh.md")).unwrap(),
            "ours"
        );
    }

    #[test]
    fn reads_are_bounded() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("big.md"), vec![b'a'; 64]).unwrap();
        let dir = Dir::open_root(root.path()).unwrap();
        assert!(matches!(
            dir.read_file("big.md", 10),
            Err(ReadError::TooLarge(10))
        ));
        assert_eq!(dir.read_file("big.md", 64).unwrap().len(), 64);
    }

    #[test]
    fn random_suffixes_differ() {
        assert_ne!(random_suffix(), random_suffix());
        assert_eq!(random_suffix().len(), 24);
    }
}
