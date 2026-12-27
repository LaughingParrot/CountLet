//! Notes in the notification centre of Windows. They need an entry in the registry that the installer makes.
//! Without it, for example when CountLet is only copied to a folder, CountLet shows its own card.

use super::hub::{tell, News};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::Duration,
};
use windows::{
    core::{implement, w, Interface, Result, BOOL, GUID, HSTRING, PCWSTR},
    Data::Xml::Dom::XmlDocument,
    Foundation::{DateTime, IReference, PropertyValue, TypedEventHandler},
    Win32::{
        Foundation::{CLASS_E_NOAGGREGATION, E_POINTER},
        System::{
            Com::{CoRegisterClassObject, CoRevokeClassObject, IClassFactory, IClassFactory_Impl, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE},
            Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ},
        },
        UI::Notifications::{INotificationActivationCallback, INotificationActivationCallback_Impl, NOTIFICATION_USER_INPUT_DATA},
    },
    UI::Notifications::{NotificationSetting, ToastDismissalReason, ToastNotification, ToastNotificationManager},
};

/// Also in installer/countlet.iss.
const APP: &str = "RushilDharwal.CountLet";
const ENTRY: PCWSTR = w!("Software\\Classes\\AppUserModelId\\RushilDharwal.CountLet");
/// Windows tells this class which button was chosen. Also in installer/countlet.iss.
const CLICKS: GUID = GUID::from_u128(0x6d2f1a54_93c7_4e0a_b1d8_5c7e2f90a3b6);
pub const CLOSED: u8 = 4;
/// From 1601 to 1970, in milliseconds.
const EPOCH: i64 = 11_644_473_600_000;

thread_local! {
    static LISTENING: Cell<Option<u32>> = const { Cell::new(None) };
    /// The note that was shown last with each tag. It tells about its end only as long as it is kept.
    static SHOWN: RefCell<HashMap<String, ToastNotification>> = RefCell::default();
}

/// The answer to a note: the number of a `Button`, 2 for the note itself, or `CLOSED`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub tag: String,
    pub chosen: u8,
}

pub struct Note<'a> {
    /// A new note replaces the older one with the same tag.
    pub tag: &'a str,
    pub title: &'a str,
    pub text: &'a str,
    /// Empty ones are left out.
    pub buttons: [&'a str; 3],
    /// It only goes to the notification centre.
    pub silent: bool,
    /// So long it stays there.
    pub lasts: Duration,
}

/// Whether the installer has introduced CountLet to Windows.
pub fn is_ready() -> bool {
    pretend!(|d| d.notes.borrow().is_some());
    unsafe { RegGetValueW(HKEY_CURRENT_USER, ENTRY, w!("DisplayName"), RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// The user has turned the notes of CountLet off in Windows.
pub fn is_blocked() -> bool {
    pretend!(|d| d.notes_blocked.get());
    let setting = || ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?.Setting();
    is_ready() && setting().is_ok_and(|s| s != NotificationSetting::Enabled)
}

fn escaped(text: &str) -> String {
    let safe = text.chars().filter(|c| !c.is_control());
    safe.fold(String::new(), |mut all, c| {
        match c {
            '&' => all += "&amp;",
            '<' => all += "&lt;",
            '>' => all += "&gt;",
            '"' => all += "&quot;",
            '\'' => all += "&apos;",
            c => all.push(c),
        }
        all
    })
}

fn xml(n: &Note) -> String {
    let tag = escaped(n.tag);
    let button = |(name, i): (&&str, u8)| {
        (!name.is_empty()).then(|| format!("<action content=\"{}\" arguments=\"{tag}:{i}\"/>", escaped(name)))
    };
    let buttons: String = n.buttons.iter().zip([0, 1, 3]).filter_map(button).collect();
    let text = |t: &str| if t.is_empty() { String::new() } else { format!("<text>{}</text>", escaped(t)) };
    format!(
        "<toast launch=\"{tag}:2\"><visual><binding template=\"ToastGeneric\">{}{}</binding></visual>\
         <audio silent=\"true\"/><actions>{buttons}</actions></toast>",
        text(n.title),
        text(n.text)
    )
}

pub fn show(n: &Note) -> Result<()> {
    pretend!(|d| {
        d.notes.borrow_mut().iter_mut().for_each(|all| all.push(n.title.into()));
        d.popped.set(d.popped.get() + u32::from(!n.silent));
        d.note_tags.borrow_mut().push(n.tag.into());
        Ok(())
    });
    listen()?;
    let page = XmlDocument::new()?;
    page.LoadXml(&HSTRING::from(xml(n)))?;
    let toast = ToastNotification::CreateToastNotification(&page)?;
    toast.SetTag(&HSTRING::from(n.tag))?;
    toast.SetSuppressPopup(n.silent)?;
    // The tick of its clock is 100 nanoseconds.
    let end = DateTime { universal_time: (super::clock::utc() + n.lasts.as_millis() as i64 + EPOCH) * 10_000 };
    toast.SetExpirationTime(&PropertyValue::CreateDateTime(end)?.cast::<IReference<DateTime>>()?)?;
    let tag = n.tag.to_owned();
    // It leaves the screen by itself, or the user closes it. Only the second is an answer.
    toast.Dismissed(&TypedEventHandler::new(move |_, why: windows::core::Ref<windows::UI::Notifications::ToastDismissedEventArgs>| {
        if why.as_ref().is_some_and(|w| w.Reason() == Ok(ToastDismissalReason::UserCanceled)) {
            tell(News::Noted(Answer { tag: tag.clone(), chosen: CLOSED }));
        }
        Ok(())
    }))?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?.Show(&toast)?;
    SHOWN.with_borrow_mut(|all| drop(all.insert(n.tag.into(), toast)));
    Ok(())
}

/// Takes back the note with this tag, wherever it is.
pub fn take_back(tag: &str) {
    pretend!(|d| {
        d.note_tags.borrow_mut().retain(|t| t != tag);
    });
    if let Some(toast) = SHOWN.with_borrow_mut(|all| all.remove(tag)) {
        let _ = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP)).and_then(|n| n.Hide(&toast));
    }
}

/// Takes back every note. Their buttons would do nothing once CountLet is closed.
pub fn clear() {
    if let Some(cookie) = LISTENING.take() {
        let _ = unsafe { CoRevokeClassObject(cookie) };
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(APP)));
    }
}

