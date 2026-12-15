//! Text spoken by Windows' own voices (Windows.Media.SpeechSynthesis),
//! as PCM: an Auracast receiver says the channel it plays.

use windows::Media::SpeechSynthesis::SpeechSynthesizer;
use windows::Storage::Streams::DataReader;
use windows::core::HSTRING;

/// Mono 16-bit PCM and its sample rate
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Speech {
    pub samples: Vec<i16>,
    pub rate: u32,
}

/// `text` spoken by a voice of `lang` ("ru", "pt-BR"; the first voice of
/// its language, else Windows' default voice). Err: why not (no voices,
/// a format other than 16-bit PCM).
pub fn speak(text: &str, lang: &str) -> Result<Speech, String> {
    crate::com::keep_mta();
    let e = |what: &str, err: windows::core::Error| format!("{what}: {err}");
    let synth = SpeechSynthesizer::new().map_err(|err| e("no speech synthesis", err))?;
    let prefix = lang.split('-').next().unwrap_or(lang).to_ascii_lowercase();
    if let Ok(voices) = SpeechSynthesizer::AllVoices() {
        let exact = voices.into_iter().find(|v| v.Language().is_ok_and(|l| l.to_string().eq_ignore_ascii_case(lang)));
        let voice = exact.or_else(|| {
            SpeechSynthesizer::AllVoices().ok().and_then(|all| {
                all.into_iter()
                    .find(|v| v.Language().is_ok_and(|l| l.to_string().to_ascii_lowercase().starts_with(&prefix)))
            })
        });
        if let Some(v) = voice {
            let _ = synth.SetVoice(&v);
        }
    }
    let stream = synth
        .SynthesizeTextToStreamAsync(&HSTRING::from(text))
        .and_then(|op| op.join())
        .map_err(|err| e("speech not made", err))?;
    let size = u32::try_from(stream.Size().map_err(|err| e("speech size", err))?).map_err(|_| "speech too long")?;
    let input = stream.GetInputStreamAt(0).map_err(|err| e("speech stream", err))?;
    let reader = DataReader::CreateDataReader(&input).map_err(|err| e("speech reader", err))?;
    reader.LoadAsync(size).and_then(|op| op.join()).map_err(|err| e("speech not read", err))?;
    let mut wav = vec![0u8; size as usize];
    reader.ReadBytes(&mut wav).map_err(|err| e("speech not read", err))?;
    parse_wav(&wav)
}

/// The samples of a RIFF WAVE file of 16-bit PCM (more channels: the
/// first one)
pub fn parse_wav(wav: &[u8]) -> Result<Speech, String> {
    if wav.len() < 12 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err("not a WAVE file".into());
    }
    let u16_at = |i: usize| u16::from_le_bytes([wav[i], wav[i + 1]]);
    let u32_at = |i: usize| u32::from_le_bytes([wav[i], wav[i + 1], wav[i + 2], wav[i + 3]]);
    let mut at = 12;
    let mut format: Option<(u16, u16, u32, u16)> = None;
    while at + 8 <= wav.len() {
        let id = &wav[at..at + 4];
        let len = u32_at(at + 4) as usize;
        let body = at + 8;
        let end = body.saturating_add(len).min(wav.len());
        if id == b"fmt " && len >= 16 && body + 16 <= wav.len() {
            format = Some((u16_at(body), u16_at(body + 2), u32_at(body + 4), u16_at(body + 14)));
        } else if id == b"data" {
            let (tag, channels, rate, bits) = format.ok_or("no format before the data")?;
            // 1: PCM; 0xFFFE: extensible (PCM here)
            if !(tag == 1 || tag == 0xFFFE) || bits != 16 || channels == 0 {
                return Err(format!("not 16-bit PCM (format {tag}, {bits} bits)"));
            }
            let step = 2 * usize::from(channels);
            let samples = wav[body..end].chunks_exact(step).map(|f| i16::from_le_bytes([f[0], f[1]])).collect();
            return Ok(Speech { samples, rate });
        }
        // Chunks are padded to an even length
        at = body.saturating_add(len + (len & 1));
    }
    Err("no data in the WAVE file".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(channels: u16, rate: u32, frames: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = frames.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut v = b"RIFF".to_vec();
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        v.extend_from_slice(&(2 * channels).to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(&data);
        v
    }

    #[test]
    fn a_wave_file_gives_its_first_channel() {
        assert_eq!(parse_wav(&wav(1, 16000, &[1, -2, 3])).unwrap(), Speech { samples: vec![1, -2, 3], rate: 16000 });
        assert_eq!(parse_wav(&wav(2, 22050, &[1, 9, -2, 9])).unwrap(), Speech { samples: vec![1, -2], rate: 22050 });
        assert!(parse_wav(b"RIFX0000WAVE").is_err());
    }
}
