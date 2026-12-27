//! Opens and closes the quick panel, the menu of the tray icon and the settings window. Each exists only while it is open.

use super::{typing::Presses, Page, Place};
use crate::{
    garden::Keeper,
    parts::{self, views::Views},
    signal::Me,
    widget::stage::Stage,
    win::{clock, dialog, input, screens, window},
    Live, MenuWindow, PanelWindow, SettingsWindow, Typing,
};
use countlet_core::{geometry::{self, Rect}, settings::Tracks};
use slint::{
    winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor},
    CloseRequestResponse, ComponentHandle, PhysicalPosition, PhysicalSize, Timer, TimerMode,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const PANEL: (f32, f32) = (384.0, 420.0);
/// How much higher the panel is with the ring.
const RING: f32 = 104.0;
const SETTINGS: (u16, u16) = (860, 690);
/// Below that the pages have no room.
const SMALLEST: (u16, u16) = (620, 480);
/// A tray click first takes the focus, which closes the panel. The same click must not reopen it.
const SAME_CLICK: Duration = Duration::from_millis(400);
/// How often to look which window is in use while the panel or the menu is open. Windows tells only once that they have
/// lost the keyboard, and at that moment not always where it went.
const LOOK: Duration = Duration::from_millis(40);

/// Whether the user is still at a small window that closes by itself.
#[derive(Clone, Copy)]
struct Stay {
    /// The window in use when it opened. Windows does not always give it the keyboard, and then the user is still there.
    before: isize,
    /// It, or another window of CountLet, has been in use since.
    used: bool,
    /// A mouse button was down the last time, perhaps still from the click that opened it.
    held: bool,
}

impl Stay {
    fn new(front: isize, held: bool) -> Self {
        Stay { before: front, used: false, held }
    }

    /// Without the keyboard, only a new press tells that the user is elsewhere. `outside` says that the mouse is on no window of CountLet.
    fn is_left_by(&mut self, held: bool, outside: impl FnOnce() -> bool) -> bool {
        let was = std::mem::replace(&mut self.held, held);
        held && !was && !self.used && outside()
    }

    /// `ours` says that the window in use belongs to CountLet and is not the settings window. Between two windows there is none, which means nothing.
    fn goes_on(&mut self, front: isize, ours: bool) -> bool {
        self.used |= ours;
        ours || front == 0 || !self.used && front == self.before
    }
}

pub struct Dialogs {
    me: Me<Dialogs>,
    views: Rc<Views>,
    stage: Rc<Stage>,
    pages: Vec<Rc<dyn Page>>,
    panel_closed: Cell<Option<Duration>>,
    stay: Cell<Option<Stay>>,
    look: Timer,
    /// The user has given the open settings window another size.
    sized: Cell<bool>,
    /// The plants of the open settings window.
    garden: RefCell<Option<Rc<Keeper>>>,
}

/// A press beside a number field of this window ends typing in it.
fn ends_typing<W: ComponentHandle + 'static>(ui: &W) -> impl Fn(&slint::Window, &WindowEvent) + 'static
where
    for<'a> Typing<'a>: slint::Global<'a, W>,
{
    let (ui, presses) = (ui.as_weak(), Presses::default());
    move |w, e| {
        if let Some(ui) = ui.upgrade() {
            presses.see(e, w.scale_factor(), ui.global::<Typing>());
        }
    }
}

impl Dialogs {
    pub fn new(views: Rc<Views>, stage: Rc<Stage>, pages: Vec<Rc<dyn Page>>) -> Rc<Self> {
        let d = Rc::new_cyclic(|me| Dialogs { me: Me::new(me), views, stage, pages, panel_closed: Cell::new(None), stay: Cell::default(), look: Timer::default(), sized: Cell::new(false), garden: RefCell::default() });
        d.views.outdated.connect(d.me.link(|d, ()| d.fill()));
        d.views.wanted.connect(d.me.link(|d, page| {
            d.open_settings();
            if let (Some(page), Some(s)) = (page, d.views.settings.borrow().as_ref()) {
                s.set_page(page);
            }
        }));
        d
    }

