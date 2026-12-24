#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Api {
    None = 0,
    Dx10 = 1,
    Dx11 = 2,
    Dx12 = 3,
    Vulkan = 4,
    OpenGL = 5,
    Dx9 = 6,
}

impl Api {
    pub fn from_raw(raw: u32) -> Self {
        match raw {
            1 => Self::Dx10,
            2 => Self::Dx11,
            3 => Self::Dx12,
            4 => Self::Vulkan,
            5 => Self::OpenGL,
            6 => Self::Dx9,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum ProcessKind {
    Dxgi = 1,
    Vulkan = 2,
    Gl = 3,
}

impl ProcessKind {
    pub fn from_raw(raw: u32) -> Option<Self> {
        match raw {
            1 => Some(Self::Dxgi),
            2 => Some(Self::Vulkan),
            3 => Some(Self::Gl),
            _ => None,
        }
    }
}

pub mod reason {
    pub const NONE: u32 = 0;
    pub const HOOKS_FAILED: u32 = 1;
    pub const PANIC: u32 = 2;
    pub const QUEUE_PENDING: u32 = 3;
    pub const RENDERER_FAILED: u32 = 4;
    pub const DEVICE_REMOVED: u32 = 5;
    pub const UPLOAD_FAILED: u32 = 7;
    pub const NO_SESSION: u32 = 8;
    pub const UNSUPPORTED_SWAP_CHAIN: u32 = 9;
    pub const NO_GRAPHICS_QUEUE: u32 = 10;
    pub const VULKAN_SETUP: u32 = 11;
    pub const GL_UNSUPPORTED: u32 = 12;
    pub const GL_ERROR: u32 = 13;
}

pub mod hooks {
    pub const DXGI: u32 = 1;
    pub const D3D12_QUEUE: u32 = 2;
    pub const VTABLE_FALLBACK: u32 = 4;
    pub const GL: u32 = 8;
    pub const D3D9: u32 = 16;
}

pub mod evidence {
    pub const NONE: u32 = 0;
    pub const CREATE_SWAP_CHAIN: u32 = 1;
    pub const RESIZE_BUFFERS1: u32 = 2;
    pub const SWAP_CHAIN_DEVICE: u32 = 3;
    pub const PRESENT_SUBMISSION: u32 = 4;
    pub const ONLY_QUEUE: u32 = 5;
    pub const POINTER_SCAN: u32 = 6;
    pub const FIRST_SUBMISSION: u32 = 7;
    pub const PENDING: u32 = 255;
}
