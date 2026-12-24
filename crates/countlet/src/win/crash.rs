//! Writes a short note when CountLet breaks down, for the next start, and ends it at once. A broken
//! program must not stay on screen, so a copy of its own tells the user.

use super::clock;
use countlet_core::feedback::Crash;
use std::{
    fmt::Write,
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, HMODULE},
        Storage::FileSystem::*,
        System::{
            Diagnostics::Debug::{SetUnhandledExceptionFilter, EXCEPTION_POINTERS},
            LibraryLoader::*,
            Threading::{
                CreateProcessW, GetCurrentProcess, TerminateProcess, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW,
            },
        },
    },
};

/// Starts the copy that tells the user.
pub const TELL: &str = "--closed-unexpectedly";
/// How a broken CountLet ends.
const BROKEN: u32 = 70;

/// Made in good time, because a broken program cannot ask for memory.
static NOTE: OnceLock<(PathBuf, Vec<u16>)> = OnceLock::new();

/// The program file and the command that tells the user, if this process should.
static TELLER: OnceLock<(Vec<u16>, Vec<u16>)> = OnceLock::new();
static TOLD: AtomicBool = AtomicBool::new(false);

/// For the main program: the user hears of a fault.
pub fn tell_user() {
    let Ok(exe) = std::env::current_exe() else { return };
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let command = format!("CountLet {TELL}\0").encode_utf16().collect();
    let _ = TELLER.set((file, command));
}

/// Ends this process now. Its windows go with it, and CountLet can be opened again.
fn end_now() -> ! {
    unsafe {
        if TOLD.swap(true, Ordering::Relaxed) {
            // Another thread broke at the same time and is about to end the process.
            std::thread::sleep(std::time::Duration::from_secs(2));
        } else if let Some((file, command)) = TELLER.get() {
            // Windows may write into the command, so it gets its own. No memory is asked for.
            let mut own = [0u16; 64];
            let len = command.len().min(own.len() - 1);
            own[..len].copy_from_slice(&command[..len]);
            let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
            let mut made = PROCESS_INFORMATION::default();
            let none = PROCESS_CREATION_FLAGS(0);
            let _ = CreateProcessW(PCWSTR(file.as_ptr()), Some(PWSTR(own.as_mut_ptr())), None, None, false, none, None, None, &start, &mut made);
        }
        let _ = TerminateProcess(GetCurrentProcess(), BROKEN);
    }
    std::process::abort()
}

/// A fault that Rust has noticed: writes it down and ends the process.
pub fn give_up(fault: &std::panic::PanicHookInfo) {
    panicked(fault);
    end_now()
}

/// From now on, a fault is written to this file.
pub fn watch(note: &Path) {
    let wide = note.as_os_str().encode_wide().chain([0]).collect();
    if let Some(folder) = note.parent() {
        let _ = fs::create_dir_all(folder);
    }
    if NOTE.set((note.into(), wide)).is_ok() {
        unsafe { SetUnhandledExceptionFilter(Some(broken)) };
    }
}

fn panicked(fault: &std::panic::PanicHookInfo) {
    let Some((path, _)) = NOTE.get() else { return };
    let place = fault.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
    let said = fault.payload_as_str().unwrap_or("no message");
    let thread = std::thread::current().name().unwrap_or("unnamed").to_owned();
    let why = format!("{place}: {said} (thread {thread})");
    let _ = fs::write(path, Crash { version: crate::diag::VERSION.into(), at: clock::utc(), why }.text());
}

/// Text in memory that is there already.
struct Text {
    bytes: [u8; 256],
    len: usize,
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let room = &mut self.bytes[self.len..];
        let len = s.len().min(room.len());
        room[..len].copy_from_slice(&s.as_bytes()[..len]);
        self.len += len;
        Ok(())
    }
}

/// A fault that Windows has noticed, such as a wrong address.
unsafe extern "system" fn broken(info: *const EXCEPTION_POINTERS) -> i32 {
    let Some((_, path)) = NOTE.get() else { end_now() };
    unsafe {
        let Some(record) = info.as_ref().and_then(|i| i.ExceptionRecord.as_ref()) else { end_now() };
        let place = record.ExceptionAddress;
        let mut module = HMODULE::default();
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        let _ = GetModuleHandleExW(flags, PCWSTR(place as *const u16), &mut module);
        let mut text = Text { bytes: [0; 256], len: 0 };
        let code = record.ExceptionCode.0 as u32;
        let _ = write!(text, "{}\n{}\nfault {code:08X} at ", crate::diag::VERSION, clock::utc());
        let mut name = [0u16; 260];
        let len = if module.is_invalid() { 0 } else { GetModuleFileNameW(Some(module), &mut name) as usize };
        let name = &name[..len.min(name.len())];
        let start = name.iter().rposition(|c| *c == u16::from(b'\\')).map_or(0, |i| i + 1);
        for c in char::decode_utf16(name[start..].iter().copied()).take(64) {
            let _ = text.write_char(c.unwrap_or('?'));
        }
        let _ = write!(text, "+{:X}", (place as usize).wrapping_sub(module.0 as usize));
        let access = FILE_GENERIC_WRITE.0;
        let made = CreateFileW(PCWSTR(path.as_ptr()), access, FILE_SHARE_NONE, None, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, None);
        if let Ok(file) = made {
            let _ = WriteFile(file, Some(&text.bytes[..text.len]), None, None);
            let _ = CloseHandle(file);
        }
    }
    end_now()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use windows::Win32::System::Diagnostics::Debug::{SetErrorMode, SEM_NOGPFAULTERRORBOX};

    const PLACE: &str = "COUNTLET_TEST_CRASH";

    /// Not a test by itself: `both_kinds_of_faults_are_written` starts it in its own process.
    #[test]
    #[ignore]
    fn break_down() {
        let Some(note) = std::env::var_os(PLACE) else { return };
        unsafe { SetErrorMode(SEM_NOGPFAULTERRORBOX) };
        watch(Path::new(&note));
        if std::env::var_os("COUNTLET_TEST_PANIC").is_some() {
            std::panic::set_hook(Box::new(give_up));
            panic!("on purpose");
        }
        unsafe { std::ptr::null_mut::<u8>().wrapping_add(8).write_volatile(1) };
    }

    #[test]
    fn both_kinds_of_faults_are_written() {
        let dir = std::env::temp_dir().join(format!("countlet-crash-{}", std::process::id()));
        let note = dir.join("crash.txt");
        for (kind, want) in [("COUNTLET_TEST_NONE", "fault C0000005 at countlet-"), ("COUNTLET_TEST_PANIC", "crash.rs:")] {
            let mut c = Command::new(std::env::current_exe().unwrap());
            c.args(["--exact", "win::crash::tests::break_down", "--ignored"]).env(PLACE, &note).env(kind, "1");
            // Ended at once, not through Windows' own handling, which would keep the windows on screen meanwhile.
            assert_eq!(c.output().unwrap().status.code(), Some(BROKEN as i32));
            let crash = Crash::parse(&fs::read_to_string(&note).unwrap()).unwrap();
            assert!(crash.why.contains(want), "{}", crash.why);
            assert!((clock::utc() - crash.at) < 60_000);
            fs::remove_file(&note).unwrap();
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
