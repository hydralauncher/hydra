use std::ffi::{CStr, c_char, c_void};
use std::mem::transmute_copy;

use super::profile::Profile;

pub(crate) mod gl {
    pub const EXTENSIONS: u32 = 0x1F03;
    pub const NUM_EXTENSIONS: u32 = 0x821D;
    pub const CLIP_DISTANCE0: u32 = 0x3000;
    pub const MAX_CLIP_DISTANCES: u32 = 0x0D32;
    pub const VERSION: u32 = 0x1F02;
    pub const CONTEXT_PROFILE_MASK: u32 = 0x9126;
    pub const CONTEXT_COMPATIBILITY_PROFILE_BIT: i32 = 0x2;
    pub const CONTEXT_FLAGS: u32 = 0x821E;
    pub const CONTEXT_FLAG_FORWARD_COMPATIBLE_BIT: i32 = 0x1;
    pub const ACTIVE_TEXTURE: u32 = 0x84E0;
    pub const TEXTURE0: u32 = 0x84C0;
    pub const TEXTURE_BINDING_2D: u32 = 0x8069;
    pub const TEXTURE_WIDTH: u32 = 0x1000;
    pub const TEXTURE_HEIGHT: u32 = 0x1001;
    pub const CLIP_ORIGIN: u32 = 0x935C;
    pub const CLIP_DEPTH_MODE: u32 = 0x935D;
    pub const LOWER_LEFT: u32 = 0x8CA1;
    pub const NEGATIVE_ONE_TO_ONE: u32 = 0x935E;
    pub const SAMPLER_BINDING: u32 = 0x8919;
    pub const CURRENT_PROGRAM: u32 = 0x8B8D;
    pub const VERTEX_ARRAY_BINDING: u32 = 0x85B5;
    pub const ARRAY_BUFFER_BINDING: u32 = 0x8894;
    pub const PIXEL_UNPACK_BUFFER_BINDING: u32 = 0x88EF;
    pub const PIXEL_UNPACK_BUFFER: u32 = 0x88EC;
    pub const UNPACK_ROW_LENGTH: u32 = 0x0CF2;
    pub const UNPACK_SKIP_ROWS: u32 = 0x0CF3;
    pub const UNPACK_SKIP_PIXELS: u32 = 0x0CF4;
    pub const UNPACK_ALIGNMENT: u32 = 0x0CF5;
    pub const DRAW_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
    pub const DRAW_FRAMEBUFFER: u32 = 0x8CA9;
    pub const VIEWPORT: u32 = 0x0BA2;
    pub const SCISSOR_TEST: u32 = 0x0C11;
    pub const DEPTH_TEST: u32 = 0x0B71;
    pub const STENCIL_TEST: u32 = 0x0B90;
    pub const CULL_FACE: u32 = 0x0B44;
    pub const COLOR_LOGIC_OP: u32 = 0x0BF2;
    pub const SAMPLE_ALPHA_TO_COVERAGE: u32 = 0x809E;
    pub const SAMPLE_COVERAGE: u32 = 0x80A0;
    pub const RASTERIZER_DISCARD: u32 = 0x8C89;
    pub const FRAMEBUFFER_SRGB: u32 = 0x8DB9;
    pub const SAMPLE_MASK: u32 = 0x8E51;
    pub const ALPHA_TEST: u32 = 0x0BC0;
    pub const BLEND: u32 = 0x0BE2;
    pub const BLEND_SRC_RGB: u32 = 0x80C9;
    pub const BLEND_DST_RGB: u32 = 0x80C8;
    pub const BLEND_SRC_ALPHA: u32 = 0x80CB;
    pub const BLEND_DST_ALPHA: u32 = 0x80CA;
    pub const BLEND_EQUATION_RGB: u32 = 0x8009;
    pub const BLEND_EQUATION_ALPHA: u32 = 0x883D;
    pub const COLOR_WRITEMASK: u32 = 0x0C23;
    pub const POLYGON_MODE: u32 = 0x0B40;
    pub const FRONT: u32 = 0x0404;
    pub const BACK: u32 = 0x0405;
    pub const FRONT_AND_BACK: u32 = 0x0408;
    pub const FILL: u32 = 0x1B02;
    pub const TEXTURE_2D: u32 = 0x0DE1;
    pub const TEXTURE_MIN_FILTER: u32 = 0x2801;
    pub const TEXTURE_MAG_FILTER: u32 = 0x2800;
    pub const TEXTURE_WRAP_S: u32 = 0x2802;
    pub const TEXTURE_WRAP_T: u32 = 0x2803;
    pub const LINEAR: i32 = 0x2601;
    pub const CLAMP_TO_EDGE: i32 = 0x812F;
    pub const RGBA: u32 = 0x1908;
    pub const RGBA8: i32 = 0x8058;
    pub const UNSIGNED_BYTE: u32 = 0x1401;
    pub const ARRAY_BUFFER: u32 = 0x8892;
    pub const STATIC_DRAW: u32 = 0x88E4;
    pub const FLOAT: u32 = 0x1406;
    pub const TRIANGLES: u32 = 0x0004;
    pub const VERTEX_SHADER: u32 = 0x8B31;
    pub const FRAGMENT_SHADER: u32 = 0x8B30;
    pub const COMPILE_STATUS: u32 = 0x8B81;
    pub const LINK_STATUS: u32 = 0x8B82;
    pub const SRC_ALPHA: u32 = 0x0302;
    pub const ONE_MINUS_SRC_ALPHA: u32 = 0x0303;
    pub const ONE: u32 = 0x0001;
    pub const FUNC_ADD: u32 = 0x8006;
}

