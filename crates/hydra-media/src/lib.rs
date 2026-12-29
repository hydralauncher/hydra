//! Media for Hydra.
//!
//! - [`video`]: trailer/video playback. FFmpeg demux + hardware decode
//!   (VideoToolbox / D3D11VA / DXVA2 / VAAPI / VDPAU, software fallback),
//!   cpal audio, a presenter that hands frames to the UI. HLS streams are
//!   downloaded, kept and seeked by segment (`hls`), not by FFmpeg.
//! - [`images`]: decode images off the UI thread (files or URLs), downscale
//!   to display size, blur, grayscale.

// AVIF stills (libavif's libyuv conversion)
pub mod avif;
mod budget;
// looping muted clips (a description's <video autoplay muted loop>)
pub mod clip;
// Windows: D3D11VA frames shared with the renderer as NV12 textures
#[cfg(windows)]
pub mod gpu_frames;
mod hls;
pub mod images;
pub mod original;
mod priority;
pub mod sound;
// PCM WAV clips (the achievement sound); `sound` decodes anything through FFmpeg.
pub mod strips;
pub mod video;
pub mod wav;
