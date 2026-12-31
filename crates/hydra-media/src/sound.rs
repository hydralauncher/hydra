//! Short UI sounds (the screenshot shutter and error sounds, and later the
//! achievement sound): decoded once with FFmpeg into the output device's
//! rate as interleaved f32, played through cpal. `volume` is linear.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ffmpeg_next as ff;

/// A decoded sound in the output device's format.
#[derive(Clone)]
pub struct Sound {
    samples: Arc<Vec<f32>>,
    rate: u32,
    channels: u16,
}

impl Sound {
    pub fn duration(&self) -> Duration {
        let frames = self.samples.len() / usize::from(self.channels.max(1));
        Duration::from_secs_f64(frames as f64 / f64::from(self.rate.max(1)))
    }
}

fn output_format() -> (u32, u16) {
    cpal::default_host()
        .default_output_device()
        .and_then(|device| device.default_output_config().ok())
        .map(|config| (config.sample_rate(), config.channels()))
        .unwrap_or((48_000, 2))
}

/// Samples a resampled buffer has room for beyond its share of the input.
const ROOM: usize = 1024;

/// Decodes `path` (any format FFmpeg reads) for the default output device.
pub fn load(path: &Path) -> Result<Sound, String> {
    ff::init().map_err(|e| e.to_string())?;
    let (rate, channels) = output_format();
    let mut input = ff::format::input(&path).map_err(|e| e.to_string())?;
    let stream = input
        .streams()
        .best(ff::media::Type::Audio)
        .ok_or("no audio stream")?;
    let index = stream.index();
    let mut decoder = ff::codec::context::Context::from_parameters(stream.parameters())
        .map_err(|e| e.to_string())?
        .decoder()
        .audio()
        .map_err(|e| e.to_string())?;
    let stereo = if channels >= 2 { 2usize } else { 1 };
    let layout = if stereo == 2 {
        ff::ChannelLayout::STEREO
    } else {
        ff::ChannelLayout::MONO
    };
    let packed = ff::format::Sample::F32(ff::format::sample::Type::Packed);
    let mut resampler = ff::software::resampling::Context::get(
        decoder.format(),
        decoder.channel_layout(),
        decoder.rate(),
        packed,
        layout,
        rate,
    )
    .map_err(|e| e.to_string())?;

    let mut samples = Vec::new();
    let mut push = |resampled: &ff::frame::Audio| {
        let bytes = &resampled.data(0)[..resampled.samples() * stereo * 4];
        for chunk in bytes.chunks_exact(4 * stereo) {
            let left = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let right = if stereo == 2 {
                f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]])
            } else {
                left
            };
            for c in 0..channels {
                samples.push(if c % 2 == 0 { left } else { right });
            }
        }
    };
    let mut decoded = ff::frame::Audio::empty();
    let mut drain = |decoder: &mut ff::decoder::Audio, push: &mut dyn FnMut(&ff::frame::Audio)| {
        while decoder.receive_frame(&mut decoded).is_ok() {
            // a new buffer each time: a reused one keeps the size of the
            // first frame, which an MP3's encoder delay leaves almost empty
            let room = decoded.samples() as u64 * u64::from(rate)
                / u64::from(decoded.rate().max(1))
                + ROOM as u64;
            let mut resampled = ff::frame::Audio::new(packed, room as usize, layout);
            if resampler.run(&decoded, &mut resampled).is_ok() {
                push(&resampled);
            }
        }
    };
    for (stream, packet) in input.packets() {
        if stream.index() != index {
            continue;
        }
        if decoder.send_packet(&packet).is_ok() {
            drain(&mut decoder, &mut push);
        }
    }
    let _ = decoder.send_eof();
    drain(&mut decoder, &mut push);
    // what the resampler still holds
    loop {
        let mut resampled = ff::frame::Audio::new(packed, ROOM, layout);
        if resampler.flush(&mut resampled).is_err() || resampled.samples() == 0 {
            break;
        }
        push(&resampled);
    }
    if samples.is_empty() {
        return Err("the sound has no samples".into());
    }
    Ok(Sound {
        samples: Arc::new(samples),
        rate,
        channels,
    })
}

pub fn load_bytes(bytes: &[u8], gain: f32) -> Result<Sound, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "hydra-sound-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let loaded = load(&path);
    let _ = std::fs::remove_file(&path);
    let mut sound = loaded?;
    for sample in Arc::make_mut(&mut sound.samples) {
        *sample = (*sample * gain).clamp(-1.0, 1.0);
    }
    Ok(sound)
}

/// Plays `sound` once at `volume` (0..1) on a short-lived thread; returns
/// at once. Errors are logged (no output device, device busy).
pub fn play(sound: &Sound, volume: f32) {
    let (hold, held) = mpsc::channel();
    start(sound, volume, held, Some(hold), FADE_OUT);
}

/// [`play`] that can be cut short: the sound fades out when the returned
/// handle is dropped.
pub fn play_held(sound: &Sound, volume: f32, fade: Duration) -> Held {
    let (hold, held) = mpsc::channel();
    start(sound, volume, held, None, fade);
    Held { _hold: hold }
}

/// A playing sound ([`play_held`]).
pub struct Held {
    _hold: mpsc::Sender<()>,
}

/// How long a sound cut short takes to fade out.
const FADE_OUT: Duration = Duration::from_millis(400);

/// The sound is cut short once the other end of `held` is gone; `hold` is
/// that end when nothing outside keeps it.
fn start(
    sound: &Sound,
    volume: f32,
    held: mpsc::Receiver<()>,
    hold: Option<mpsc::Sender<()>>,
    fade: Duration,
) {
    let sound = sound.clone();
    let volume = volume.clamp(0.0, 1.0);
    let _ = std::thread::Builder::new()
        .name("ui-sound".into())
        .spawn(move || {
            if let Err(error) = play_blocking(&sound, volume, &held, fade) {
                log::error!("sound: {error}");
            }
            drop(hold);
        });
}

fn play_blocking(
    sound: &Sound,
    volume: f32,
    held: &mpsc::Receiver<()>,
    fade_out: Duration,
) -> Result<(), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio output device")?;
    let config = cpal::StreamConfig {
        channels: sound.channels,
        sample_rate: sound.rate,
        buffer_size: cpal::BufferSize::Default,
    };
    let samples = sound.samples.clone();
    let channels = usize::from(sound.channels.max(1));
    let fade_step = 1.0 / (fade_out.as_secs_f32() * sound.rate.max(1) as f32);
    let mut position = 0usize;
    let mut fade = 1.0f32;
    let cut = Arc::<AtomicBool>::default();
    let fading = cut.clone();
    let stream = device
        .build_output_stream(
            config,
            move |out: &mut [f32], _| {
                let fading = fading.load(Ordering::Relaxed);
                for frame in out.chunks_mut(channels) {
                    if fading {
                        fade = (fade - fade_step).max(0.0);
                    }
                    for sample in frame {
                        *sample = samples.get(position).map_or(0.0, |s| s * volume * fade);
                        position += 1;
                    }
                }
            },
            |error| log::error!("sound: {error}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    // the stream plays until dropped; give the device buffer time to drain
    let drain = Duration::from_millis(250);
    if held.recv_timeout(sound.duration() + drain) == Err(mpsc::RecvTimeoutError::Disconnected) {
        cut.store(true, Ordering::Relaxed);
        std::thread::sleep(fade_out + drain);
    }
    Ok(())
}
