use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use super::api::{Functions, gl};
use super::profile::Profile;
use crate::frame::StagedFrame;

static NEXT_MARK: AtomicU64 = AtomicU64::new(0);

const VERTEX_BODY: &str = "out vec2 uv;
void main() {
    uv = vec2(position.x * 0.5 + 0.5, 0.5 - position.y * 0.5);
    gl_Position = vec4(position, 0.0, 1.0);
}
";

const FRAGMENT_BODY: &str = "uniform sampler2D overlay;
in vec2 uv;
out vec4 color;
void main() {
    color = texture(overlay, uv);
}
";

const TRIANGLE: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];

pub struct Orphan {
    mark: CString,
    program: u32,
    buffer: u32,
    texture: u32,
}

impl Orphan {
    pub(crate) unsafe fn release(&self, functions: &Functions) -> bool {
        unsafe {
            if (functions.is_program)(self.program) == 0 {
                return false;
            }
            let mut linked = 0;
            (functions.get_programiv)(self.program, gl::LINK_STATUS, &mut linked);
            if linked == 0 || (functions.get_attrib_location)(self.program, self.mark.as_ptr()) != 0
            {
                return false;
            }
            (functions.delete_program)(self.program);
            (functions.delete_buffers)(1, &self.buffer);
            (functions.delete_textures)(1, &self.texture);
        }
        true
    }
}

pub(crate) struct Renderer {
    mark: CString,
    program: u32,
    vertex_array: u32,
    buffer: u32,
    texture: u32,
    size: (u32, u32),
    uploaded_seq: u32,
}

unsafe fn compile(functions: &Functions, kind: u32, source: &str) -> Option<u32> {
    let source = CString::new(source).ok()?;
    let shader = unsafe { (functions.create_shader)(kind) };
    if shader == 0 {
        return None;
    }
    let pointer: *const c_char = source.as_ptr();
    let mut status = 0;
    unsafe {
        (functions.shader_source)(shader, 1, &pointer, ptr::null());
        (functions.compile_shader)(shader);
        (functions.get_shaderiv)(shader, gl::COMPILE_STATUS, &mut status);
    }
    if status == 0 {
        unsafe { (functions.delete_shader)(shader) };
        return None;
    }
    Some(shader)
}

unsafe fn link(functions: &Functions, profile: &Profile, mark: &CStr) -> Option<u32> {
    let header = profile.shader_header();
    let position = mark.to_str().ok()?;
    let vertex = unsafe {
        compile(
            functions,
            gl::VERTEX_SHADER,
            &format!("{header}#define position {position}\nin vec2 position;\n{VERTEX_BODY}"),
        )
    }?;
    let Some(fragment) = (unsafe {
        compile(
            functions,
            gl::FRAGMENT_SHADER,
            &format!("{header}{FRAGMENT_BODY}"),
        )
    }) else {
        unsafe { (functions.delete_shader)(vertex) };
        return None;
    };
    let program = unsafe { (functions.create_program)() };
    let mut status = 0;
    if program != 0 {
        unsafe {
            (functions.attach_shader)(program, vertex);
            (functions.attach_shader)(program, fragment);
            (functions.bind_attrib_location)(program, 0, mark.as_ptr());
            (functions.bind_frag_data_location)(program, 0, c"color".as_ptr());
            (functions.link_program)(program);
            (functions.get_programiv)(program, gl::LINK_STATUS, &mut status);
        }
    }
    unsafe {
        (functions.delete_shader)(vertex);
        (functions.delete_shader)(fragment);
    }
    if status == 0 {
        if program != 0 {
            unsafe { (functions.delete_program)(program) };
        }
        return None;
    }
    Some(program)
}