    pub fn pages(&self) -> &[Rc<dyn Page>] {
        &self.pages
    }

    /// Everything the windows show.
    fn fill(&self) {
        if !self.views.any_open() {
            return;
        }
        self.fit_panel();
        let dark = self.stage.is_dark();
        if let Some(p) = self.views.panel.borrow().as_ref() {
            p.set_dark(dark);
        }
        if let Some(s) = self.views.settings.borrow().as_ref() {
            s.set_dark(dark);
        }
        if let Some(g) = self.garden.borrow().as_ref() {
            g.look_soon();
        }
        if let Some(m) = self.views.menu.borrow().as_ref() {
            m.set_dark(dark);
        }
        self.pages.iter().for_each(|p| p.fill(&self.views));
    }

    fn enter(&self, at: Place, l: &Live<'_>) {
        for p in &self.pages {
            p.enter(at);
            p.connect(l);
        }
    }

    /// Runs `lost` a moment after another window has taken the keyboard.
    fn on_lost_focus(&self, w: &slint::Window, lost: fn(&Dialogs), seen: impl Fn(&slint::Window, &WindowEvent) + 'static) {
        let lost = Rc::new(self.me.call(lost));
        w.on_winit_window_event(move |w, e| {
            seen(w, e);
            if matches!(e, WindowEvent::Focused(false)) {
                let lost = lost.clone();
                Timer::single_shot(Duration::ZERO, move || lost());
            }
            EventResult::Propagate
        });
    }

    fn leave(&self, at: Place) {
        self.pages.iter().for_each(|p| p.leave(at));
        self.fill();
    }

    // ---- The quick panel ----

    /// Opens the quick panel beside the tray, or closes it.
    pub fn open_panel(&self) {
        if self.views.panel.borrow().is_some() {
            return self.close_panel();
        }
        if self.panel_closed.take().is_some_and(|t| clock::now() < t + SAME_CLICK) {
            return;
        }
        let Ok(p) = window::as_panel(PanelWindow::new) else { return };
        self.enter(Place::Panel, &p.global::<Live>());
        p.on_dismiss(self.me.call(Dialogs::close_panel));
        self.on_lost_focus(p.window(), Dialogs::panel_lost_focus, ends_typing(&p));
        let (spot, ring) = self.panel_spot();
        p.set_ring(ring);
        parts::show(&p, (spot.x, spot.y), |_, h| window::focus(h));
        self.views.panel.replace(Some(p));
        self.watch();
        self.fill();
    }

    fn panel_lost_focus(&self) {
        let settings = self.views.settings.borrow().as_ref().and_then(|s| window::handle(s.window()));
        if !window::ours_in_front() || settings.is_some_and(window::in_front) {
            self.panel_closed.set(Some(clock::now()));
            self.close_panel();
        }
    }

    /// Looks where the user is, as long as the panel or the menu is open.
    fn watch(&self) {
        self.stay.set(Some(Stay::new(window::front_window().0 as isize, input::any_button_touched())));
        self.look.start(TimerMode::Repeated, LOOK, self.me.call(Dialogs::look));
    }

    fn look(&self) {
        let Some(mut stay) = self.stay.get().filter(|_| self.views.panel.borrow().is_some() || self.views.menu.borrow().is_some()) else {
            return self.look.stop();
        };
        let ours = window::ours_in_front() && !self.stage.settings_in_front();
        let left = stay.is_left_by(input::any_button_touched(), || !window::ours_at(input::cursor()));
        let goes_on = stay.goes_on(window::front_window().0 as isize, ours) && !left;
        self.stay.set(Some(stay));
        if !goes_on {
            self.close_menu();
            self.panel_lost_focus();
        }
    }

