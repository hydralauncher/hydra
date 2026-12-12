use super::api::{Basics, Extras, Functions, gl};
use super::profile::Profile;

struct Blend {
    enabled: bool,
    source_color: i32,
    destination_color: i32,
    source_alpha: i32,
    destination_alpha: i32,
    color_equation: i32,
    alpha_equation: i32,
}

pub(crate) struct Saved {
    active_texture: i32,
    texture: i32,
    sampler: Option<i32>,
    program: i32,
    vertex_array: i32,
    array_buffer: i32,
    unpack_buffer: i32,
    unpack: [i32; 4],
    framebuffer: i32,
    viewport: [f32; 4],
    enables: Vec<(u32, bool)>,
    scissor: bool,
    blend: Blend,
    color_mask: [u8; 4],
    polygon: [i32; 2],
    clip: Option<[i32; 2]>,
}

fn enabled_caps(profile: &Profile, basics: &Basics) -> impl Iterator<Item = u32> {
    [
        gl::DEPTH_TEST,
        gl::STENCIL_TEST,
        gl::CULL_FACE,
        gl::COLOR_LOGIC_OP,
        gl::SAMPLE_ALPHA_TO_COVERAGE,
        gl::SAMPLE_COVERAGE,
        gl::RASTERIZER_DISCARD,
        gl::FRAMEBUFFER_SRGB,
    ]
    .into_iter()
    .chain(profile.at_least(3, 2).then_some(gl::SAMPLE_MASK))
    .chain(profile.has_fixed_function().then_some(gl::ALPHA_TEST))
    .chain(
        (0..integer(basics, gl::MAX_CLIP_DISTANCES).max(0) as u32)
            .map(|index| gl::CLIP_DISTANCE0 + index),
    )
}

unsafe fn viewport(functions: &Functions, extras: &Extras, [x, y, w, h]: [f32; 4]) {
    unsafe {
        if let Some(indexed) = extras.viewport_indexed {
            indexed(0, x, y, w, h);
        } else {
            (functions.viewport)(x as i32, y as i32, w as i32, h as i32);
        }
    }
}

fn integer(basics: &Basics, name: u32) -> i32 {
    let mut value = 0;
    unsafe { (basics.get_integerv)(name, &mut value) };
    value
}

fn blend_value(basics: &Basics, functions: &Functions, extras: &Extras, name: u32) -> i32 {
    let mut value = 0;
    if extras.blend_func_separatei.is_some() {
        unsafe { (functions.get_integeri)(name, 0, &mut value) };
    } else {
        unsafe { (basics.get_integerv)(name, &mut value) };
    }
    value
}