fn read(text: &str) -> Option<Answer> {
    let (tag, chosen) = text.rsplit_once(':')?;
    let chosen = chosen.parse().ok().filter(|n| *n < CLOSED)?;
    Some(Answer { tag: tag.into(), chosen })
}

#[implement(INotificationActivationCallback)]
struct Clicked;

impl INotificationActivationCallback_Impl for Clicked_Impl {
    fn Activate(&self, _: &PCWSTR, chosen: &PCWSTR, _: *const NOTIFICATION_USER_INPUT_DATA, _: u32) -> Result<()> {
        let text = if chosen.is_null() { String::new() } else { unsafe { chosen.to_string() }.unwrap_or_default() };
        if let Some(a) = read(&text) {
            tell(News::Noted(a));
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: windows::core::Ref<windows::core::IUnknown>,
        id: *const GUID,
        out: *mut *mut std::ffi::c_void,
    ) -> Result<()> {
        if out.is_null() || id.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let made: INotificationActivationCallback = Clicked.into();
        unsafe { made.query(id, out) }.ok()
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

/// Hears about the buttons from now on. Only on the interface thread.
fn listen() -> Result<()> {
    if LISTENING.get().is_none() {
        let factory: IClassFactory = Factory.into();
        let cookie = unsafe { CoRegisterClassObject(&CLICKS, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE) }?;
        LISTENING.set(Some(cookie));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, COINIT_MULTITHREADED};

    #[test]
    fn names_cannot_change_the_note() {
        let n = Note { tag: "limit", title: "A & B", text: "\"<x>'\u{7}", buttons: ["", "OK", "No"], silent: false, lasts: Duration::ZERO };
        let x = xml(&n);
        assert!(x.contains("<text>A &amp; B</text><text>&quot;&lt;x&gt;&apos;</text>"), "{x}");
        assert!(x.contains("<actions><action content=\"OK\" arguments=\"limit:1\"/><action content=\"No\" arguments=\"limit:3\"/></actions>"), "{x}");
        XmlDocument::new().unwrap().LoadXml(&HSTRING::from(x)).unwrap();
    }

    #[test]
    fn only_known_answers() {
        assert_eq!(read("limit:1"), Some(Answer { tag: "limit".into(), chosen: 1 }));
        assert_eq!([read(""), read("limit"), read("limit:4"), read("limit:x")], [None, None, None, None]);
    }

    /// The way that Windows itself takes to tell about a click, but without showing anything.
    #[test]
    fn windows_can_reach_the_class() {
        std::thread::spawn(|| unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            listen().unwrap();
            let found: INotificationActivationCallback = CoCreateInstance(&CLICKS, None, CLSCTX_LOCAL_SERVER).unwrap();
            found.Activate(w!("RushilDharwal.CountLet"), w!("limit:1"), &[]).unwrap();
            clear();
        })
        .join()
        .unwrap();
    }
}
