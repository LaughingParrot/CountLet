//! The windows of the installer and the uninstaller. Inno Setup does the work. It starts CountLet to ask the user, and
//! CountLet starts it once more without windows of its own. If anything here fails, the ordinary windows of Inno Setup come.

use crate::{
    diag,
    win::{dialog, screens, shell, theme, window},
    GoodbyeWindow, Setup, SetupStep, SetupWindow,
};
use countlet_core::{
    feedback::{self, Subject},
    geometry::Rect,
    settings::Theme,
    update::Version,
};
use slint::{winit_030::WinitWindowAccessor, ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    rc::Rc,
    time::{Duration, Instant},
};

/// Inno Setup knows these numbers too.
const FINISHED: i32 = 0;
pub const ORDINARY: i32 = 10;
const LOOK: Duration = Duration::from_millis(100);
/// The uninstaller goes on in a second process, so only what it does can be seen.
const REMOVED_BY: Duration = Duration::from_secs(60);
const LICENCE: &str = "https://github.com/LaughingParrot/CountLet/blob/main/LICENSE";
const QUIET: [&str; 3] = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"];

const REASONS: [&str; 6] = [
    "I don't need it", "I only wanted to try it", "It distracts me",
    "Something doesn't work", "Something is missing", "It needs too much",
];

/// What Inno Setup asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum Job {
    Setup {
        installer: PathBuf,
        folder: PathBuf,
        /// The version that is there now.
        old: Option<Version>,
        /// The user has pressed Install in CountLet already.
        at_once: bool,
    },
    Goodbye { uninstaller: PathBuf },
}

impl Job {
    pub fn of(args: &[String]) -> Option<Job> {
        let whole = |i: usize| args.get(i).map(PathBuf::from).filter(|p| p.is_absolute());
        match args.first()?.as_str() {
            "--setup" => Some(Job::Setup {
                installer: whole(1)?,
                folder: whole(2)?,
                old: args.get(3).and_then(|v| Version::parse(v)),
                at_once: args.iter().skip(4).any(|a| a == "--at-once"),
            }),
            "--goodbye" => Some(Job::Goodbye { uninstaller: whole(1)? }),
            _ => None,
        }
    }

    /// Shows its window until the user is done with it. Gives the exit code for Inno Setup.
    pub fn run(self) -> i32 {
        let done = match self {
            Job::Setup { installer, folder, old, at_once } => setup(installer, folder, old, at_once),
            Job::Goodbye { uninstaller } => goodbye(uninstaller),
        };
        done.unwrap_or(ORDINARY)
    }
}

/// Such as "22 MB".
fn size_text(bytes: u64) -> String {
    format!("{} MB", bytes.div_ceil(1 << 20))
}

/// How far Inno Setup is, as it writes it into a file: a number up to 100.
fn part_in(file: &Path) -> Option<f32> {
    let n: u32 = fs::read_to_string(file).ok()?.trim().parse().ok()?;
    Some(n.min(100) as f32 / 100.0)
}

fn setup_args(folder: &Path, tell: &Path) -> Vec<String> {
    let mut all: Vec<String> = QUIET.map(Into::into).to_vec();
    all.extend([format!("/DIR={}", folder.display()), format!("/TELL={}", tell.display())]);
    all
}

fn removal_args(forget: bool) -> Vec<&'static str> {
    let mut all = QUIET.to_vec();
    all.push("/AFTERFACE=1");
    if forget {
        all.push("/FORGET=1");
    }
    all
}

/// The page where the user can say why. It only opens; nothing is sent.
fn page(reason: usize) -> Option<String> {
    let why = REASONS.get(reason).copied().unwrap_or_default();
    let typed = format!("What would have made you keep CountLet?\n\n\n\nCountLet {}, Windows {}", diag::VERSION, shell::version());
    feedback::address(feedback::SITE?, &Subject::Leaving(why.into()), &typed, "")
}

/// Both windows look and close in the same way.
fn prepare<W: ComponentHandle + 'static>(w: &W)
where
    for<'a> Setup<'a>: slint::Global<'a, W>,
    for<'a> crate::Theme<'a>: slint::Global<'a, W>,
{
    let g = w.global::<Setup>();
    g.set_version(diag::VERSION.into());
    g.set_still(!shell::animations());
    w.global::<crate::Theme>().set_dark(theme::is_dark(Theme::System));
    g.on_leave(leave);
    let weak = w.as_weak();
    w.window().on_close_requested(move || {
        if weak.upgrade().is_some_and(|w| w.global::<Setup>().get_step() == SetupStep::Working) {
            return slint::CloseRequestResponse::KeepWindowShown;
        }
        leave();
        slint::CloseRequestResponse::HideWindow
    });
}

