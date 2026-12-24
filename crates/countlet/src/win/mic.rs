//! Whether an app is using the microphone, which means a call. It never listens.

use super::audible::{runs, sessions};
use windows::Win32::Media::Audio::eCapture;

/// Asks the sound system of Windows, on a thread with COM. Which app it is stays unknown to the rest of CountLet.
/// Windows also notes this in the registry for its privacy page, but not in every version.
pub fn is_in_use() -> bool {
    pretend!(|d| d.in_call.get());
    sessions(eCapture).is_ok_and(|all| all.iter().any(runs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        Media::Audio::{eConsole, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED},
        System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED},
    };

    /// Windows 11 build 26300 no longer notes it in the registry, so only a real microphone tells whether this works.
    #[test]
    #[ignore = "opens the microphone, but reads no sound from it"]
    fn a_microphone_in_use_is_found() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
            assert!(!is_in_use(), "another app uses the microphone, so this cannot be tested now");
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
            let microphone = devices.GetDefaultAudioEndpoint(eCapture, eConsole).unwrap();
            let stream: IAudioClient = microphone.Activate(CLSCTX_ALL, None).unwrap();
            let format = stream.GetMixFormat().unwrap();
            stream.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 10_000_000, 0, format, None).unwrap();
            CoTaskMemFree(Some(format.cast()));
            assert!(!is_in_use(), "it is open but does not run");
            stream.Start().unwrap();
            assert!(is_in_use());
            stream.Stop().unwrap();
            assert!(!is_in_use());
        }
    }

    /// Also on a computer without a microphone or without sound.
    #[test]
    fn asking_never_fails() {
        is_in_use();
    }
}
