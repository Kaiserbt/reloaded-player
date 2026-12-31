//! What phones lack: OpenGL ES 3.0 behind the same calls that the renderer makes on a PC.
//!
//! [`Gl`] is used like `gl::Gl`. The methods below take the place of the calls that ES doesn't have or does in another
//! way: BGRA pictures, depth given as floats, the size of a texture and reading a texture back.

use super::gl::{
    self,
    types::{GLenum, GLint, GLsizei, GLuint},
};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
    ops::Deref,
};

/// Bigger textures don't fit in the memory of many phones.
const MAX_TEXTURE: GLint = 4096;
/// Asking for errors makes the phone's graphics wait, so it's only done while starting.
const CHECKED: u32 = 4000;

pub struct Gl {
    gl: gl::Gl,
    bound: Cell<GLuint>,
    sizes: RefCell<HashMap<GLuint, (GLint, GLint)>>,
    checks: Cell<u32>,
}

impl Deref for Gl {
    type Target = gl::Gl;

    fn deref(&self) -> &gl::Gl {
        &self.gl
    }
}

fn swap_red_blue(pixels: &[u8]) -> Vec<u8> {
    pixels.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect()
}

/// The shaders are written for OpenGL 3.3.
pub fn shader(source: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(source)
        .replace("#version 330 core", "#version 300 es\nprecision highp float;\nprecision highp int;")
        .replace("any(isnan(tex_coord))", "tex_coord.x < -1.0e8") // see render::UNTEXTURED
        .replace("fog_z = gl_Position.z;", "fog_z = gl_Position.z;\n    gl_PointSize = 1.0;")
        .into_bytes()
}

#[allow(non_snake_case)]
impl Gl {
    pub fn new(gl: gl::Gl) -> Self {
        Self { gl, bound: Cell::new(0), sizes: Default::default(), checks: Cell::new(0) }
    }

    pub unsafe fn GetError(&self) -> GLenum {
        if self.checks.get() >= CHECKED {
            return 0
        }
        self.checks.set(self.checks.get() + 1);
        let error = self.gl.GetError();
        if error != 0 {
            eprintln!("[gl] error 0x{error:04X}\n{}", std::backtrace::Backtrace::force_capture());
        }
        // the rest are not worth closing the game
        if error == gl::OUT_OF_MEMORY { error } else { 0 }
    }

    pub unsafe fn GetIntegerv(&self, name: GLenum, data: *mut GLint) {
        self.gl.GetIntegerv(name, data);
        if name == gl::MAX_TEXTURE_SIZE {
            *data = (*data).min(MAX_TEXTURE);
        }
    }

    /// ES always takes the last corner of a triangle for the flat colours.
    pub unsafe fn ProvokingVertex(&self, _mode: GLenum) {}

    pub unsafe fn BindTexture(&self, target: GLenum, texture: GLuint) {
        self.bound.set(texture);
        self.gl.BindTexture(target, texture);
    }