impl Renderer {
    pub(crate) unsafe fn build(functions: &Functions, profile: &Profile) -> Option<Self> {
        let mark = NEXT_MARK.fetch_add(1, Ordering::Relaxed);
        let mark = CString::new(format!("hydra_overlay_position_{mark}")).ok()?;
        let program = unsafe { link(functions, profile, &mark) }?;
        let mut renderer = Self {
            mark,
            program,
            vertex_array: 0,
            buffer: 0,
            texture: 0,
            size: (0, 0),
            uploaded_seq: 0,
        };
        unsafe {
            (functions.gen_vertex_arrays)(1, &mut renderer.vertex_array);
            (functions.bind_vertex_array)(renderer.vertex_array);
            (functions.gen_buffers)(1, &mut renderer.buffer);
            (functions.bind_buffer)(gl::ARRAY_BUFFER, renderer.buffer);
            (functions.buffer_data)(
                gl::ARRAY_BUFFER,
                size_of_val(&TRIANGLE) as isize,
                TRIANGLE.as_ptr().cast::<c_void>(),
                gl::STATIC_DRAW,
            );
            (functions.enable_vertex_attrib_array)(0);
            (functions.vertex_attrib_pointer)(0, 2, gl::FLOAT, 0, 0, ptr::null());
            (functions.gen_textures)(1, &mut renderer.texture);
            (functions.bind_texture)(gl::TEXTURE_2D, renderer.texture);
            (functions.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR);
            (functions.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR);
            (functions.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE);
            (functions.tex_parameteri)(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE);
        }
        if renderer.buffer == 0 || renderer.vertex_array == 0 || renderer.texture == 0 {
            unsafe { renderer.release(functions) };
            return None;
        }
        Some(renderer)
    }

    pub(crate) fn orphan(self) -> Orphan {
        Orphan {
            mark: self.mark,
            program: self.program,
            buffer: self.buffer,
            texture: self.texture,
        }
    }

    pub(crate) unsafe fn release(&self, functions: &Functions) {
        unsafe {
            (functions.delete_program)(self.program);
            if self.vertex_array != 0 {
                (functions.delete_vertex_arrays)(1, &self.vertex_array);
            }
            if self.buffer != 0 {
                (functions.delete_buffers)(1, &self.buffer);
            }
            if self.texture != 0 {
                (functions.delete_textures)(1, &self.texture);
            }
        }
    }

    pub(crate) unsafe fn is_valid(&self, functions: &Functions) -> bool {
        unsafe {
            (functions.is_program)(self.program) != 0
                && (functions.is_vertex_array)(self.vertex_array) != 0
                && (functions.is_texture)(self.texture) != 0
        }
    }

    pub(crate) unsafe fn draw(&mut self, functions: &Functions, frame: &StagedFrame) -> bool {
        let required = frame.width as usize * frame.height as usize * 4;
        if frame.width == 0 || frame.height == 0 || frame.pixels.len() < required {
            return false;
        }
        unsafe {
            (functions.bind_texture)(gl::TEXTURE_2D, self.texture);
            if self.size != (frame.width, frame.height) {
                (functions.tex_image_2d)(
                    gl::TEXTURE_2D,
                    0,
                    gl::RGBA8,
                    frame.width as i32,
                    frame.height as i32,
                    0,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    frame.pixels.as_ptr().cast(),
                );
                let mut allocated = [0i32; 2];
                (functions.get_tex_level_parameteriv)(
                    gl::TEXTURE_2D,
                    0,
                    gl::TEXTURE_WIDTH,
                    &mut allocated[0],
                );
                (functions.get_tex_level_parameteriv)(
                    gl::TEXTURE_2D,
                    0,
                    gl::TEXTURE_HEIGHT,
                    &mut allocated[1],
                );
                if allocated != [frame.width as i32, frame.height as i32] {
                    self.size = (0, 0);
                    self.uploaded_seq = 0;
                    return false;
                }
                self.size = (frame.width, frame.height);
                self.uploaded_seq = frame.seq;
            } else if self.uploaded_seq != frame.seq {
                (functions.tex_sub_image_2d)(
                    gl::TEXTURE_2D,
                    0,
                    0,
                    0,
                    frame.width as i32,
                    frame.height as i32,
                    gl::RGBA,
                    gl::UNSIGNED_BYTE,
                    frame.pixels.as_ptr().cast(),
                );
                self.uploaded_seq = frame.seq;
            }
            (functions.use_program)(self.program);
            (functions.bind_vertex_array)(self.vertex_array);
            (functions.draw_arrays)(gl::TRIANGLES, 0, 3);
        }
        true
    }
}