impl Saved {
    pub(crate) unsafe fn capture(
        basics: &Basics,
        functions: &Functions,
        extras: &Extras,
        profile: &Profile,
    ) -> Self {
        let enables = enabled_caps(profile, basics)
            .map(|cap| (cap, unsafe { (functions.is_enabled)(cap) } != 0))
            .collect();
        let scissor = unsafe {
            if extras.viewport_indexed.is_some() {
                (functions.is_enabledi)(gl::SCISSOR_TEST, 0)
            } else {
                (functions.is_enabled)(gl::SCISSOR_TEST)
            }
        } != 0;
        let active_texture = integer(basics, gl::ACTIVE_TEXTURE);
        unsafe { (functions.active_texture)(gl::TEXTURE0) };
        let texture = integer(basics, gl::TEXTURE_BINDING_2D);
        let sampler = extras
            .bind_sampler
            .map(|_| integer(basics, gl::SAMPLER_BINDING));
        let mut viewport = [0.0; 4];
        if let Some(get_floati) = extras.get_floati {
            unsafe { get_floati(gl::VIEWPORT, 0, viewport.as_mut_ptr()) };
        } else {
            let mut integers = [0; 4];
            unsafe { (basics.get_integerv)(gl::VIEWPORT, integers.as_mut_ptr()) };
            viewport = integers.map(|value| value as f32);
        }
        let mut polygon = [-1i32; 2];
        unsafe { (basics.get_integerv)(gl::POLYGON_MODE, polygon.as_mut_ptr()) };
        if polygon[0] < 0 {
            polygon[0] = gl::FILL as i32;
        }
        if polygon[1] < 0 {
            polygon[1] = polygon[0];
        }
        let mut color_mask = [1u8; 4];
        unsafe { (functions.get_booleani)(gl::COLOR_WRITEMASK, 0, color_mask.as_mut_ptr()) };
        Self {
            active_texture,
            texture,
            sampler,
            program: integer(basics, gl::CURRENT_PROGRAM),
            vertex_array: integer(basics, gl::VERTEX_ARRAY_BINDING),
            array_buffer: integer(basics, gl::ARRAY_BUFFER_BINDING),
            unpack_buffer: integer(basics, gl::PIXEL_UNPACK_BUFFER_BINDING),
            unpack: [
                integer(basics, gl::UNPACK_ALIGNMENT),
                integer(basics, gl::UNPACK_ROW_LENGTH),
                integer(basics, gl::UNPACK_SKIP_ROWS),
                integer(basics, gl::UNPACK_SKIP_PIXELS),
            ],
            framebuffer: integer(basics, gl::DRAW_FRAMEBUFFER_BINDING),
            viewport,
            enables,
            scissor,
            blend: Blend {
                enabled: unsafe { (functions.is_enabledi)(gl::BLEND, 0) } != 0,
                source_color: blend_value(basics, functions, extras, gl::BLEND_SRC_RGB),
                destination_color: blend_value(basics, functions, extras, gl::BLEND_DST_RGB),
                source_alpha: blend_value(basics, functions, extras, gl::BLEND_SRC_ALPHA),
                destination_alpha: blend_value(basics, functions, extras, gl::BLEND_DST_ALPHA),
                color_equation: blend_value(basics, functions, extras, gl::BLEND_EQUATION_RGB),
                alpha_equation: blend_value(basics, functions, extras, gl::BLEND_EQUATION_ALPHA),
            },
            color_mask,
            polygon,
            clip: extras.clip_control.map(|_| {
                [
                    integer(basics, gl::CLIP_ORIGIN),
                    integer(basics, gl::CLIP_DEPTH_MODE),
                ]
            }),
        }
    }

    pub(crate) fn viewport_size(&self) -> (u32, u32) {
        (
            self.viewport[2].max(0.0) as u32,
            self.viewport[3].max(0.0) as u32,
        )
    }

    pub(crate) unsafe fn apply(
        &self,
        functions: &Functions,
        extras: &Extras,
        [x, y, width, height]: [i32; 4],
    ) {
        unsafe {
            (functions.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, 0);
            viewport(
                functions,
                extras,
                [x as f32, y as f32, width as f32, height as f32],
            );
            set_scissor(functions, extras, false);
            for (cap, _) in &self.enables {
                (functions.disable)(*cap);
            }
            (functions.enablei)(gl::BLEND, 0);
            set_blend_function(
                functions,
                extras,
                [
                    gl::SRC_ALPHA,
                    gl::ONE_MINUS_SRC_ALPHA,
                    gl::ONE,
                    gl::ONE_MINUS_SRC_ALPHA,
                ],
            );
            set_blend_equation(functions, extras, [gl::FUNC_ADD, gl::FUNC_ADD]);
            (functions.color_maski)(0, 1, 1, 1, 1);
            (functions.polygon_mode)(gl::FRONT_AND_BACK, gl::FILL);
            if let Some(clip_control) = extras.clip_control {
                clip_control(gl::LOWER_LEFT, gl::NEGATIVE_ONE_TO_ONE);
            }
            (functions.bind_buffer)(gl::PIXEL_UNPACK_BUFFER, 0);
            (functions.pixel_storei)(gl::UNPACK_ALIGNMENT, 4);
            (functions.pixel_storei)(gl::UNPACK_ROW_LENGTH, 0);
            (functions.pixel_storei)(gl::UNPACK_SKIP_ROWS, 0);
            (functions.pixel_storei)(gl::UNPACK_SKIP_PIXELS, 0);
            (functions.active_texture)(gl::TEXTURE0);
            if let Some(bind_sampler) = extras.bind_sampler {
                bind_sampler(0, 0);
            }
        }
    }

