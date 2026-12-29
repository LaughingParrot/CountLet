//! The saved data as it is, table by table. Only the rows in view are in memory, and none once it is closed.

use super::{
    questions::{Question, Questions},
    Page, Place,
};
use crate::{
    lists::{at, put_all},
    parts::{message::Speaker, views::Views},
    signal::Me,
    tracking::Tracking,
    usage::{
        raw::{Part, Table},
        Ask, Report,
    },
    win::choose,
    DataColumn, DataRow, Live,
};
use slint::{ModelRc, SharedString, VecModel};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
};

const SIZE: i64 = 50;

pub struct DataPage {
    me: Me<DataPage>,
    tracking: Rc<Tracking>,
    questions: Rc<Questions>,
    views: Rc<Views>,
    speaker: Rc<dyn Speaker>,
    /// The table that is open.
    table: Cell<Option<Table>>,
    part: RefCell<Part>,
    rows: Rc<VecModel<DataRow>>,
}

/// "51 to 100 of 1234", or that there is nothing.
fn place_text(p: &Part) -> String {
    match p.rows.len() as i64 {
        0 => "Nothing is saved in this table".into(),
        n => format!("{} to {} of {}", p.first + 1, p.first + n, p.count),
    }
}

fn columns(t: Table) -> ModelRc<DataColumn> {
    let mut from = 0.0;
    let column = |(name, width): (&str, f32)| {
        let c = DataColumn { name: name.into(), from, width };
        from += width;
        c
    };
    ModelRc::new(VecModel::from(t.columns().map(column).collect::<Vec<_>>()))
}

fn data_row((_, texts): &(i64, Vec<String>)) -> DataRow {
    let cells: Vec<SharedString> = texts.iter().map(Into::into).collect();
    DataRow { cells: ModelRc::new(VecModel::from(cells)) }
}

impl DataPage {
    pub fn new(
        tracking: Rc<Tracking>,
        questions: Rc<Questions>,
        views: Rc<Views>,
        speaker: Rc<dyn Speaker>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|me| DataPage {
            me: Me::new(me),
            tracking,
            questions,
            views,
            speaker,
            table: Cell::new(None),
            part: RefCell::default(),
            rows: Rc::default(),
        })
    }

    fn open(&self, i: i32) {
        let Some(t) = at(&Table::ALL, i) else { return self.close() };
        self.table.set(Some(t));
        self.views.each(|l| {
            l.set_data_table(i);
            l.set_data_columns(columns(t));
            l.set_data_about(t.about().into());
        });
        self.show(Part::default());
        self.ask(0);
    }

    fn close(&self) {
        self.table.set(None);
        self.show(Part::default());
    }

    fn ask(&self, first: i64) {
        if let Some(t) = self.table.get() {
            self.tracking.ask(Ask::Rows(t, first, SIZE));
        }
    }

    fn show(&self, part: Part) {
        put_all(&self.rows, Vec::new());
        self.rows.set_vec(part.rows.iter().map(data_row).collect::<Vec<_>>());
        self.part.replace(part);
        self.fill(&self.views);
    }

    /// A part further, or back.
    fn go(&self, by: i32) {
        let first = self.part.borrow().first;
        self.ask(first + i64::from(by) * SIZE);
    }

    fn delete(&self, i: i32) {
        let Some(t) = self.table.get() else { return };
        let row = usize::try_from(i).ok().and_then(|i| self.part.borrow().rows.get(i).map(|r| r.0));
        if let Some(id) = row {
            let q = Question::new("Delete this entry?", "What belongs to it is deleted too. This can't be undone.", "Delete");
            self.questions.ask(q, self.me.call(move |p| p.tracking.ask(Ask::DeleteRow(t, id))));
        }
    }

    fn save(&self) {
        let (Some(t), Some(owner)) = (self.table.get(), self.views.settings_in_view()) else { return };
        choose::place_for_table(owner, &format!("countlet-{}.csv", t.name()));
    }

    /// The user has chosen where the open table goes.
    pub fn write(&self, path: PathBuf) {
        if let Some(t) = self.table.get() {
            self.tracking.ask(Ask::Write(t, path));
        }
    }
}

impl Page for DataPage {
    fn connect(&self, l: &Live<'_>) {
        l.set_data_rows(self.rows.clone().into());
        let names = Table::ALL.map(|t| t.name().to_owned());
        l.set_data_tables(super::strings(names));
        l.on_open_data(self.me.link(DataPage::open));
        l.on_close_data(self.me.call(DataPage::close));
        l.on_go_in_data(self.me.link(DataPage::go));
        l.on_delete_data(self.me.link(DataPage::delete));
        l.on_save_data(self.me.call(DataPage::save));
    }

    fn fill(&self, views: &Views) {
        let part = self.part.borrow();
        let end = part.first + part.rows.len() as i64;
        views.each(|l| {
            l.set_data_place(place_text(&part).into());
            l.set_data_back(part.first > 0);
            l.set_data_on(end < part.count);
        });
    }

    fn news(&self, r: &Report) {
        match r {
            Report::Rows(t, part) if self.table.get() == Some(*t) => self.show(part.clone()),
            Report::Deleted(true) => self.ask(self.part.borrow().first),
            Report::Written(true) => self.speaker.say("Table saved"),
            Report::Written(false) => self.speaker.say("Couldn't save the table. Is it open in another app?"),
            _ => {}
        }
    }

    fn leave(&self, at: Place) {
        // The table is only in the settings, not in the panel.
        if at == Place::Settings {
            self.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_the_rows_are() {
        let rows = |n: i64| (0..n).map(|i| (i, Vec::new())).collect();
        assert_eq!(place_text(&Part { first: 50, count: 120, rows: rows(50) }), "51 to 100 of 120");
        assert_eq!(place_text(&Part { first: 100, count: 101, rows: rows(1) }), "101 to 101 of 101");
        assert_eq!(place_text(&Part::default()), "Nothing is saved in this table");
    }
}
