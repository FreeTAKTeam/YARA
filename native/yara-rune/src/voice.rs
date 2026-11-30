//! Voice messages (LXMF field 7, `[audio mode, bytes]`): decoding, encoding, playing and recording,
//! with the same modes Sideband and MeshChat use. Codec2 is raw frames at 8 kHz; Opus is an Ogg file.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const CODEC2_1200: u8 = 0x04;
pub const CODEC2_3200: u8 = 0x09;
pub const OPUS_OGG: u8 = 0x10;

/// Mono samples in -1.0..=1.0 at `rate` Hz.
#[derive(Debug)]
pub struct Clip {
    pub pcm: Vec<f32>,
    pub rate: u32,
}

impl Clip {
    pub fn seconds(&self) -> f64 {
        self.pcm.len() as f64 / self.rate as f64
    }
}

/// The Codec2 mode of an LXMF audio mode (700C, 450 and 450PWB are not in the Rust codec).
fn codec2_mode(mode: u8) -> Option<codec2::Codec2Mode> {
    use codec2::Codec2Mode::*;
    Some(match mode {
        0x04 => MODE_1200,
        0x05 => MODE_1300,
        0x06 => MODE_1400,
        0x07 => MODE_1600,
        0x08 => MODE_2400,
        0x09 => MODE_3200,
        _ => return None,
    })
}

pub fn can_play(mode: u8) -> bool {
    mode == OPUS_OGG || codec2_mode(mode).is_some()
}

pub fn decode(mode: u8, bytes: &[u8]) -> Result<Clip, String> {
    if mode == OPUS_OGG {
        return decode_opus(bytes).map_err(|e| format!("This Opus voice message could not be decoded: {e}"));
    }
    let m = codec2_mode(mode).ok_or(format!("Unsupported audio (mode {mode})"))?;
    let mut c2 = codec2::Codec2::new(m);
    let (n, frame) = (c2.samples_per_frame(), c2.bits_per_frame().div_ceil(8));
    let mut pcm = Vec::with_capacity(bytes.len() / frame * n);
    let mut out = vec![0i16; n];
    for bits in bytes.chunks_exact(frame) {
        c2.decode(&mut out, bits);
        pcm.extend(out.iter().map(|&s| s as f32 / 32768.0));
    }
    Ok(Clip { pcm, rate: 8000 })
}

fn decode_opus(bytes: &[u8]) -> opus_pure::Result<Clip> {
    use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};
    let mut reader = OggOpusReader::new(std::io::Cursor::new(bytes))?;
    let channels = reader.head().channel_count as usize;
    let mut decoder = reader.head().decoder(48_000)?;
    let mut trim = Trim::new(reader.head(), 48_000, channels)?;
    let mut block = vec![0.0f32; MAX_PACKET_SAMPLES * channels];
    let mut pcm = Vec::new();
    for packet in reader.packets() {
        let packet = packet?;
        let n = decoder.decode(&packet.data, MAX_PACKET_SAMPLES, &mut block)?;
        for f in trim.keep(&packet, &block[..n * channels]).chunks(channels) {
            pcm.push(f.iter().sum::<f32>() / channels as f32);
        }
    }
    Ok(Clip { pcm, rate: 48_000 })
}

/// Encodes a recording for sending: Codec2 frames, or a mono 24 kb/s Opus voice file.
pub fn encode(mode: u8, clip: &Clip) -> Result<Vec<u8>, String> {
    if mode == OPUS_OGG {
        return encode_opus(&resample(&clip.pcm, clip.rate, 48_000)).map_err(|e| format!("Opus encoding failed: {e}"));
    }
    let m = codec2_mode(mode).ok_or(format!("Unsupported audio (mode {mode})"))?;
    let mut c2 = codec2::Codec2::new(m);
    let (n, frame) = (c2.samples_per_frame(), c2.bits_per_frame().div_ceil(8));
    let pcm: Vec<i16> = resample(&clip.pcm, clip.rate, 8000).iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
    let mut out = Vec::with_capacity(pcm.len() / n * frame);
    let mut bits = vec![0u8; frame];
    for speech in pcm.chunks(n) {
        let mut block = speech.to_vec();
        block.resize(n, 0);
        c2.encode(&mut bits, &block);
        out.extend_from_slice(&bits);
    }
    Ok(out)
}

