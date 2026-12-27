//! Folders for the tests. They lie together in one place, and each run clears what older ones have left there.
//! Every crate and test takes this file in by its path, because tests of one crate cannot use those of another.

use std::{env, fs, path::PathBuf, process, sync::Once, time::Duration};

/// A run is over after this time.
const OLD: Duration = Duration::from_secs(3600);

/// Where a test with this name may write. Nothing is there yet, not even the folder.
pub fn folder(name: &str) -> PathBuf {
    static TIDY: Once = Once::new();
    let all = env::temp_dir().join("CountLet tests");
    TIDY.call_once(|| {
        for old in fs::read_dir(&all).into_iter().flatten().flatten() {
            let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
            if age.is_some_and(|a| a > OLD) {
                let _ = fs::remove_dir_all(old.path());
            }
        }
    });
    let dir = all.join(process::id().to_string()).join(name);
    let _ = fs::remove_dir_all(&dir);
    dir
}
