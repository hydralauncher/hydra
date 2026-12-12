//! Media for Hydra.
//!
//! - [`video`]: trailer/video playback. FFmpeg demux + hardware decode
//!   (VideoToolbox / D3D11VA / DXVA2 / VAAPI / VDPAU, software fallback),
//!   cpal audio, a presenter that hands frames to the UI. HLS seeking is
//!   done at playlist level because FFmpeg's HLS seek is unreliable on Steam's
//!   fMP4 playlists (see the module docs).
//! - [`images`]: decode images off the UI thread (files or URLs), downscale
//!   to display size, blur, grayscale.

// AVIF stills (libavif's libyuv conversion)
pub mod avif;
// looping muted clips (a description's <video autoplay muted loop>)
pub mod clip;
// Windows: D3D11VA frames shared with the renderer as NV12 textures
#[cfg(windows)]
pub mod gpu_frames;
pub mod images;
pub mod sound;
// PCM WAV clips (the achievement sound); `sound` decodes anything through FFmpeg.
pub mod strips;
pub mod video;
pub mod wav;
pub mod webm;
