//! Plain sound in memory: 16-bit samples as in a wave file.

use std::time::Duration;

/// So long before its end a cut sound grows quiet, because a sudden end clicks.
const FADE: Duration = Duration::from_millis(60);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wave {
    pub rate: u32,
    pub channels: u16,
    /// The channels take turns.
    pub samples: Vec<i16>,
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

impl Wave {
    pub const RATES: std::ops::RangeInclusive<u32> = 1000..=400_000;

    /// Nothing if the file is damaged or keeps its sound in another way than 16-bit samples.
    pub fn read(file: &[u8]) -> Option<Wave> {
        if file.get(..4)? != b"RIFF" || file.get(8..12)? != b"WAVE" {
            return None;
        }
        let (mut at, mut kind) = (12, None);
        loop {
            let (name, size) = (file.get(at..at + 4)?, number(file, at + 4)? as usize);
            let part = &file[at + 8..file.len().min((at + 8).checked_add(size)?)];
            match (name, kind) {
                (b"fmt ", _) => {
                    let short = |i: usize| Some(u16::from_le_bytes(part.get(i..i + 2)?.try_into().ok()?));
                    // The last kind of plain samples is told in a longer way.
                    let plain = short(0)? == 1 || short(0)? == 0xFFFE && short(24)? == 1;
                    let (channels, rate) = (short(2)?, number(part, 4)?);
                    if !plain || short(14)? != 16 || !(1..=8).contains(&channels) || !Self::RATES.contains(&rate) {
                        return None;
                    }
                    kind = Some((channels, rate));
                }
                (b"data", Some((channels, rate))) => {
                    let whole = part.len() / 2 / usize::from(channels) * usize::from(channels);
                    let samples: Vec<_> = part.as_chunks::<2>().0.iter().take(whole).map(|b| i16::from_le_bytes(*b)).collect();
                    return (!samples.is_empty()).then_some(Wave { rate, channels, samples });
                }
                _ => {}
            }
            // Every part begins at an even place.
            at = (at + 8).checked_add(size)?.checked_add(size % 2)?;
        }
    }

    pub fn to_file(&self) -> Vec<u8> {
        let (size, frame) = (self.samples.len() as u32 * 2, self.channels * 2);
        let mut file = Vec::with_capacity(self.samples.len() * 2 + 44);
        file.extend_from_slice(b"RIFF");
        file.extend_from_slice(&(size + 36).to_le_bytes());
        file.extend_from_slice(b"WAVEfmt ");
        file.extend_from_slice(&16u32.to_le_bytes());
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&self.channels.to_le_bytes());
        file.extend_from_slice(&self.rate.to_le_bytes());
        file.extend_from_slice(&(self.rate * u32::from(frame)).to_le_bytes());
        file.extend_from_slice(&frame.to_le_bytes());
        file.extend_from_slice(&16u16.to_le_bytes());
        file.extend_from_slice(b"data");
        file.extend_from_slice(&size.to_le_bytes());
        self.samples.iter().for_each(|s| file.extend_from_slice(&s.to_le_bytes()));
        file
    }

    pub fn length(&self) -> Duration {
        Duration::from_secs_f64((self.samples.len() / usize::from(self.channels)) as f64 / f64::from(self.rate))
    }

    /// How many samples of all channels belong to this time.
    fn count(&self, time: Duration) -> usize {
        (time.as_secs_f64() * f64::from(self.rate)) as usize * usize::from(self.channels)
    }

    /// 100 is as it was recorded. The ear hears half of the way as about half as loud.
    pub fn at_volume(mut self, percent: u8) -> Wave {
        if percent < 100 {
            let part = (f32::from(percent) / 100.0).powi(2);
            self.samples.iter_mut().for_each(|s| *s = (f32::from(*s) * part) as i16);
        }
        self
    }

    /// No longer than this.
    pub fn up_to(mut self, time: Duration) -> Wave {
        let most = self.count(time).max(self.channels.into());
        if self.samples.len() > most {
            self.samples.truncate(most);
            let fade = self.count(FADE).min(most);
            let channels = usize::from(self.channels);
            for (i, s) in self.samples[most - fade..].iter_mut().enumerate() {
                *s = (f32::from(*s) * (1.0 - (i / channels * channels) as f32 / fade as f32)) as i16;
            }
        }
        self
    }

    /// Played again and again as often as it fits as a whole, but at least once. One that is too long is cut.
    pub fn repeated(self, time: Duration) -> Wave {
        let most = self.count(time);
        if self.samples.len() > most {
            return self.up_to(time);
        }
        let times = most / self.samples.len();
        Wave { samples: self.samples.repeat(times), ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(channels: u16, samples: Vec<i16>) -> Wave {
        Wave { rate: 1000, channels, samples }
    }

    const SECOND: Duration = Duration::from_secs(1);

    #[test]
    fn a_file_is_read_as_it_was_written() {
        let w = wave(2, vec![1, -2, i16::MAX, i16::MIN]);
        let file = w.to_file();
        assert_eq!(Wave::read(&file), Some(w.clone()));
        // Other parts may come first, also one with an odd size.
        let mut other = file[..12].to_vec();
        other.extend_from_slice(b"LIST\x03\0\0\0abc\0");
        other.extend_from_slice(&file[12..]);
        assert_eq!(Wave::read(&other), Some(w.clone()));
        // Half a file still has the sound up to there, in whole pairs.
        assert_eq!(Wave::read(&file[..file.len() - 1]).unwrap().samples, [1, -2]);
    }

    #[test]
    fn damaged_files_are_refused_and_never_crash() {
        let file = wave(1, vec![5; 20]).to_file();
        for len in 0..46 {
            assert_eq!(Wave::read(&file[..len]), None, "{len}");
        }
        for at in 0..44 {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut bad = file.clone();
                bad[at] = value;
                Wave::read(&bad);
            }
        }
    }

    #[test]
    fn the_volume_only_makes_it_quieter() {
        let w = wave(1, vec![10_000, -10_000]);
        assert_eq!(w.clone().at_volume(100), w);
        assert_eq!(w.clone().at_volume(200), w);
        assert_eq!(w.clone().at_volume(50).samples, [2500, -2500]);
        assert_eq!(w.at_volume(0).samples, [0, 0]);
    }

    #[test]
    fn a_short_sound_repeats_and_never_ends_in_the_middle() {
        let w = wave(1, vec![1000; 400]);
        assert_eq!(w.clone().repeated(SECOND).samples.len(), 800);
        assert_eq!(w.clone().repeated(Duration::from_millis(400)), w);
        let long = wave(2, vec![1000; 5000]).repeated(SECOND);
        assert_eq!((long.length(), long.samples[0], *long.samples.last().unwrap() < 50), (SECOND, 1000, true));
        assert_eq!(w.clone().up_to(SECOND), w);
        assert_eq!(w.up_to(Duration::ZERO).samples.len(), 1);
    }
}
