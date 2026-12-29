use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709, DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_TYPELESS,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_TYPELESS,
};
use windows::Win32::Graphics::Dxgi::{IDXGIOutput6, IDXGISwapChain};
use windows::core::Interface;

/// Brightness of the overlay's white on an HDR picture, in nits (BT.2408 reference white).
const WHITE_NITS: f32 = 203.0;
const SCRGB_UNIT_NITS: f32 = 80.0;
const PQ_PEAK_NITS: f32 = 10_000.0;

const ENCODED: f32 = 0.0;
const LINEAR: f32 = 1.0;
const SCRGB: f32 = 2.0;
const HDR10: f32 = 3.0;

/// The pixel shader's constants: how it encodes the overlay's sRGB pixels for the back buffer.
pub(crate) type Encoding = [f32; 4];

fn view_format(format: DXGI_FORMAT) -> (DXGI_FORMAT, bool) {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => (format, true),
        DXGI_FORMAT_R8G8B8A8_TYPELESS => (DXGI_FORMAT_R8G8B8A8_UNORM, false),
        DXGI_FORMAT_B8G8R8A8_TYPELESS => (DXGI_FORMAT_B8G8R8A8_UNORM, false),
        DXGI_FORMAT_R10G10B10A2_TYPELESS => (DXGI_FORMAT_R10G10B10A2_UNORM, false),
        DXGI_FORMAT_R16G16B16A16_TYPELESS => (DXGI_FORMAT_R16G16B16A16_FLOAT, false),
        other => (other, false),
    }
}

/// `color_space` is what the game last set on the swap chain, `None` when it never set one.
/// A float back buffer holds linear scRGB unless the game says otherwise.
pub(crate) fn output(
    format: DXGI_FORMAT,
    color_space: Option<i32>,
    hdr_display: bool,
) -> (DXGI_FORMAT, Encoding) {
    let (view, srgb) = view_format(format);
    let scrgb = match color_space {
        Some(space) => space == DXGI_COLOR_SPACE_RGB_FULL_G10_NONE_P709.0,
        None => view == DXGI_FORMAT_R16G16B16A16_FLOAT,
    };
    let encoding = if color_space == Some(DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020.0) {
        [HDR10, WHITE_NITS / PQ_PEAK_NITS, 0.0, 0.0]
    } else if scrgb {
        let white = if hdr_display {
            WHITE_NITS / SCRGB_UNIT_NITS
        } else {
            1.0
        };
        [SCRGB, white, 0.0, 0.0]
    } else if srgb {
        [LINEAR, 1.0, 0.0, 0.0]
    } else {
        [ENCODED, 1.0, 0.0, 0.0]
    };
    (view, encoding)
}

/// Whether the monitor showing the swap chain is in HDR mode.
pub(crate) fn hdr_display(swap_chain: &IDXGISwapChain) -> bool {
    unsafe { swap_chain.GetContainingOutput() }
        .and_then(|output| output.cast::<IDXGIOutput6>())
        .and_then(|output| unsafe { output.GetDesc1() })
        .is_ok_and(|description| {
            description.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020
        })
}
