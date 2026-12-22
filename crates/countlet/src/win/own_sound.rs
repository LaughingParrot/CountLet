//! The user's own alert sound: choosing a file, and keeping a copy that Windows can always play.

use super::hub::{tell, News};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::HWND,
        Media::MediaFoundation::*,
        System::Com::*,
        UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, FOS_FILEMUSTEXIST, SIGDN_FILESYSPATH},
    },
};

/// The longest alert. More of the file would never be heard.
const LONGEST_SECS: usize = countlet_core::settings::MAX_ALERT_SECS as usize;
const FILTER: PCWSTR = w!("*.wav;*.mp3;*.m4a;*.aac;*.flac;*.wma;*.ogg;*.opus;*.mp4");
pub const CANNOT_PLAY: &str = "This file cannot be played";
const CANNOT_KEEP: &str = "The sound could not be saved";

/// Asks for a file and copies its sound to `to`. Runs on its own thread, because the dialog would
/// otherwise stop the timer; `News::OwnSound` brings the result. Nothing chosen is `Ok(None)`.
pub fn choose(owner: HWND, to: PathBuf) -> bool {
    let owner = owner.0 as usize;
    let work = move || {
        let _com = Com::start(COINIT_APARTMENTTHREADED);
        let result = match ask(HWND(owner as *mut _)) {
            None => Ok(None),
            Some(file) => copy(&file, &to).map(|()| Some(name_of(&file))),
        };
        tell(News::OwnSound(result));
    };
    std::thread::Builder::new().spawn(work).is_ok()
}

fn name_of(file: &Path) -> String {
    file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

struct Com(bool);

impl Com {
    fn start(kind: COINIT) -> Self {
        Com(unsafe { CoInitializeEx(None, kind) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn ask(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let types = [
            COMDLG_FILTERSPEC { pszName: w!("Sounds"), pszSpec: FILTER },
            COMDLG_FILTERSPEC { pszName: w!("All files"), pszSpec: w!("*.*") },
        ];
        let _ = dialog.SetFileTypes(&types);
        let _ = dialog.SetTitle(w!("Choose an alert sound"));
        let _ = dialog.SetOptions(dialog.GetOptions().unwrap_or_default() | FOS_FILEMUSTEXIST);
        // Also fails when the user cancels.
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0 as *const _));
        text.ok().map(PathBuf::from)
    }
}

/// Writes the start of any sound or video file as a plain wave file. The old copy stays if this fails.
pub fn copy(from: &Path, to: &Path) -> Result<(), &'static str> {
    let wave = read(from).ok().flatten().ok_or(CANNOT_PLAY)?;
    let new = to.with_extension("new.wav");
    let keep = || {
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(&new, &wave)?;
        fs::rename(&new, to)
    };
    keep().map_err(|_: std::io::Error| {
        let _ = fs::remove_file(&new);
        CANNOT_KEEP
    })
}

struct Media;

impl Media {
    fn start() -> windows::core::Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE) }?;
        Ok(Media)
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        let _ = unsafe { MFShutdown() };
    }
}

/// `None` when the file holds no sound.
fn read(from: &Path) -> windows::core::Result<Option<Vec<u8>>> {
    let _com = Com::start(COINIT_MULTITHREADED);
    let _media = Media::start()?;
    let first = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(from.as_os_str()), None)?;
        reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
        reader.SetStreamSelection(first, true)?;
        let plain = MFCreateMediaType()?;
        plain.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        plain.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        plain.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        reader.SetCurrentMediaType(first, None, &plain)?;
        let kind = reader.GetCurrentMediaType(first)?;
        let rate = kind.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?;
        let channels = kind.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)?;
        if rate == 0 || !(1..=32).contains(&channels) {
            return Ok(None);
        }
        let enough = (rate as usize).saturating_mul(channels as usize * 2 * LONGEST_SECS);
        let mut data: Vec<u8> = Vec::new();
        while data.len() < enough {
            let (mut flags, mut sample) = (0, None);
            reader.ReadSample(first, 0, None, Some(&mut flags), None, Some(&mut sample))?;
            if let Some(s) = sample {
                let buffer = s.ConvertToContiguousBuffer()?;
                let (mut start, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut start, None, Some(&mut len))?;
                if !start.is_null() {
                    data.extend_from_slice(std::slice::from_raw_parts(start, len as usize));
                }
                buffer.Unlock()?;
            }
            // The format cannot change half-way in a wave file.
            let stop = MF_SOURCE_READERF_ENDOFSTREAM.0
                | MF_SOURCE_READERF_ERROR.0
                | MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0;
            if flags & stop as u32 != 0 {
                break;
            }
        }
        data.truncate(enough);
        Ok(wave_file(&data, rate, channels as usize))
    }
}

