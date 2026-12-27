//! Which apps use a camera, as Windows tells it. CountLet never opens a camera and never gets a picture.

use std::{
    ffi::c_void,
    mem::{replace, transmute},
    ptr::null_mut,
    sync::{Arc, Mutex, PoisonError},
};
use windows::{
    core::{implement, s, w, Error, Interface, Ref, Result, HRESULT, PCSTR, PCWSTR},
    Win32::{
        Media::MediaFoundation::{
            IMFSensorActivitiesReport, IMFSensorActivitiesReportCallback, IMFSensorActivitiesReportCallback_Impl, IMFSensorActivityMonitor,
            MFSTARTUP_LITE, MF_VERSION,
        },
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
            RemoteDesktop::ProcessIdToSessionId,
        },
    },
};

type Users = Arc<Mutex<Vec<u32>>>;

/// Hears of every change, as long as it lives.
pub struct Camera {
    monitor: IMFSensorActivityMonitor,
    users: Users,
}

impl Camera {
    /// `changed` is told on a thread of Windows.
    pub fn watch(changed: impl Fn() + Send + Sync + 'static) -> Result<Camera> {
        let users = Users::default();
        let told: IMFSensorActivitiesReportCallback = Told { users: users.clone(), changed: Box::new(changed) }.into();
        let monitor = unsafe { monitor(&told) }?;
        unsafe { monitor.Start() }?;
        Ok(Camera { monitor, users })
    }

    /// The numbers of the programs that get pictures now.
    pub fn users(&self) -> Vec<u32> {
        self.users.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        let _ = unsafe { self.monitor.Stop() };
    }
}

/// Windows tells it only to those who have started its media library. The small way needs no thread of its own.
/// Some editions of Windows have no such library. CountLet must start there too, so it is not linked to it.
unsafe fn monitor(told: &IMFSensorActivitiesReportCallback) -> Result<IMFSensorActivityMonitor> {
    type Create = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
    type Start = unsafe extern "system" fn(u32, u32) -> HRESULT;
    let start: Start = transmute(function(w!("mfplat.dll"), s!("MFStartup"))?);
    start(MF_VERSION, MFSTARTUP_LITE).ok()?;
    let create: Create = transmute(function(w!("mfsensorgroup.dll"), s!("MFCreateSensorActivityMonitor"))?);
    let mut made = null_mut();
    create(told.as_raw(), &mut made).ok()?;
    Ok(IMFSensorActivityMonitor::from_raw(made))
}

/// The library stays, because its answers come at any time.
unsafe fn function(library: PCWSTR, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
    GetProcAddress(LoadLibraryExW(library, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?, name).ok_or_else(Error::from_thread)
}

#[implement(IMFSensorActivitiesReportCallback)]
struct Told {
    users: Users,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl IMFSensorActivitiesReportCallback_Impl for Told_Impl {
    fn OnActivitiesReport(&self, report: Ref<IMFSensorActivitiesReport>) -> Result<()> {
        let now = unsafe { users_in(report.ok()?) }?;
        let before = replace(&mut *self.users.lock().unwrap_or_else(PoisonError::into_inner), now.clone());
        if before != now {
            (self.changed)();
        }
        Ok(())
    }
}

unsafe fn users_in(report: &IMFSensorActivitiesReport) -> Result<Vec<u32>> {
    let mut found = Vec::new();
    for c in 0..report.GetCount()? {
        let camera = report.GetActivityReport(c)?;
        for p in 0..camera.GetProcessCount()? {
            let user = camera.GetProcessActivity(p)?;
            if user.GetStreamingState()?.as_bool() {
                found.push(user.GetProcessId()?);
            }
        }
    }
    found.retain(|pid| !is_service(*pid));
    found.sort_unstable();
    found.dedup();
    Ok(found)
}

/// Windows itself looks through a camera too, for example to recognise a face when somebody signs in. Its services run in
/// a session of their own, and most of them don't even tell that.
fn is_service(pid: u32) -> bool {
    let mut session = 0;
    unsafe { ProcessIdToSessionId(pid, &mut session) }.is_err() || session == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::com::Com;
    use std::{sync::mpsc::channel, time::Duration};

    /// Also on a computer without a camera.
    #[test]
    fn asking_opens_no_camera_and_never_fails() {
        let _com = Com::shared();
        let (send, news) = channel();
        let c = Camera::watch(move || send.send(()).unwrap_or_default()).unwrap();
        let _ = news.recv_timeout(Duration::from_millis(500));
        assert!(!c.users().contains(&std::process::id()));
        eprintln!("{} programs use a camera", c.users().len());
    }

    #[test]
    fn windows_itself_is_no_call() {
        assert!(is_service(4) && !is_service(std::process::id()));
    }
}