    /// Where the panel belongs, and whether it shows the ring.
    fn panel_spot(&self) -> (Rect, bool) {
        let area = screens::work_areas().first().copied().unwrap_or(Rect::new(0, 0, 1280, 720));
        // The panel opens on the main screen, whose scale may differ from the widget's.
        let scale = screens::main_scale();
        let px = |v: f32| (v * scale).round() as i32;
        let margin = px(12.0);
        // On a low screen the report is still in the settings window.
        let ring = self.stage.saved.settings().borrow().tracks(clock::utc()) == Tracks::On && px(PANEL.1 + RING) + margin <= area.h;
        let height = PANEL.1 + if ring { RING } else { 0.0 };
        (geometry::panel_spot((px(PANEL.0), px(height)), area, margin), ring)
    }

    /// Makes the panel higher or lower, with its lower edge in place.
    fn fit_panel(&self) {
        let panel = self.views.panel.borrow();
        let Some(p) = panel.as_ref() else { return };
        let (spot, ring) = self.panel_spot();
        if p.get_ring() != ring {
            p.set_ring(ring);
            p.window().set_size(PhysicalSize::new(spot.w as u32, spot.h as u32));
            p.window().set_position(PhysicalPosition::new(spot.x, spot.y));
        }
    }

    fn close_panel(&self) {
        if let Some(p) = self.views.panel.take() {
            parts::close(p);
            self.leave(Place::Panel);
        }
    }

    // ---- The menu of the tray icon ----

    /// Opens the menu at the mouse, or closes it.
    pub fn open_menu(&self) {
        if self.views.menu.borrow().is_some() {
            return self.close_menu();
        }
        self.close_panel();
        // The free part beside it is no window to the eye, so it gets no frame from Windows.
        let Ok(m) = window::quietly(MenuWindow::new) else { return };
        let l = m.global::<Live>();
        self.pages.iter().for_each(|p| p.connect(&l));
        m.on_dismiss(self.me.call(Dialogs::close_menu));
        self.on_lost_focus(m.window(), Dialogs::close_menu, |_, _| {});
        let mouse = input::cursor();
        let scale = screens::scale_at(mouse);
        let size = [m.get_wide(), m.get_high()].map(|v| (v * scale).round() as i32);
        let area = geometry::nearest(Rect::new(mouse.0, mouse.1, 1, 1), &screens::work_areas());
        let spot = geometry::menu_spot((size[0], size[1]), mouse, area.unwrap_or(Rect::new(0, 0, 1280, 720)));
        parts::show(&m, spot, |_, h| window::focus(h));
        self.views.menu.replace(Some(m));
        self.watch();
        self.fill();
    }

    fn close_menu(&self) {
        if let Some(m) = self.views.menu.take() {
            parts::close(m);
        }
    }

    // ---- The settings window ----

    /// Opens the settings window, or brings the open one to the front.
    pub fn open_settings(&self) {
        self.close_panel();
        self.close_menu();
        if let Some(h) = self.views.settings.borrow().as_ref().and_then(|s| window::handle(s.window())) {
            return window::focus(h);
        }
        let Ok(s) = SettingsWindow::new() else { return };
        self.enter(Place::Settings, &s.global::<Live>());
        self.connect(&s);
        self.garden.replace(Keeper::new(&s));
        self.sized.set(false);
        let spot = self.settings_spot();
        let scale = self.stage.body.scale();
        s.set_opened_width(spot.w as f32 / scale);
        s.set_opened_height(spot.h as f32 / scale);
        parts::show(&s, (spot.x, spot.y), |_, h| {
            dialog::attach(h);
            window::focus(h);
        });
        self.views.settings.replace(Some(s));
        self.fill();
        self.views.moved.send(());
    }