/// In the middle of the main screen. The upper edge moves it.
fn present<W: ComponentHandle + 'static>(w: &W) -> Result<(), slint::PlatformError> {
    w.show()?;
    if let Some(area) = screens::work_areas().first() {
        // Slint makes the window only when its loop runs. Until then the size is the one before display scaling.
        let grown = screens::main_scale() / w.window().scale_factor();
        let size = w.window().size();
        let (x, y) = middle(*area, (size.width as f32 * grown, size.height as f32 * grown));
        w.window().set_position(slint::PhysicalPosition::new(x, y));
    }
    let w = w.as_weak();
    let _ = slint::spawn_local(async move {
        let Some(w) = w.upgrade() else { return };
        if w.window().winit_window().await.is_ok() {
            if let Some(h) = window::handle(w.window()) {
                dialog::move_by_top(h);
            }
        }
    });
    Ok(())
}

/// Where a window of this size starts. A window larger than the area starts at its corner, so its upper edge stays in reach.
fn middle(area: Rect, (w, h): (f32, f32)) -> (i32, i32) {
    (area.x + ((area.w - w.round() as i32) / 2).max(0), area.y + ((area.h - h.round() as i32) / 2).max(0))
}

fn leave() {
    let _ = slint::quit_event_loop();
}

fn setup(installer: PathBuf, folder: PathBuf, old: Option<Version>, at_once: bool) -> Result<i32, slint::PlatformError> {
    let w = SetupWindow::new()?;
    prepare(&w);
    let mine = Version::parse(diag::VERSION);
    w.set_older(old.zip(mine).is_some_and(|(old, mine)| old > mine));
    w.set_old(old.map(|v| v.to_string()).unwrap_or_default().into());
    w.set_folder(folder.display().to_string().into());
    let me = std::env::current_exe().unwrap_or_default();
    w.set_size_text(size_text(fs::metadata(&me).map_or(0, |m| m.len())).into());
    let code = Rc::new(Cell::new(FINISHED));
    let c = code.clone();
    w.on_ordinary(move || {
        c.set(ORDINARY);
        leave();
    });
    w.on_read_licence(|| {
        shell::open(LICENCE);
    });
    w.on_give_star(|| {
        shell::open(feedback::PROJECT);
    });
    let program = folder.join("CountLet.exe");
    w.on_open(move || {
        let _ = Command::new(&program).spawn();
        leave();
    });

    // Inno Setup deletes its folder, where this copy is, and with it the file.
    let tell = me.with_file_name("progress.txt");
    let child: Rc<RefCell<Option<Child>>> = Rc::default();
    let look = Rc::new(Timer::default());
    let weak = w.as_weak();
    w.on_install(move || {
        let Some(w) = weak.upgrade().filter(|w| w.global::<Setup>().get_step() == SetupStep::Ready) else { return };
        let started = Command::new(&installer).args(setup_args(&folder, &tell)).spawn();
        w.global::<Setup>().set_step(if started.is_ok() { SetupStep::Working } else { SetupStep::Failed });
        child.replace(started.ok());
        let (weak, child, timer, tell) = (weak.clone(), child.clone(), Rc::downgrade(&look), tell.clone());
        look.start(TimerMode::Repeated, LOOK, move || {
            let (Some(w), Some(timer)) = (weak.upgrade(), timer.upgrade()) else { return };
            if let Some(part) = part_in(&tell) {
                w.set_part(part);
            }
            let ended = child.borrow_mut().as_mut().map(Child::try_wait);
            match ended {
                Some(Ok(None)) => {}
                Some(Ok(Some(e))) if e.success() => {
                    timer.stop();
                    w.set_part(1.0);
                    w.global::<Setup>().set_step(SetupStep::Done);
                    if at_once {
                        w.invoke_open();
                    } else {
                        w.invoke_finish();
                    }
                }
                _ => {
                    timer.stop();
                    w.global::<Setup>().set_step(SetupStep::Failed);
                }
            }
        });
    });
    present(&w)?;
    if at_once {
        w.invoke_install();
    }
    slint::run_event_loop()?;
    Ok(code.get())
}