/// 16-bit samples as a wave file with one or two channels. Further channels are left out.
fn wave_file(data: &[u8], rate: u32, channels: usize) -> Option<Vec<u8>> {
    let frame = channels.checked_mul(2).filter(|f| *f > 0)?;
    let kept = channels.min(2) * 2;
    let sound: Vec<u8> = data.chunks_exact(frame).flat_map(|f| &f[..kept]).copied().collect();
    if sound.is_empty() {
        return None;
    }
    let size = u32::try_from(sound.len()).ok()?;
    let mut file = Vec::with_capacity(sound.len() + 44);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&size.checked_add(36)?.to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&(kept as u16 / 2).to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&rate.checked_mul(kept as u32)?.to_le_bytes());
    file.extend_from_slice(&(kept as u16).to_le_bytes());
    file.extend_from_slice(&16u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&size.to_le_bytes());
    file.extend_from_slice(&sound);
    Some(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("countlet-sound-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tone(rate: u32, channels: usize, secs: f32) -> Vec<u8> {
        let frames = (rate as f32 * secs) as usize;
        let sample = |i: usize| (((i / channels) as f32 * 0.2).sin() * 9000.0) as i16;
        (0..frames * channels).flat_map(|i| sample(i).to_le_bytes()).collect()
    }

    /// Rate, channels and seconds of a plain wave file.
    fn about(file: &Path) -> (u32, u16, f32) {
        let b = fs::read(file).unwrap();
        let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        assert_eq!((&b[..4], &b[8..16], &b[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!((u32_at(4) as usize, u32_at(40) as usize), (b.len() - 8, b.len() - 44));
        (u32_at(24), u16::from_le_bytes([b[22], b[23]]), (b.len() - 44) as f32 / u32_at(28) as f32)
    }

    #[test]
    fn copies_a_sound_and_cuts_a_long_one() {
        let dir = folder("copy");
        let to = dir.join("new folder").join("own.wav");
        for (rate, channels, secs, want) in [(44_100, 2, 0.5, 0.5), (8_000, 1, 40.0, 30.0), (48_000, 1, 0.05, 0.05)] {
            let from = dir.join("héllo टेस्ट # 100%.wav");
            fs::write(&from, wave_file(&tone(rate, channels, secs), rate, channels).unwrap()).unwrap();
            assert_eq!(copy(&from, &to), Ok(()));
            let (r, c, s) = about(&to);
            assert_eq!((r, c as usize), (rate, channels));
            assert!((s - want).abs() < 0.03, "{s} instead of {want}");
        }
    }

    #[test]
    fn copies_a_windows_sound() {
        let to = folder("windows").join("own.wav");
        let from = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("Media").join("Alarm01.wav");
        assert_eq!(copy(&from, &to), Ok(()));
        assert!(about(&to).2 > 1.0);
    }

    #[test]
    fn a_useless_file_is_refused_and_the_old_copy_stays() {
        let dir = folder("bad");
        let to = dir.join("own.wav");
        fs::write(&to, "old").unwrap();
        let good = wave_file(&tone(8000, 1, 0.2), 8000, 1).unwrap();
        for (name, bytes) in [
            ("empty.wav", &b""[..]),
            ("text.mp3", b"This is not a sound at all."),
            ("header-only.wav", &good[..44]),
            ("half-header.wav", &good[..20]),
            ("zeros.flac", &[0; 5000]),
        ] {
            fs::write(dir.join(name), bytes).unwrap();
            assert_eq!(copy(&dir.join(name), &to), Err(CANNOT_PLAY), "{name}");
        }
        assert_eq!(copy(&dir.join("missing.wav"), &to), Err(CANNOT_PLAY));
        assert_eq!(copy(&dir, &to), Err(CANNOT_PLAY));
        assert_eq!(fs::read_to_string(&to).unwrap(), "old");
        // Nowhere to write: `own.wav` is a file here, not a folder.
        fs::write(dir.join("good.wav"), &good).unwrap();
        assert_eq!(copy(&dir.join("good.wav"), &to.join("own.wav")), Err(CANNOT_KEEP));
    }

    #[test]
    fn keeps_two_channels_at_most() {
        let six: Vec<u8> = (0..24).collect();
        let file = wave_file(&six, 48_000, 6).unwrap();
        assert_eq!(&file[44..], [0, 1, 2, 3, 12, 13, 14, 15]);
        assert_eq!(wave_file(&[], 48_000, 2), None);
        assert_eq!(wave_file(&[1, 2, 3], 48_000, 2), None);
        assert_eq!(wave_file(&six, 48_000, 0), None);
    }
}