/// opus-pure's gapless recipe: pad to whole frames and mark where the audio ends.
fn encode_opus(pcm: &[f32]) -> opus_pure::Result<Vec<u8>> {
    use opus_pure::{Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead};
    let frame = 960;
    let mut encoder = OpusEncoder::new(48_000, 1, Application::Voip)?;
    encoder.bitrate_bps = 24_000;
    let head = OpusHead::for_encoder(&encoder, 48_000);
    let frames = (pcm.len() + head.pre_skip as usize).div_ceil(frame).max(1);
    let final_granule = u64::from(head.pre_skip) + pcm.len() as u64;
    let mut out = Vec::new();
    let mut writer = OggOpusWriter::new(&mut out, head)?;
    let (mut packet, mut block) = (vec![0u8; MAX_PACKET_BYTES], vec![0.0f32; frame]);
    for i in 0..frames {
        let (start, end) = ((i * frame).min(pcm.len()), ((i + 1) * frame).min(pcm.len()));
        block[..end - start].copy_from_slice(&pcm[start..end]);
        block[end - start..].fill(0.0);
        let n = encoder.encode(&block, frame, &mut packet)?;
        if i + 1 == frames {
            let duration = final_granule.saturating_sub(writer.granule() as u64);
            writer.write_packet_with_duration(&packet[..n], duration as u32)?;
        } else {
            writer.write_packet(&packet[..n])?;
        }
    }
    writer.finish()?;
    Ok(out)
}

/// Linear resampling: plenty for speech, and the codecs band-limit it anyway.
pub fn resample(pcm: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || pcm.is_empty() {
        return pcm.to_vec();
    }
    let step = from as f64 / to as f64;
    let n = (pcm.len() as f64 / step) as usize;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let (j, t) = (x as usize, (x.fract()) as f32);
            let a = pcm[j.min(pcm.len() - 1)];
            a + (pcm[(j + 1).min(pcm.len() - 1)] - a) * t
        })
        .collect()
}

fn audio_error(e: impl std::fmt::Display) -> String {
    format!("No sound device could be used: {e}")
}

/// A clip playing on the default output; dropping it stops the sound.
pub struct Playback {
    _stream: cpal::Stream,
    pos: Arc<AtomicUsize>,
    len: usize,
}

impl Playback {
    pub fn done(&self) -> bool {
        self.pos.load(Ordering::Relaxed) >= self.len
    }
}

pub fn play(clip: &Clip) -> Result<Playback, String> {
    let device = cpal::default_host().default_output_device().ok_or_else(|| audio_error("no output device"))?;
    let supported = device.default_output_config().map_err(audio_error)?;
    let config: cpal::StreamConfig = supported.config();
    let pcm = Arc::new(resample(&clip.pcm, clip.rate, config.sample_rate));
    let (pos, len) = (Arc::new(AtomicUsize::new(0)), pcm.len());
    macro_rules! build {
        ($t:ty) => {{
            let (pcm, pos, ch) = (pcm.clone(), pos.clone(), config.channels as usize);
            device.build_output_stream(
                config.clone(),
                move |out: &mut [$t], _: &cpal::OutputCallbackInfo| {
                    let mut i = pos.load(Ordering::Relaxed);
                    for frame in out.chunks_mut(ch) {
                        let v = pcm.get(i).copied().unwrap_or(0.0);
                        frame.fill(<$t as cpal::FromSample<f32>>::from_sample_(v));
                        i += 1;
                    }
                    pos.store(i, Ordering::Relaxed);
                },
                |e| eprintln!("yara-rune: audio output: {e}"),
                None,
            )
        }};
    }
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build!(f32),
        cpal::SampleFormat::I16 => build!(i16),
        cpal::SampleFormat::U16 => build!(u16),
        cpal::SampleFormat::I32 => build!(i32),
        f => return Err(audio_error(format!("unsupported sample format {f}"))),
    }
    .map_err(audio_error)?;
    stream.play().map_err(audio_error)?;
    Ok(Playback { _stream: stream, pos, len })
}

/// The default microphone, captured as mono until `finish`.
pub struct Recording {
    _stream: cpal::Stream,
    pcm: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    failed: Arc<AtomicBool>,
}

