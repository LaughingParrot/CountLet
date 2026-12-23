//! Parts of the interface with one job each. They get what they need as values and tell what happened as values or
//! through a callback, so none of them knows the app that uses them.

pub mod body;
pub mod card;
pub mod ghost;
pub mod grip;
pub mod message;
pub mod pause_screen;
pub mod pill;
mod popup;
pub mod saved;
pub mod shortcuts;
pub mod sounds;

pub use popup::show;

#[cfg(test)]
mod tests {
    #[test]
    fn no_part_knows_the_app() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/parts");
        for file in std::fs::read_dir(folder).unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.contains(concat!("app::", "App")), "{path:?}");
        }
    }
}
