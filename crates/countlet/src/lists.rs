//! Rows that the interface shows.

use slint::{Model, VecModel};

/// The entry at a position that came from the interface.
pub fn at<T: Copy>(all: &[T], i: i32) -> Option<T> {
    all.get(usize::try_from(i).ok()?).copied()
}

/// Changes only what differs, so open lists and the keyboard focus stay where they are.
pub fn put<T: Clone + PartialEq + 'static>(model: &VecModel<T>, i: usize, value: T) {
    match model.row_data(i) {
        None => model.push(value),
        Some(old) if old != value => model.set_row_data(i, value),
        _ => {}
    }
}

/// Changes only what differs.
pub fn put_all<T: Clone + PartialEq + 'static>(model: &VecModel<T>, all: Vec<T>) {
    while model.row_count() > all.len() {
        model.remove(all.len());
    }
    for (i, row) in all.into_iter().enumerate() {
        put(model, i, row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use countlet_core::clicks::Click;

    #[test]
    fn a_wrong_list_position_is_ignored() {
        assert_eq!(at(&Click::ALL, 0), Some(Click::ALL[0]));
        assert_eq!(at(&Click::ALL, 3), Some(Click::ALL[3]));
        for i in [-1, 4, i32::MIN, i32::MAX] {
            assert_eq!(at(&Click::ALL, i), None, "{i}");
        }
    }
}
