//! Asks GitHub for the latest release and loads its installer. This is the only place where CountLet goes online,
//! and nothing here runs unless the user wants it.

use super::hub::{self, News};
use countlet_core::{replace_file, update::{Release, LATEST}};
use std::{
    ffi::c_void,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    thread::Builder,
};
use windows::{
    core::{w, Error, Result, HSTRING, PCWSTR},
    Win32::{
        Networking::WinHttp::*,
        Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE},
    },
};

/// What GitHub says about one release is far smaller.
const LONGEST_ANSWER: usize = 4 << 20;
const PATIENCE_MS: i32 = 20_000;

/// Only the installer can replace a copy that it has installed itself.
pub fn is_installed() -> bool {
    pretend!(|d| d.installed.get());
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").is_file())
}

/// Asks for the latest release. The answer comes as `News::Release`.
pub fn look() {
    pretend!(|d| {
        d.lookups.set(d.lookups.get() + 1);
        hub::tell(News::Release(d.release.borrow().clone()));
    });
    let (host, path) = LATEST;
    in_background(move || News::Release(get(host, path, LONGEST_ANSWER).ok().and_then(|json| Release::parse(&json))));
}

/// Loads its installer into this folder. The answer comes as `News::Installer`.
pub fn load(r: &Release, folder: &Path) {
    let (r, file) = (r.clone(), folder.join("CountLet-Setup.exe"));
    pretend!(|d| {
        d.loads.set(d.loads.get() + 1);
        hub::tell(News::Installer(d.can_load.get().then_some(file)));
    });
    in_background(move || {
        let (host, path) = r.installer();
        let bytes = get(host, &path, r.size as usize).ok().filter(|b| is_it(&r, b));
        News::Installer(bytes.and_then(|b| replace_file(&file, &b).ok()).map(|()| file))
    });
}

/// Starts the installer. It ends CountLet, replaces it and opens it again, with a window or without anything to see.
pub fn install(r: &Release, file: &Path, shown: bool) -> bool {
    let how: &[&str] = if shown { &["/ATONCE=1"] } else { &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/OPENAFTER=1"] };
    pretend!(|d| {
        d.install_shown.set(shown);
        d.installs.borrow_mut().push(r.version.to_string());
        d.can_install.get()
    });
    // It may have waited here for hours.
    fs::read(file).is_ok_and(|b| is_it(r, &b))
        && Command::new(file).args(how).spawn().is_ok()
}

/// Deletes what an earlier update has left.
pub fn tidy(folder: &Path) {
    let _ = fs::remove_dir_all(folder);
}

fn in_background(work: impl FnOnce() -> News + Send + 'static) {
    // Without a thread there is no answer, so the user can only try again later.
    let _ = Builder::new().name("update".into()).spawn(move || hub::tell(work()));
}

fn is_it(r: &Release, bytes: &[u8]) -> bool {
    bytes.len() as u64 == r.size && sha256(bytes) == Some(r.sha256)
}

fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    let mut sum = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut sum) }.is_ok().then_some(sum)
}

/// Something that WinHTTP has opened.
struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Handle> {
        if h.is_null() { Err(Error::from_thread()) } else { Ok(Handle(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// Loads something over HTTPS. Windows checks the certificate, and leads to no address without HTTPS.
fn get(host: &str, path: &str, longest: usize) -> io::Result<Vec<u8>> {
    let too_much = || io::Error::other("longer than it may be");
    unsafe {
        let session = WinHttpOpen(w!("CountLet"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        let session = Handle::new(session)?;
        WinHttpSetTimeouts(session.0, PATIENCE_MS, PATIENCE_MS, PATIENCE_MS, PATIENCE_MS)?;
        let server = Handle::new(WinHttpConnect(session.0, &HSTRING::from(host), 443, 0))?;
        let path = HSTRING::from(path);
        let none = PCWSTR::null();
        let request = WinHttpOpenRequest(server.0, w!("GET"), &path, none, none, std::ptr::null(), WINHTTP_FLAG_SECURE);
        let request = Handle::new(request)?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
        let (mut status, mut size) = (0u32, 4u32);
        let what = WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER;
        WinHttpQueryHeaders(request.0, what, none, Some((&raw mut status).cast()), &mut size, std::ptr::null_mut())?;
        if status != 200 {
            return Err(io::Error::other(format!("answer {status}")));
        }
        let (mut all, mut part) = (Vec::new(), vec![0u8; 64 << 10]);
        loop {
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read)?;
            if read == 0 {
                return Ok(all);
            }
            if all.len() + read as usize > longest {
                return Err(too_much());
            }
            all.extend_from_slice(&part[..read as usize]);
        }
    }
}

/// Where the installer is kept until it has done its work.
pub fn folder(beside: &Path) -> PathBuf {
    beside.with_file_name("Updates")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(bytes: &[u8]) -> Release {
        let json = format!(
            r#"{{"tag_name":"v9.0.0","draft":false,"prerelease":false,"assets":[{{"name":"CountLet-Setup.exe","size":{},"digest":"sha256:{}"}}]}}"#,
            bytes.len(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        Release::parse(json.as_bytes()).unwrap()
    }

    #[test]
    fn only_the_very_file_of_the_release_is_started() {
        let r = release(b"abc");
        assert!(is_it(&r, b"abc"));
        assert!(!is_it(&r, b"abd") && !is_it(&r, b"abcd") && !is_it(&r, b""));
        let folder = std::env::temp_dir().join(format!("countlet-update-{}", std::process::id()));
        let file = folder.join("CountLet-Setup.exe");
        assert!(!install(&r, &file, false), "there is no file");
        replace_file(&file, b"abd").unwrap();
        assert!(!install(&r, &file, true), "somebody has changed it");
        tidy(&folder);
        assert!(!folder.exists());
    }

    /// Needs the internet: `cargo test -p countlet the_real_release -- --ignored`.
    #[test]
    #[ignore = "goes online"]
    fn the_real_release_can_be_loaded_and_checked() {
        let (host, path) = LATEST;
        let r = Release::parse(&get(host, path, LONGEST_ANSWER).unwrap()).expect("a release");
        let (host, path) = r.installer();
        let bytes = get(host, &path, r.size as usize).unwrap();
        assert!(is_it(&r, &bytes));
        assert!(get(host, &path, 1000).is_err(), "no more than announced");
        assert!(get(host, "/LaughingParrot/CountLet/releases/download/v0.0.0/none", 1000).is_err());
    }
}
