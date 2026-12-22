//! A thin, safe cover over the SQLite that is part of Windows.

use std::{
    ffi::{c_char, c_int, c_void, CStr, CString},
    marker::PhantomData,
    path::Path,
    ptr::{null, null_mut},
};
use windows::{
    core::w,
    Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
};

#[link(name = "winsqlite3", kind = "raw-dylib")]
extern "system" {
    fn sqlite3_open_v2(name: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_errmsg(db: *mut c_void) -> *const c_char;
    fn sqlite3_last_insert_rowid(db: *mut c_void) -> i64;
    fn sqlite3_prepare_v2(
        db: *mut c_void,
        sql: *const c_char,
        len: c_int,
        out: *mut *mut c_void,
        tail: *mut *const c_char,
    ) -> c_int;
    fn sqlite3_bind_int64(s: *mut c_void, at: c_int, value: i64) -> c_int;
    fn sqlite3_bind_null(s: *mut c_void, at: c_int) -> c_int;
    fn sqlite3_bind_text(s: *mut c_void, at: c_int, text: *const c_char, len: c_int, free: isize) -> c_int;
    fn sqlite3_step(s: *mut c_void) -> c_int;
    fn sqlite3_column_type(s: *mut c_void, at: c_int) -> c_int;
    fn sqlite3_column_int64(s: *mut c_void, at: c_int) -> i64;
    fn sqlite3_column_text(s: *mut c_void, at: c_int) -> *const u8;
    fn sqlite3_column_bytes(s: *mut c_void, at: c_int) -> c_int;
    fn sqlite3_finalize(s: *mut c_void) -> c_int;
}

const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const NULL: c_int = 5;
const TOO_BIG: c_int = 18;
const OPEN_READ_WRITE_CREATE: c_int = 0x2 | 0x4;
const BUSY_MS: c_int = 2000;
/// SQLite makes its own copy of the text.
const COPY: isize = -1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub code: i32,
    pub text: String,
}

impl Fault {
    pub fn new(code: i32, text: impl Into<String>) -> Fault {
        Fault { code, text: text.into() }
    }

    /// The file is not a database, or parts of it are unreadable.
    pub fn is_damage(&self) -> bool {
        matches!(self.code & 0xFF, 11 | 26)
    }
}

pub enum Value<'a> {
    Null,
    Int(i64),
    Text(&'a str),
}

impl From<Option<i64>> for Value<'_> {
    fn from(v: Option<i64>) -> Self {
        v.map_or(Value::Null, Value::Int)
    }
}

pub struct Db(*mut c_void);

/// Used by one thread at a time. SQLite's own locking allows moving it.
unsafe impl Send for Db {}

struct Statement<'a>(*mut c_void, PhantomData<&'a Db>);

impl Drop for Statement<'_> {
    fn drop(&mut self) {
        unsafe { sqlite3_finalize(self.0) };
    }
}

pub struct Row<'a>(&'a Statement<'a>);

impl Row<'_> {
    fn is_null(&self, at: i32) -> bool {
        unsafe { sqlite3_column_type(self.0 .0, at) == NULL }
    }

    pub fn int(&self, at: i32) -> Option<i64> {
        (!self.is_null(at)).then(|| unsafe { sqlite3_column_int64(self.0 .0, at) })
    }

    pub fn text(&self, at: i32) -> Option<String> {
        if self.is_null(at) {
            return None;
        }
        unsafe {
            let start = sqlite3_column_text(self.0 .0, at);
            let len = sqlite3_column_bytes(self.0 .0, at);
            if start.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(start, len.max(0) as usize);
            Some(String::from_utf8_lossy(bytes).into_owned())
        }
    }
}

impl Db {
    pub fn open(path: &Path) -> Result<Db, Fault> {
        Self::open_with(path, OPEN_READ_WRITE_CREATE)
    }

    #[cfg(test)]
    pub fn read_only(path: &Path) -> Result<Db, Fault> {
        Self::open_with(path, 0x1)
    }

    fn open_with(path: &Path, flags: c_int) -> Result<Db, Fault> {
        // Without this, a missing library would end the program at the first call.
        unsafe { LoadLibraryExW(w!("winsqlite3.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
            .map_err(|e| Fault::new(-1, e.message()))?;
        let name = path.to_str().and_then(|p| CString::new(p).ok()).ok_or_else(|| Fault::new(-1, "unusable path"))?;
        let mut db = null_mut();
        let code = unsafe { sqlite3_open_v2(name.as_ptr(), &mut db, flags, null()) };
        // Even a failed open can give something to close.
        let db = Db(db);
        db.check(code)?;
        unsafe { sqlite3_busy_timeout(db.0, BUSY_MS) };
        Ok(db)
    }

    fn check(&self, code: c_int) -> Result<(), Fault> {
        if code == OK {
            return Ok(());
        }
        let text = unsafe {
            let text = if self.0.is_null() { null() } else { sqlite3_errmsg(self.0) };
            if text.is_null() { String::new() } else { CStr::from_ptr(text).to_string_lossy().into_owned() }
        };
        Err(Fault { code, text })
    }

    pub fn rows<T>(
        &self,
        sql: &str,
        values: &[Value],
        mut each: impl FnMut(&Row) -> T,
    ) -> Result<Vec<T>, Fault> {
        let size = |s: &str| c_int::try_from(s.len()).map_err(|_| Fault::new(TOO_BIG, "text too long"));
        let mut raw = null_mut();
        let code = unsafe { sqlite3_prepare_v2(self.0, sql.as_ptr().cast(), size(sql)?, &mut raw, null_mut()) };
        let statement = Statement(raw, PhantomData);
        self.check(code)?;
        for (at, v) in (1..).zip(values) {
            self.check(unsafe {
                match v {
                    Value::Null => sqlite3_bind_null(raw, at),
                    Value::Int(i) => sqlite3_bind_int64(raw, at, *i),
                    Value::Text(t) => sqlite3_bind_text(raw, at, t.as_ptr().cast(), size(t)?, COPY),
                }
            })?;
        }
        let mut found = Vec::new();
        loop {
            match unsafe { sqlite3_step(raw) } {
                ROW => found.push(each(&Row(&statement))),
                DONE => return Ok(found),
                code => {
                    self.check(code)?;
                    return Err(Fault::new(code, "no answer"));
                }
            }
        }
    }

    pub fn run(&self, sql: &str, values: &[Value]) -> Result<(), Fault> {
        self.rows(sql, values, |_| ()).map(|_| ())
    }

    /// The first number of the first row.
    pub fn number(&self, sql: &str, values: &[Value]) -> Result<Option<i64>, Fault> {
        Ok(self.rows(sql, values, |r| r.int(0))?.into_iter().next().flatten())
    }

    pub fn insert(&self, sql: &str, values: &[Value]) -> Result<i64, Fault> {
        self.run(sql, values)?;
        Ok(unsafe { sqlite3_last_insert_rowid(self.0) })
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        unsafe { sqlite3_close_v2(self.0) };
    }
}