    pub unsafe fn DeleteTextures(&self, n: GLsizei, textures: *const GLuint) {
        for i in 0..n as usize {
            let texture = *textures.add(i);
            self.sizes.borrow_mut().remove(&texture);
            if self.bound.get() == texture {
                self.bound.set(0);
            }
        }
        // some phones lose what they draw when a texture goes away while it's being read from
        let (mut read, mut draw) = (0, 0);
        self.gl.GetIntegerv(gl::READ_FRAMEBUFFER_BINDING, &mut read);
        self.gl.GetIntegerv(gl::DRAW_FRAMEBUFFER_BINDING, &mut draw);
        self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, draw as _);
        self.gl.DeleteTextures(n, textures);
        self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, read as _);
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn TexImage2D(
        &self,
        target: GLenum,
        level: GLint,
        internal: GLint,
        width: GLsizei,
        height: GLsizei,
        border: GLint,
        format: GLenum,
        kind: GLenum,
        data: *const c_void,
    ) {
        if level == 0 {
            self.sizes.borrow_mut().insert(self.bound.get(), (width, height));
        }
        let len = width.max(0) as usize * height.max(0) as usize;
        let send = |format: GLenum, kind: GLenum, data: *const c_void| {
            self.gl.TexImage2D(target, level, internal, width, height, border, format, kind, data)
        };
        match format {
            gl::BGRA if data.is_null() => send(gl::RGBA, kind, data),
            gl::BGRA => {
                let pixels = swap_red_blue(std::slice::from_raw_parts(data.cast(), len * 4));
                send(gl::RGBA, kind, pixels.as_ptr().cast())
            },
            gl::DEPTH_COMPONENT if kind == gl::FLOAT => {
                let small = internal as GLenum == gl::DEPTH_COMPONENT16;
                let kind = if small { gl::UNSIGNED_SHORT } else { gl::UNSIGNED_INT };
                if data.is_null() {
                    return send(format, kind, data)
                }
                let depth = std::slice::from_raw_parts(data.cast::<f32>(), len).iter().map(|d| d.clamp(0.0, 1.0) as f64);
                if small {
                    let depth: Vec<u16> = depth.map(|d| (d * u16::MAX as f64) as u16).collect();
                    send(format, kind, depth.as_ptr().cast())
                } else {
                    let depth: Vec<u32> = depth.map(|d| (d * u32::MAX as f64) as u32).collect();
                    send(format, kind, depth.as_ptr().cast())
                }
            },
            _ => send(format, kind, data),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn CopyTexImage2D(
        &self,
        target: GLenum,
        level: GLint,
        internal: GLenum,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        border: GLint,
    ) {
        self.sizes.borrow_mut().insert(self.bound.get(), (width, height));
        self.gl.CopyTexImage2D(target, level, internal, x, y, width, height, border);
    }

    #[allow(clippy::too_many_arguments)]
    pub unsafe fn TexSubImage2D(
        &self,
        target: GLenum,
        level: GLint,
        x: GLint,
        y: GLint,
        width: GLsizei,
        height: GLsizei,
        format: GLenum,
        kind: GLenum,
        data: *const c_void,
    ) {
        let len = width.max(0) as usize * height.max(0) as usize * 4;
        let pixels: Cow<[u8]> = match format {
            gl::BGRA => swap_red_blue(std::slice::from_raw_parts(data.cast(), len)).into(),
            _ => return self.gl.TexSubImage2D(target, level, x, y, width, height, format, kind, data),
        };
        self.gl.TexSubImage2D(target, level, x, y, width, height, gl::RGBA, kind, pixels.as_ptr().cast());
    }

    /// Only the width and the height are asked for.
    pub unsafe fn GetTexLevelParameteriv(&self, _target: GLenum, _level: GLint, name: GLenum, out: *mut GLint) {
        let (width, height) = self.sizes.borrow().get(&self.bound.get()).copied().unwrap_or((0, 0));
        *out = if name == gl::TEXTURE_WIDTH { width } else { height };
    }

    /// The depth can't be read in ES: it's given as empty, like at the start of a frame.
    pub unsafe fn GetTexImage(&self, _target: GLenum, _level: GLint, format: GLenum, kind: GLenum, out: *mut c_void) {
        let texture = self.bound.get();
        let (width, height) = self.sizes.borrow().get(&texture).copied().unwrap_or((0, 0));
        if format == gl::DEPTH_COMPONENT {
            std::slice::from_raw_parts_mut(out.cast::<f32>(), (width * height) as usize).fill(1.0);
            return
        }
        let (mut old, mut fbo) = (0, 0);
        self.gl.GetIntegerv(gl::READ_FRAMEBUFFER_BINDING, &mut old);
        self.gl.GenFramebuffers(1, &mut fbo);
        self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, fbo);
        self.gl.FramebufferTexture2D(gl::READ_FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, texture, 0);
        self.gl.ReadPixels(0, 0, width, height, format, kind, out);
        self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, old as _);
        self.gl.DeleteFramebuffers(1, &fbo);
    }
}