    fn connect(&self, s: &SettingsWindow) {
        s.on_dismiss(self.me.call(Dialogs::close_settings));
        let weak = s.as_weak();
        s.on_minimise(move || {
            if let Some(s) = weak.upgrade() {
                s.window().set_minimized(true);
            }
        });
        let weak = s.as_weak();
        s.on_maximise(move || {
            if let Some(s) = weak.upgrade() {
                s.window().set_maximized(!s.window().is_maximized());
            }
        });
        let close = self.me.call(Dialogs::close_settings);
        let views = self.views.clone();
        s.window().on_close_requested(move || {
            close();
            let stays = views.settings.borrow().is_some();
            if stays { CloseRequestResponse::KeepWindowShown } else { CloseRequestResponse::HideWindow }
        });
        let changed = Rc::new(self.me.call(|d| {
            d.settings_sized();
            d.stage.show_or_hide();
            d.views.moved.send(());
        }));
        let moved = Rc::new(self.me.call(|d| d.views.moved.send(())));
        let seen = ends_typing(s);
        s.window().on_winit_window_event(move |w, e| {
            seen(w, e);
            // Opening, minimising and restoring all bring one of these.
            if matches!(e, WindowEvent::Focused(_) | WindowEvent::Resized(_) | WindowEvent::Occluded(_)) {
                let changed = changed.clone();
                Timer::single_shot(Duration::ZERO, move || changed());
            }
            if matches!(e, WindowEvent::Moved(_)) {
                let moved = moved.clone();
                Timer::single_shot(Duration::ZERO, move || moved());
            }
            EventResult::Propagate
        });
    }

    /// Keeps the size that the user gave the window.
    pub fn settings_sized(&self) {
        let views = self.views.settings.borrow();
        let Some(s) = views.as_ref() else { return };
        let w = s.window();
        s.set_maximised(w.is_maximized());
        let (size, scale) = (w.size(), w.scale_factor());
        // A minimised window has no size.
        if w.is_maximized() || w.is_minimized() || size.width == 0 {
            return;
        }
        let now = (size.width as f32 / scale, size.height as f32 / scale);
        // On a small screen it opens smaller than it was, which is not the user's wish.
        let differs = (now.0 - s.get_opened_width()).abs() > 1.0 || (now.1 - s.get_opened_height()).abs() > 1.0;
        self.sized.set(self.sized.get() || differs);
        let now = Some((now.0.round() as u16, now.1.round() as u16));
        let saved = &self.stage.saved;
        if self.sized.get() && saved.settings().borrow().window != now {
            saved.settings().borrow_mut().window = now;
            saved.save();
        }
    }

    /// In the middle of the widget's screen.
    fn settings_spot(&self) -> Rect {
        let body = &self.stage.body;
        let areas = screens::work_areas();
        let area = geometry::nearest(body.shape(), &areas).unwrap_or(Rect::new(0, 0, 1280, 720));
        // On a low screen the window is shorter and its page scrolls.
        let margin = body.px(16.0);
        let (w, h) = self.stage.saved.settings().borrow().window.unwrap_or(SETTINGS);
        let px = |n: u16, least: u16, most: i32| body.px(n.max(least).into()).min(most - margin);
        let (w, h) = (px(w, SMALLEST.0, area.w), px(h, SMALLEST.1, area.h));
        Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h)
    }

    fn close_settings(&self) {
        if self.pages.iter().any(|p| p.holds()) {
            return;
        }
        if let Some(s) = self.views.settings.take() {
            self.garden.take();
            parts::close(s);
            self.leave(Place::Settings);
            self.stage.show_or_hide();
            self.views.moved.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TASKBAR: isize = 1;
    const PANEL: isize = 2;
    const OTHER: isize = 3;

    /// Whether it is still open after each of these windows was in use.
    fn open(before: isize, then: &[isize]) -> Vec<bool> {
        let mut s = Stay::new(before, false);
        then.iter().map(|w| s.goes_on(*w, *w == PANEL)).collect()
    }

    #[test]
    fn it_closes_wherever_the_user_goes() {
        assert_eq!(open(TASKBAR, &[PANEL, OTHER]), [true, false]);
        assert_eq!(open(TASKBAR, &[PANEL, TASKBAR]), [true, false]);
        assert_eq!(open(TASKBAR, &[PANEL, PANEL, 0, OTHER]), [true, true, true, false], "none for a moment");
    }

    #[test]
    fn it_stays_if_windows_does_not_give_it_the_keyboard() {
        assert_eq!(open(OTHER, &[OTHER, OTHER, TASKBAR]), [true, true, false]);
    }
}