fn goodbye(uninstaller: PathBuf) -> Result<i32, slint::PlatformError> {
    let w = GoodbyeWindow::new()?;
    prepare(&w);
    w.set_reasons(rows());
    let weak = w.as_weak();
    w.on_tell(move || {
        let reason = weak.upgrade().and_then(|w| usize::try_from(w.get_reason()).ok()).unwrap_or(usize::MAX);
        if let Some(page) = page(reason) {
            shell::open(&page);
        }
    });
    let file = uninstaller.clone();
    w.on_ordinary(move || {
        let _ = Command::new(&file).arg("/FACE=0").spawn();
        leave();
    });
    let program = uninstaller.with_file_name("CountLet.exe");
    let look = Rc::new(Timer::default());
    let weak = w.as_weak();
    w.on_remove(move || {
        let Some(w) = weak.upgrade().filter(|w| w.global::<Setup>().get_step() == SetupStep::Ready) else { return };
        let started = Command::new(&uninstaller).args(removal_args(w.get_forget())).spawn();
        w.global::<Setup>().set_step(if started.is_ok() { SetupStep::Working } else { SetupStep::Failed });
        let (weak, timer, program, uninstaller) = (weak.clone(), Rc::downgrade(&look), program.clone(), uninstaller.clone());
        let since = Instant::now();
        look.start(TimerMode::Repeated, LOOK, move || {
            let (Some(w), Some(timer)) = (weak.upgrade(), timer.upgrade()) else { return };
            let gone = !program.exists() && !uninstaller.exists();
            if gone || since.elapsed() > REMOVED_BY || w.global::<Setup>().get_step() == SetupStep::Failed {
                timer.stop();
                w.global::<Setup>().set_step(if gone { SetupStep::Done } else { SetupStep::Failed });
            }
        });
    });
    present(&w)?;
    slint::run_event_loop()?;
    Ok(FINISHED)
}

/// Three in a row.
pub fn rows() -> ModelRc<ModelRc<SharedString>> {
    let row = |r: &[&str]| ModelRc::new(VecModel::from(r.iter().map(|t| SharedString::from(*t)).collect::<Vec<_>>()));
    ModelRc::new(VecModel::from(REASONS.chunks(3).map(row).collect::<Vec<_>>()))
}

/// The copy of CountLet that has said goodbye, or was about to.
pub fn tidy() {
    let _ = fs::remove_dir_all(std::env::temp_dir().join("CountLet-goodbye"));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &[&str]) -> Vec<String> {
        text.iter().map(|t| t.to_string()).collect()
    }

    #[test]
    fn a_window_starts_in_the_middle_and_never_above_the_screen() {
        let area = Rect { x: 0, y: 0, w: 1920, h: 1020 };
        assert_eq!(middle(area, (700.0, 675.0)), (610, 172));
        assert_eq!(middle(Rect { x: -1280, y: 40, w: 1280, h: 600 }, (700.0, 675.0)), (-990, 40));
    }

    #[test]
    fn inno_setup_says_what_to_show() {
        let job = Job::of(&args(&["--setup", "C:\\a b\\Setup.exe", "C:\\Programs\\CountLet", "1.3.0", "--at-once"]));
        let (installer, folder) = ("C:\\a b\\Setup.exe".into(), "C:\\Programs\\CountLet".into());
        assert_eq!(job, Some(Job::Setup { installer, folder, old: Version::parse("1.3.0"), at_once: true }));
        let Some(Job::Setup { old, at_once, .. }) = Job::of(&args(&["--setup", "C:\\s.exe", "C:\\c", ""])) else { panic!() };
        assert_eq!((old, at_once), (None, false));
        assert_eq!(Job::of(&args(&["--goodbye", "C:\\c\\unins000.exe"])), Some(Job::Goodbye { uninstaller: "C:\\c\\unins000.exe".into() }));
        for no in [&[][..], &["--setup"], &["--setup", "C:\\s.exe"], &["--setup", "s.exe", "c"], &["--goodbye"], &["--goodbye", "unins000.exe"], &["--quit"]] {
            assert_eq!(Job::of(&args(no)), None, "{no:?}");
        }
    }

    #[test]
    fn progress_is_read_whatever_is_in_the_file() {
        let dir = crate::scratch::folder("face");
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("progress.txt");
        assert_eq!(part_in(&file), None);
        for (text, part) in [("0", Some(0.0)), ("50\r\n", Some(0.5)), ("100", Some(1.0)), ("300", Some(1.0)), ("", None), ("half", None), ("-1", None)] {
            fs::write(&file, text).unwrap();
            assert_eq!(part_in(&file), part, "{text:?}");
        }
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn data_is_deleted_only_if_the_user_says_so() {
        assert!(!removal_args(false).contains(&"/FORGET=1") && removal_args(true).contains(&"/FORGET=1"));
        let all = setup_args(Path::new("C:\\a b"), Path::new("C:\\t\\progress.txt"));
        assert_eq!(all[3..], ["/DIR=C:\\a b", "/TELL=C:\\t\\progress.txt"]);
    }

    #[test]
    fn the_page_has_the_reason_and_nothing_about_the_user() {
        let page = page(3).unwrap();
        assert!(page.starts_with("https://github.com/LaughingParrot/CountLet/issues/new?title=Uninstalled%3A%20Something%20doesn%27t%20work&body="), "{page}");
        assert!(super::page(usize::MAX).unwrap().contains("title=Uninstalled&body="));
        for private in ["USERNAME", "COMPUTERNAME"] {
            let name = std::env::var(private).unwrap_or_default();
            assert!(name.is_empty() || !page.contains(&name), "{private}");
        }
    }
}
