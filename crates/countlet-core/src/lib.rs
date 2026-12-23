//! The rules of Countlet, without any Windows code.

pub mod away;
pub mod browser;
pub mod care;
pub mod clicks;
pub mod engine;
pub mod feedback;
pub mod format;
pub mod gaps;
pub mod geometry;
pub mod health;
pub mod hotkey;
pub mod log;
pub mod mcp;
pub mod nights;
pub mod private;
pub mod report;
pub mod rules;
pub mod settings;
pub mod status;
pub mod usage;

use std::{fs, io, io::Write, path::Path};

/// Replaces a file as a whole. After a crash or a power cut there is the old file or the new one, never half of one.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("new");
    let mut file = fs::File::create(&new)?;
    file.write_all(bytes)?;
    // It must be on the disk before it takes the place of the old one.
    file.sync_all()?;
    drop(file);
    fs::rename(new, path)
}
