use countlet_core::settings::Theme;
use windows::{
    core::{w, PCWSTR},
    Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD},
};

pub fn is_dark(theme: Theme) -> bool {
    match theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => !uses_light(w!("AppsUseLightTheme")),
    }
}

/// The taskbar has its own setting.
pub fn taskbar_is_light() -> bool {
    uses_light(w!("SystemUsesLightTheme"))
}

fn uses_light(name: PCWSTR) -> bool {
    let (mut value, mut size) = (1u32, 4u32);
    // If the value is missing, Windows itself uses light.
    let _ = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            name,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    value != 0
}