macro_rules! required {
    ($name:ident { $($field:ident: $signature:ty = $symbol:literal,)* }) => {
        pub(crate) struct $name {
            $(pub(crate) $field: $signature,)*
        }

        impl $name {
            pub(crate) fn load(resolve: &impl Fn(&CStr) -> Option<usize>) -> Option<Self> {
                Some(Self {
                    $($field: {
                        let name = CStr::from_bytes_with_nul(concat!($symbol, "\0").as_bytes()).ok()?;
                        let address = resolve(name)?;
                        unsafe { transmute_copy::<usize, $signature>(&address) }
                    },)*
                })
            }
        }
    };
}

macro_rules! optional {
    ($name:ident { $($field:ident: $signature:ty = [$($symbol:literal),+],)* }) => {
        pub(crate) struct $name {
            $(pub(crate) $field: Option<$signature>,)*
        }

        impl $name {
            pub(crate) fn load(resolve: &impl Fn(&CStr) -> Option<usize>) -> Self {
                Self {
                    $($field: [$($symbol),+].into_iter().find_map(|symbol: &str| {
                        let name = std::ffi::CString::new(symbol).ok()?;
                        resolve(&name)
                    }).map(|address| unsafe { transmute_copy::<usize, $signature>(&address) }),)*
                }
            }
        }
    };
}

type GetStringi = unsafe extern "system" fn(u32, u32) -> *const c_char;
type GetFloati = unsafe extern "system" fn(u32, u32, *mut f32);
type ViewportIndexed = unsafe extern "system" fn(u32, f32, f32, f32, f32);
type GetString = unsafe extern "system" fn(u32) -> *const u8;
type GetIntegerv = unsafe extern "system" fn(u32, *mut i32);
type GetIntegeri = unsafe extern "system" fn(u32, u32, *mut i32);
type GetBooleani = unsafe extern "system" fn(u32, u32, *mut u8);
type IsEnabled = unsafe extern "system" fn(u32) -> u8;
type IsEnabledi = unsafe extern "system" fn(u32, u32) -> u8;
type Capability = unsafe extern "system" fn(u32);
type Capabilityi = unsafe extern "system" fn(u32, u32);
type Viewport = unsafe extern "system" fn(i32, i32, i32, i32);
type Bind = unsafe extern "system" fn(u32, u32);
type BindOne = unsafe extern "system" fn(u32);
type Generate = unsafe extern "system" fn(i32, *mut u32);
type Delete = unsafe extern "system" fn(i32, *const u32);
type TexImage2D = unsafe extern "system" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
type TexSubImage2D =
    unsafe extern "system" fn(u32, i32, i32, i32, i32, i32, u32, u32, *const c_void);
type TexParameteri = unsafe extern "system" fn(u32, u32, i32);
type GetTexLevelParameteriv = unsafe extern "system" fn(u32, i32, u32, *mut i32);
type ClipControl = unsafe extern "system" fn(u32, u32);
type PixelStorei = unsafe extern "system" fn(u32, i32);
type DrawArrays = unsafe extern "system" fn(u32, i32, i32);
type PolygonMode = unsafe extern "system" fn(u32, u32);
type ColorMaski = unsafe extern "system" fn(u32, u8, u8, u8, u8);
type BlendFuncSeparate = unsafe extern "system" fn(u32, u32, u32, u32);
type BlendFuncSeparatei = unsafe extern "system" fn(u32, u32, u32, u32, u32);
type BlendEquationSeparate = unsafe extern "system" fn(u32, u32);
type BlendEquationSeparatei = unsafe extern "system" fn(u32, u32, u32);
type BufferData = unsafe extern "system" fn(u32, isize, *const c_void, u32);
type Create = unsafe extern "system" fn(u32) -> u32;
type CreateProgram = unsafe extern "system" fn() -> u32;
type ShaderSource = unsafe extern "system" fn(u32, i32, *const *const c_char, *const i32);
type Attach = unsafe extern "system" fn(u32, u32);
type GetObjectiv = unsafe extern "system" fn(u32, u32, *mut i32);
type BindAttribLocation = unsafe extern "system" fn(u32, u32, *const c_char);
type GetAttribLocation = unsafe extern "system" fn(u32, *const c_char) -> i32;
type VertexAttribPointer = unsafe extern "system" fn(u32, i32, u32, u8, i32, *const c_void);
type Is = unsafe extern "system" fn(u32) -> u8;

required!(Basics {
    get_string: GetString = "glGetString",
    get_integerv: GetIntegerv = "glGetIntegerv",
});