    pub(crate) unsafe fn restore(&self, functions: &Functions, extras: &Extras) {
        unsafe {
            (functions.active_texture)(gl::TEXTURE0);
            (functions.bind_texture)(gl::TEXTURE_2D, self.texture as u32);
            if let (Some(bind_sampler), Some(sampler)) = (extras.bind_sampler, self.sampler) {
                bind_sampler(0, sampler as u32);
            }
            (functions.active_texture)(self.active_texture as u32);
            (functions.use_program)(self.program as u32);
            (functions.bind_vertex_array)(self.vertex_array as u32);
            (functions.bind_buffer)(gl::ARRAY_BUFFER, self.array_buffer as u32);
            (functions.bind_buffer)(gl::PIXEL_UNPACK_BUFFER, self.unpack_buffer as u32);
            (functions.pixel_storei)(gl::UNPACK_ALIGNMENT, self.unpack[0]);
            (functions.pixel_storei)(gl::UNPACK_ROW_LENGTH, self.unpack[1]);
            (functions.pixel_storei)(gl::UNPACK_SKIP_ROWS, self.unpack[2]);
            (functions.pixel_storei)(gl::UNPACK_SKIP_PIXELS, self.unpack[3]);
            (functions.bind_framebuffer)(gl::DRAW_FRAMEBUFFER, self.framebuffer as u32);
            viewport(functions, extras, self.viewport);
            set_scissor(functions, extras, self.scissor);
            if let (Some(clip_control), Some([origin, depth])) = (extras.clip_control, self.clip) {
                clip_control(origin as u32, depth as u32);
            }
            for (cap, was_enabled) in &self.enables {
                if *was_enabled {
                    (functions.enable)(*cap);
                } else {
                    (functions.disable)(*cap);
                }
            }
            if self.blend.enabled {
                (functions.enablei)(gl::BLEND, 0);
            } else {
                (functions.disablei)(gl::BLEND, 0);
            }
            set_blend_function(
                functions,
                extras,
                [
                    self.blend.source_color as u32,
                    self.blend.destination_color as u32,
                    self.blend.source_alpha as u32,
                    self.blend.destination_alpha as u32,
                ],
            );
            set_blend_equation(
                functions,
                extras,
                [
                    self.blend.color_equation as u32,
                    self.blend.alpha_equation as u32,
                ],
            );
            (functions.color_maski)(
                0,
                self.color_mask[0],
                self.color_mask[1],
                self.color_mask[2],
                self.color_mask[3],
            );
            if self.polygon[0] == self.polygon[1] {
                (functions.polygon_mode)(gl::FRONT_AND_BACK, self.polygon[0] as u32);
            } else {
                (functions.polygon_mode)(gl::FRONT, self.polygon[0] as u32);
                (functions.polygon_mode)(gl::BACK, self.polygon[1] as u32);
            }
        }
    }
}

unsafe fn set_scissor(functions: &Functions, extras: &Extras, enabled: bool) {
    unsafe {
        if extras.viewport_indexed.is_some() {
            let set = if enabled {
                functions.enablei
            } else {
                functions.disablei
            };
            set(gl::SCISSOR_TEST, 0);
        } else {
            let set = if enabled {
                functions.enable
            } else {
                functions.disable
            };
            set(gl::SCISSOR_TEST);
        }
    }
}

unsafe fn set_blend_function(functions: &Functions, extras: &Extras, factors: [u32; 4]) {
    unsafe {
        match extras.blend_func_separatei {
            Some(separate) => separate(0, factors[0], factors[1], factors[2], factors[3]),
            None => (functions.blend_func_separate)(factors[0], factors[1], factors[2], factors[3]),
        }
    }
}

unsafe fn set_blend_equation(functions: &Functions, extras: &Extras, equations: [u32; 2]) {
    unsafe {
        match extras.blend_equation_separatei {
            Some(separate) => separate(0, equations[0], equations[1]),
            None => (functions.blend_equation_separate)(equations[0], equations[1]),
        }
    }
}
