//! The rules of CountLet, without any Windows code.

pub mod ahead;
pub mod alerts;
pub mod around;
pub mod away;
mod breaks;
pub mod browser;
pub mod call;
pub mod care;
pub mod countdown;
pub mod chat;
pub mod clicks;
pub mod engine;
pub mod extension;
pub mod finding;
pub mod focus;
pub mod feedback;
pub mod format;
pub mod garden;
pub mod gaps;
pub mod geometry;
pub mod glance;
pub mod gray;
pub mod health;
pub mod hotkey;
pub mod key_edits;
pub mod log;
pub mod mcp;
pub mod nights;
pub mod note;
pub mod pages;
pub mod privacy;
pub mod private;
pub mod queue;
pub mod report;
pub mod rules;
#[cfg(test)]
#[path = "../../scratch.rs"]
mod scratch;
pub mod settings;
pub mod spots;
pub mod status;
pub mod tones;
pub mod update;
pub mod upgrade;
pub mod usage;
pub mod wave;

use std::{fs, io, io::Write, path::Path};

/// Replaces a file as a whole. After a crash or a power cut there is the old file or the new one, never half of one.
pub fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let new = path.with_extension("new");
    let done = write_through(&new, bytes).and_then(|()| fs::rename(&new, path));
    if done.is_err() {
        let _ = fs::remove_file(new);
    }
    done
}

/// It must be on the disk before it takes the place of the old one.
fn write_through(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_as_a_whole_and_a_failure_leaves_nothing_behind() {
        let dir = crate::scratch::folder("replace");
        let file = dir.join("a.json");
        replace_file(&file, b"one").unwrap();
        replace_file(&file, b"two").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        // A folder cannot be replaced by a file.
        let folder = dir.join("b.json");
        fs::create_dir_all(folder.join("inside")).unwrap();
        assert!(replace_file(&folder, b"three").is_err());
        let mut left: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        left.sort();
        assert_eq!(left, ["a.json", "b.json"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