required!(Functions {
    get_integeri: GetIntegeri = "glGetIntegeri_v",
    get_booleani: GetBooleani = "glGetBooleani_v",
    is_enabled: IsEnabled = "glIsEnabled",
    is_enabledi: IsEnabledi = "glIsEnabledi",
    enable: Capability = "glEnable",
    disable: Capability = "glDisable",
    enablei: Capabilityi = "glEnablei",
    disablei: Capabilityi = "glDisablei",
    viewport: Viewport = "glViewport",
    active_texture: BindOne = "glActiveTexture",
    bind_texture: Bind = "glBindTexture",
    gen_textures: Generate = "glGenTextures",
    delete_textures: Delete = "glDeleteTextures",
    tex_image_2d: TexImage2D = "glTexImage2D",
    tex_sub_image_2d: TexSubImage2D = "glTexSubImage2D",
    tex_parameteri: TexParameteri = "glTexParameteri",
    get_tex_level_parameteriv: GetTexLevelParameteriv = "glGetTexLevelParameteriv",
    pixel_storei: PixelStorei = "glPixelStorei",
    draw_arrays: DrawArrays = "glDrawArrays",
    polygon_mode: PolygonMode = "glPolygonMode",
    color_maski: ColorMaski = "glColorMaski",
    blend_func_separate: BlendFuncSeparate = "glBlendFuncSeparate",
    blend_equation_separate: BlendEquationSeparate = "glBlendEquationSeparate",
    bind_buffer: Bind = "glBindBuffer",
    gen_buffers: Generate = "glGenBuffers",
    delete_buffers: Delete = "glDeleteBuffers",
    buffer_data: BufferData = "glBufferData",
    create_shader: Create = "glCreateShader",
    shader_source: ShaderSource = "glShaderSource",
    compile_shader: BindOne = "glCompileShader",
    get_shaderiv: GetObjectiv = "glGetShaderiv",
    delete_shader: BindOne = "glDeleteShader",
    create_program: CreateProgram = "glCreateProgram",
    attach_shader: Attach = "glAttachShader",
    bind_attrib_location: BindAttribLocation = "glBindAttribLocation",
    get_attrib_location: GetAttribLocation = "glGetAttribLocation",
    bind_frag_data_location: BindAttribLocation = "glBindFragDataLocation",
    link_program: BindOne = "glLinkProgram",
    get_programiv: GetObjectiv = "glGetProgramiv",
    delete_program: BindOne = "glDeleteProgram",
    use_program: BindOne = "glUseProgram",
    gen_vertex_arrays: Generate = "glGenVertexArrays",
    bind_vertex_array: BindOne = "glBindVertexArray",
    delete_vertex_arrays: Delete = "glDeleteVertexArrays",
    enable_vertex_attrib_array: BindOne = "glEnableVertexAttribArray",
    vertex_attrib_pointer: VertexAttribPointer = "glVertexAttribPointer",
    bind_framebuffer: Bind = "glBindFramebuffer",
    is_program: Is = "glIsProgram",
    is_texture: Is = "glIsTexture",
    is_vertex_array: Is = "glIsVertexArray",
});

impl Extras {
    pub(crate) fn gated(mut self, profile: &Profile, basics: &Basics) -> Self {
        if !profile.at_least(3, 3) && !self.has_extension(basics, c"GL_ARB_sampler_objects") {
            self.bind_sampler = None;
        }
        if !profile.at_least(4, 0) && !self.has_extension(basics, c"GL_ARB_draw_buffers_blend") {
            self.blend_func_separatei = None;
            self.blend_equation_separatei = None;
        }
        if !profile.at_least(4, 5) && !self.has_extension(basics, c"GL_ARB_clip_control") {
            self.clip_control = None;
        }
        if !profile.at_least(4, 1) && !self.has_extension(basics, c"GL_ARB_viewport_array") {
            self.viewport_indexed = None;
            self.get_floati = None;
        }
        self
    }

    pub(crate) fn has_extension(&self, basics: &Basics, name: &CStr) -> bool {
        let Some(get_stringi) = self.get_stringi else {
            return false;
        };
        let mut count = 0;
        unsafe { (basics.get_integerv)(gl::NUM_EXTENSIONS, &mut count) };
        (0..count as u32).any(|index| {
            let extension = unsafe { get_stringi(gl::EXTENSIONS, index) };
            !extension.is_null() && unsafe { CStr::from_ptr(extension) } == name
        })
    }
}

optional!(Extras {
    get_stringi: GetStringi = ["glGetStringi"],
    get_floati: GetFloati = ["glGetFloati_v"],
    viewport_indexed: ViewportIndexed = ["glViewportIndexedf"],
    bind_sampler: Bind = ["glBindSampler"],
    clip_control: ClipControl = ["glClipControl"],
    blend_func_separatei: BlendFuncSeparatei = ["glBlendFuncSeparatei", "glBlendFuncSeparateiARB"],
    blend_equation_separatei: BlendEquationSeparatei =
        ["glBlendEquationSeparatei", "glBlendEquationSeparateiARB"],
});