pub fn record() -> Result<Recording, String> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| audio_error("no microphone"))?;
    let supported = device.default_input_config().map_err(audio_error)?;
    let config: cpal::StreamConfig = supported.config();
    let pcm = Arc::new(Mutex::new(Vec::new()));
    let failed = Arc::new(AtomicBool::new(false));
    macro_rules! build {
        ($t:ty) => {{
            let (pcm, ch, failed) = (pcm.clone(), config.channels as usize, failed.clone());
            device.build_input_stream(
                config.clone(),
                move |data: &[$t], _: &cpal::InputCallbackInfo| {
                    let mut buf = pcm.lock().unwrap_or_else(|e| e.into_inner());
                    for f in data.chunks(ch) {
                        buf.push(f.iter().map(|&s| <f32 as cpal::FromSample<$t>>::from_sample_(s)).sum::<f32>() / ch as f32);
                    }
                },
                move |e| {
                    eprintln!("yara-rune: microphone: {e}");
                    failed.store(true, Ordering::Relaxed);
                },
                None,
            )
        }};
    }
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build!(f32),
        cpal::SampleFormat::I16 => build!(i16),
        cpal::SampleFormat::U16 => build!(u16),
        cpal::SampleFormat::I32 => build!(i32),
        f => return Err(audio_error(format!("unsupported sample format {f}"))),
    }
    .map_err(audio_error)?;
    stream.play().map_err(audio_error)?;
    Ok(Recording { _stream: stream, pcm, rate: config.sample_rate, failed })
}

impl Recording {
    pub fn seconds(&self) -> f64 {
        self.pcm.lock().map_or(0, |b| b.len()) as f64 / self.rate as f64
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    pub fn finish(self) -> Clip {
        let pcm = std::mem::take(&mut *self.pcm.lock().unwrap_or_else(|e| e.into_inner()));
        Clip { pcm, rate: self.rate }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, secs: f32) -> Clip {
        let n = (rate as f32 * secs) as usize;
        Clip { pcm: (0..n).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.5).collect(), rate }
    }

    #[test]
    fn codec2_roundtrips_at_its_frame_rate() {
        for mode in [CODEC2_1200, CODEC2_3200] {
            let bytes = encode(mode, &tone(48_000, 1.0)).unwrap();
            // 1200 bit/s and 3200 bit/s: one second is 150 and 400 bytes (whole frames).
            assert!((140..=160).contains(&bytes.len()) || (390..=410).contains(&bytes.len()), "{}", bytes.len());
            let back = decode(mode, &bytes).unwrap();
            assert_eq!(back.rate, 8000);
            assert!((back.seconds() - 1.0).abs() < 0.05, "{}", back.seconds());
        }
    }

    #[test]
    fn opus_roundtrips_as_an_ogg_file_of_the_same_length() {
        let bytes = encode(OPUS_OGG, &tone(16_000, 1.5)).unwrap();
        assert_eq!(&bytes[..4], b"OggS");
        let back = decode(OPUS_OGG, &bytes).unwrap();
        assert_eq!(back.rate, 48_000);
        assert_eq!(back.pcm.len(), 72_000);
        assert!(back.pcm.iter().any(|s| s.abs() > 0.2), "silent");
    }

    /// A file libopus made (as Sideband and MeshChat send): needs ffmpeg with libopus, else skipped.
    #[test]
    fn decodes_libopus_files() {
        let out = std::env::temp_dir().join(format!("yara-voice-{}.ogg", std::process::id()));
        let made = std::process::Command::new("ffmpeg")
            .args(["-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=2", "-c:a", "libopus", "-b:a", "24k", "-ac", "1"])
            .arg(&out)
            .status();
        if !made.is_ok_and(|s| s.success()) {
            return eprintln!("skipped: no ffmpeg with libopus");
        }
        let clip = decode(OPUS_OGG, &std::fs::read(&out).unwrap()).unwrap();
        let _ = std::fs::remove_file(&out);
        assert!((clip.seconds() - 2.0).abs() < 0.03, "{}", clip.seconds());
        // ffmpeg's sine source peaks at 1/8.
        let peak = clip.pcm.iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((0.1..0.15).contains(&peak), "peak {peak}");
    }

    #[test]
    fn unknown_modes_are_reported_not_played() {
        assert!(!can_play(0x03));
        assert!(decode(0x03, &[0; 8]).unwrap_err().contains("mode 3"));
    }
}
