//! Reloaded Player: smooth motion. The game runs at 30 fps; while it draws, every drawing command is
//! recorded, so that an extra picture can be made halfway between two frames without running any
//! game code. Things are matched with the previous frame by the instance that drew them and their order.
//!
//! The same recording serves for the sharp picture (`--sharp`): the frame is drawn again at a multiple of
//! its size, up to that of the window, instead of being stretched. If a frame can't be repeated (something
//! was drawn outside the usual drawing), the stretched one is shown, as always.

use super::*;
use crate::render::untextured;
use std::collections::HashMap;

/// Owner of things that never move (tiles, backgrounds).
pub const STATIC: i32 = i32::MIN;
/// Moves longer than this in one frame are jumps (doors, teleports), not motion.
const MAX_MOVE: f32 = 32.0;

/// The sharp picture is never more than this many times the size of the game's.
const MAX_SCALE: i32 = 8;

#[derive(Clone, Copy, PartialEq)]
struct Group {
    pos: [f32; 2],
    /// From the first corner to the middle: changes sign when a picture is mirrored.
    span: [f32; 2],
    /// From the first corner to the second: changes when a shape gets bigger or smaller around its middle.
    edge: [f32; 2],
    look: ([u32; 2], [u32; 4], usize),
}

#[derive(Clone, Copy)]
struct Slot {
    view: [f32; 16],
    proj: [f32; 16],
    viewproj: [f32; 16],
}

/// Smooth letters (see game/letra.rs), and the small ones that they take the place of.
struct Letters {
    /// Where the small picture is: texture and rectangle.
    atlas: u32,
    rect: [f32; 4],
    texture: GLuint,
    size: [f32; 2],
}

/// How far back everything goes in the halfway picture.
#[derive(Default)]
struct Moves {
    offsets: Vec<Vec<[f32; 2]>>,
    cameras: Vec<([f32; 2], [f32; 2])>,
}

enum Cmd {
    View([i32; 4]),
    Clear(Colour, f32, GLenum),
    Draw {
        state: Box<RenderState>,
        atlas: u32,
        shape: PrimitiveShape,
        vertices: Vec<Vertex>,
        groups: Vec<(usize, i32, usize)>, // first vertex, owner, position among the owner's groups
        slot: usize,
    },
}

#[derive(Default)]
struct Frame {
    valid: bool,
    commands: Vec<Cmd>,
    slots: Vec<Option<Slot>>,
    groups: HashMap<i32, Vec<Group>>,
    owners: HashMap<i32, [f32; 2]>,
}

pub struct Smooth {
    pub recording: bool,
    main_target: bool,
    owner: i32,
    queue_groups: Vec<(usize, i32)>,
    current: Frame,
    previous: Frame,
    framebuffer: Option<(Framebuffer, i32, i32)>,
    /// The screen as it was before drawing the frame (framebuffer, texture and size): some menus don't
    /// clear it, so whatever they don't draw over is still seen.
    before: Option<(GLuint, GLuint, i32, i32)>,
    pub sharp: bool,
    /// Something was drawn after the recording ended: it doesn't have all that is on the screen.
    stale: bool,
    letters: Option<Letters>,
    letters_texture: Option<GLuint>,
    /// The next sprite is a letter: how its corners change in the sharp picture.
    pub next_letter: Option<[[f32; 3]; 4]>,
}

impl Default for Smooth {
    fn default() -> Self {
        Self {
            recording: false,
            main_target: true,
            owner: STATIC,
            queue_groups: Vec::new(),
            current: Frame::default(),
            previous: Frame::default(),
            framebuffer: None,
            before: None,
            sharp: false,
            stale: false,
            letters: None,
            letters_texture: None,
            next_letter: None,
        }
    }
}

impl Smooth {
    pub fn begin(&mut self, same_room: bool) {
        if self.recording {
            // a whole redraw inside a draw event: too unusual to interpolate
            self.current.valid = false;
            return
        }
        self.previous = std::mem::take(&mut self.current);
        self.previous.valid &= same_room;
        self.previous.commands.clear();
        self.current.valid = true;
        self.stale = false;
        self.recording = true;
        self.main_target = true;
        self.owner = STATIC;
        self.queue_groups.clear();
    }

    /// What was drawn until now can't be compared with what comes next.
    pub fn invalidate(&mut self) {
        self.current.valid = false;
    }

    pub fn set_owner(&mut self, owner: i32, x: f64, y: f64) {
        self.owner = owner;
        if self.recording && owner != STATIC {
            self.current.owners.insert(owner, [x as f32, y as f32]);
        }
    }

    pub fn set_target(&mut self, main: bool) {
        self.main_target = main;
    }

    fn active(&mut self) -> bool {
        self.stale |= !self.recording && self.main_target;
        self.recording && self.main_target && self.current.valid
    }

    /// Call right before adding a primitive to the vertex queue.
    pub fn push(&mut self, queue_len: usize) {
        if self.recording {
            self.queue_groups.push((queue_len, self.owner));
        }
    }

    pub fn view(&mut self, port: [i32; 4]) {
        if self.active() {
            self.current.commands.push(Cmd::View(port));
            self.current.slots.push(None);
        }
    }

    pub fn clear(&mut self, colour: Colour, alpha: f64, mask: GLenum) {
        if self.active() {
            self.current.commands.push(Cmd::Clear(colour, alpha as f32, mask));
        }
    }

    pub fn draw(&mut self, state: &RenderState, atlas: u32, shape: PrimitiveShape, buffer: &[Vertex]) {
        let queue_groups = std::mem::take(&mut self.queue_groups);
        if !self.active() {
            return
        }
        let frame = &mut self.current;
        if frame.slots.is_empty() {
            frame.slots.push(None);
        }
        let slot = frame.slots.len() - 1;
        frame.slots[slot].get_or_insert(Slot {
            view: state.view_matrix,
            proj: state.proj_matrix,
            viewproj: state.viewproj_matrix,
        });
        // put the vertices in room coordinates, so that menus scaled by the mod can be compared too
        let m = state.model_matrix;
        let mut vertices = buffer.to_vec();
        for v in &mut vertices {
            let [x, y, z] = v.pos;
            if v.normal[2] != 0.0 {
                let [x, y, _] = v.normal;
                v.normal[0] = x * m[0] + y * m[4];
                v.normal[1] = x * m[1] + y * m[5];
            }
            for i in 0..3 {
                v.pos[i] = x * m[i] + y * m[4 + i] + z * m[8 + i] + m[12 + i];
            }
        }
        let mut state = Box::new(state.clone());
        state.model_matrix = RenderState::default().model_matrix;

        let mut groups = Vec::with_capacity(queue_groups.len());
        for (i, &(start, owner)) in queue_groups.iter().enumerate() {
            let end = queue_groups.get(i + 1).map(|g| g.0).unwrap_or(vertices.len());
            let Some(v) = vertices.get(start) else { continue };
            let list = frame.groups.entry(owner).or_default();
            groups.push((start, owner, list.len()));
            if owner != STATIC {
                let part = &vertices[start..end];
                let middle = |i: usize| part.iter().map(|p| p.pos[i]).sum::<f32>() / part.len() as f32;
                let second = part.get(1).unwrap_or(v);
                list.push(Group {
                    edge: [second.pos[0] - v.pos[0], second.pos[1] - v.pos[1]],
                    span: [middle(0) - v.pos[0], middle(1) - v.pos[1]],
                    pos: [v.pos[0], v.pos[1]],
                    look: (v.tex_coord.map(f32::to_bits), v.atlas_xywh.map(f32::to_bits), end - start),
                });
            }
        }
        frame.commands.push(Cmd::Draw { state, atlas, shape, vertices, groups, slot });
    }
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05
}

/// Half of a move in whole pixels, or None if it is a jump. `scale`: how many pixels of the picture make one of the game.
fn half(d: [f32; 2], scale: f32) -> Option<[f32; 2]> {
    d.iter().all(|v| v.abs() <= MAX_MOVE).then(|| d.map(|v| (v / 2.0 * scale).trunc() / scale))
}

impl Frame {
    /// Whether the frame starts by clearing the screen.
    fn clears(&self) -> bool {
        let clear = |c: &Cmd| matches!(c, Cmd::Clear(_, _, mask) if mask & gl::COLOR_BUFFER_BIT != 0);
        self.commands.iter().find(|c| !matches!(c, Cmd::View(_))).map_or(false, clear)
    }

    /// How far back the camera goes for the halfway picture, as seen by something that follows it:
    /// (shown, whole move).
    fn camera(&self, previous: &Frame, slot: usize, scale: f32) -> ([f32; 2], [f32; 2]) {
        let (Some(Some(now)), Some(Some(old))) = (self.slots.get(slot), previous.slots.get(slot)) else {
            return Default::default()
        };
        let turned = now.view[..12] != old.view[..12] || now.view[1] != 0.0;
        if turned || now.proj != old.proj {
            return Default::default()
        }
        // the matrix holds minus the position of the camera
        let moved = [now.view[12] - old.view[12], now.view[13] - old.view[13]];
        half(moved, scale).map(|h| (h, moved)).unwrap_or_default()
    }

    /// How far back something goes for the halfway picture.
    fn offset(&self, previous: &Frame, camera: [f32; 2], owner: i32, index: usize, scale: f32) -> [f32; 2] {
        if owner == STATIC {
            return [0.0; 2]
        }
        if let (Some(now), Some(old)) = (self.groups.get(&owner), previous.groups.get(&owner)) {
            if let (Some(a), Some(b)) = (now.get(index), old.get(index)) {
                let moved = [b.pos[0] - a.pos[0], b.pos[1] - a.pos[1]];
                let same = now.len() == old.len() && a.look == b.look && near(a.span, b.span) && near(a.edge, b.edge);
                if near(moved, camera) || near(moved, [0.0; 2]) || same {
                    return half(moved, scale).unwrap_or_default()
                }
            }
        }
        match (self.owners.get(&owner), previous.owners.get(&owner)) {
            (Some(a), Some(b)) => half([b[0] - a[0], b[1] - a[1]], scale).unwrap_or_default(),
            _ => [0.0; 2],
        }
    }
}

impl RendererImpl {
    /// Sets everything in OpenGL as `state` says.
    unsafe fn apply_state(&self, state: &RenderState) {
        let toggle = |cap, on: bool| if on { self.gl.Enable(cap) } else { self.gl.Disable(cap) };
        toggle(gl::BLEND, state.alpha_blending);
        self.gl.BlendFunc(state.blend_mode.0.into(), state.blend_mode.1.into());
        toggle(gl::DEPTH_TEST, state.depth_test.into());
        toggle(gl::CULL_FACE, state.culling);
        self.gl.DepthMask(state.write_depth as _);
        self.gl.BindBuffer(gl::UNIFORM_BUFFER, self.buf_state);
        self.gl.BufferData(
            gl::UNIFORM_BUFFER,
            offset_of!(RenderState, end_of_uniform) as _,
            (state as *const RenderState).cast(),
            gl::STATIC_DRAW,
        );
    }

    unsafe fn smooth_framebuffer(&mut self, width: i32, height: i32) -> Framebuffer {
        if let Some((fb, w, h)) = self.smooth.framebuffer {
            if (w, h) == (width, height) {
                return fb
            }
            self.gl.DeleteTextures(1, &fb.texture);
            self.gl.DeleteTextures(1, &fb.zbuf);
            self.gl.DeleteFramebuffers(1, &fb.fbo);
        }
        let mut fb = Framebuffer { texture: 0, zbuf: 0, fbo: 0 };
        self.gl.GenTextures(1, &mut fb.texture);
        self.gl.BindTexture(gl::TEXTURE_2D, fb.texture);
        self.gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR as _);
        let (rgba, byte) = (gl::RGBA, gl::UNSIGNED_BYTE);
        self.gl.TexImage2D(gl::TEXTURE_2D, 0, rgba as _, width, height, 0, rgba, byte, ptr::null());
        self.gl.GenTextures(1, &mut fb.zbuf);
        self.gl.BindTexture(gl::TEXTURE_2D, fb.zbuf);
        let (depth, float) = (gl::DEPTH_COMPONENT, gl::FLOAT);
        self.gl.TexImage2D(gl::TEXTURE_2D, 0, self.zbuf_format, width, height, 0, depth, float, ptr::null());
        self.gl.GenFramebuffers(1, &mut fb.fbo);
        self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, fb.fbo);
        for (attachment, texture) in [(gl::COLOR_ATTACHMENT0, fb.texture), (gl::DEPTH_ATTACHMENT, fb.zbuf)] {
            self.gl.FramebufferTexture2D(gl::READ_FRAMEBUFFER, attachment, gl::TEXTURE_2D, texture, 0);
        }
        self.smooth.framebuffer = Some((fb, width, height));
        fb
    }

    /// Keeps a copy of the screen as it is. Call before drawing a frame.
    pub fn save_before(&mut self) {
        if self.smooth.recording {
            return
        }
        unsafe {
            let (width, height) = self.framebuffer_size();
            let mut target = 0;
            self.gl.GetIntegerv(gl::DRAW_FRAMEBUFFER_BINDING, &mut target);
            let (mut fbo, mut texture, w, h) = self.smooth.before.unwrap_or_default();
            if fbo == 0 {
                self.gl.GenTextures(1, &mut texture);
                self.gl.GenFramebuffers(1, &mut fbo);
            }
            self.gl.BindFramebuffer(gl::DRAW_FRAMEBUFFER, fbo);
            if (w, h) != (width, height) {
                self.gl.BindTexture(gl::TEXTURE_2D, texture);
                self.gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as _);
                let (rgba, byte) = (gl::RGBA, gl::UNSIGNED_BYTE);
                self.gl.TexImage2D(gl::TEXTURE_2D, 0, rgba as _, width, height, 0, rgba, byte, ptr::null());
                self.gl.FramebufferTexture2D(gl::DRAW_FRAMEBUFFER, gl::COLOR_ATTACHMENT0, gl::TEXTURE_2D, texture, 0);
                self.smooth.before = Some((fbo, texture, width, height));
            }
            self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, self.framebuffer.fbo);
            self.gl.Disable(gl::SCISSOR_TEST);
            self.gl.BlitFramebuffer(0, 0, width, height, 0, 0, width, height, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            self.gl.Enable(gl::SCISSOR_TEST);
            self.gl.BindFramebuffer(gl::DRAW_FRAMEBUFFER, target as _);
        }
    }

    /// A frame whose textures were deleted after being drawn can't be repeated.
    fn repeatable(&self, frame: &Frame) -> bool {
        let missing = |c: &Cmd| matches!(c, Cmd::Draw { atlas, .. } if !matches!(self.texture_ids.get(*atlas as usize), Some(Some(_))));
        !frame.commands.iter().any(missing)
    }

    unsafe fn framebuffer_size(&self) -> (i32, i32) {
        let (mut width, mut height) = (0, 0);
        self.gl.BindTexture(gl::TEXTURE_2D, self.framebuffer.texture);
        self.gl.GetTexLevelParameteriv(gl::TEXTURE_2D, 0, gl::TEXTURE_WIDTH, &mut width);
        self.gl.GetTexLevelParameteriv(gl::TEXTURE_2D, 0, gl::TEXTURE_HEIGHT, &mut height);
        (width, height)
    }

    /// Size of the sharp picture: how many times the game's, 1 if it isn't used.
    fn sharp_scale(&self, window_width: u32, window_height: u32, scaling: Scaling) -> i32 {
        if !self.smooth.sharp {
            return 1
        }
        let (width, height) = unsafe { self.framebuffer_size() };
        if width <= 0 || height <= 0 {
            return 1
        }
        let (x, y) = (f64::from(window_width) / f64::from(width), f64::from(window_height) / f64::from(height));
        let shown = match scaling {
            Scaling::Fixed(scale) => scale,
            Scaling::Aspect(_) => x.min(y),
            Scaling::Full => x.max(y),
        };
        let limit = (self.max_texture_size() as i32 / width.max(height)).clamp(1, MAX_SCALE);
        ((shown - 0.001).ceil() as i32).clamp(1, limit)
    }

    /// Draws a recorded frame in the framebuffer of this file, `scale` times bigger.
    unsafe fn replay(&mut self, frame: &Frame, moves: &Moves, scale: i32) -> Framebuffer {
        let (width, height) = self.framebuffer_size();
        let (width, height) = (width * scale, height * scale);
        let (mut target, mut viewport, mut scissor) = (0, [0; 4], [0; 4]);
        self.gl.GetIntegerv(gl::DRAW_FRAMEBUFFER_BINDING, &mut target);
        self.gl.GetIntegerv(gl::VIEWPORT, viewport.as_mut_ptr());
        self.gl.GetIntegerv(gl::SCISSOR_BOX, scissor.as_mut_ptr());
        let fb = self.smooth_framebuffer(width, height);
        self.gl.BindFramebuffer(gl::DRAW_FRAMEBUFFER, fb.fbo);
        self.gl.Viewport(0, 0, width, height);
        self.gl.Scissor(0, 0, width, height);
        self.gl.DepthMask(gl::TRUE);
        self.gl.ClearColor(0.0, 0.0, 0.0, 1.0);
        self.gl.Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
        if let (Some((before, _, w, h)), false) = (self.smooth.before, frame.clears()) {
            self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, before);
            self.gl.BlitFramebuffer(0, 0, w, h, 0, 0, width, height, gl::COLOR_BUFFER_BIT, gl::NEAREST);
            self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, self.framebuffer.fbo);
        }

        // size of the view being drawn, in the game's pixels
        let mut view = [(width / scale) as f32, (height / scale) as f32];
        for (index, command) in frame.commands.iter().enumerate() {
            match command {
                Cmd::View([x, y, w, h]) => {
                    if *x >= 0 && *y >= 0 && *w >= 0 && *h >= 0 {
                        view = [*w as f32, *h as f32];
                        self.gl.Viewport(*x * scale, *y * scale, *w * scale, *h * scale);
                        self.gl.Scissor(*x * scale, *y * scale, *w * scale, *h * scale);
                    }
                },
                Cmd::Clear(c, alpha, mask) => {
                    self.gl.DepthMask(gl::TRUE);
                    self.gl.ClearColor(c.r as f32, c.g as f32, c.b as f32, *alpha);
                    self.gl.Clear(*mask);
                },
                Cmd::Draw { state, atlas, shape, vertices, groups, slot } => {
                    let mut vertices = vertices.clone();
                    if let Some(offsets) = moves.offsets.get(index) {
                        for (i, (&(start, ..), o)) in groups.iter().zip(offsets).enumerate() {
                            if *o != [0.0; 2] {
                                let end = groups.get(i + 1).map(|g| g.0).unwrap_or(vertices.len());
                                for v in &mut vertices[start..end] {
                                    v.pos[0] += o[0];
                                    v.pos[1] += o[1];
                                }
                            }
                        }
                    }
                    let mut state = state.clone();
                    // only what is drawn with the room's own camera follows it
                    let camera = moves.cameras.get(*slot).map(|c| c.0).unwrap_or_default();
                    let own = frame.slots[*slot].map(|s| s.viewproj == state.viewproj_matrix).unwrap_or(false);
                    if own && camera != [0.0; 2] {
                        let mut shift = RenderState::default().model_matrix;
                        shift[12] = -camera[0];
                        shift[13] = -camera[1];
                        state.viewproj_matrix = mat4mult(shift, state.viewproj_matrix);
                    }
                    if scale == 1 {
                        self.replay_buffer(&state, *atlas, *shape, &vertices);
                    } else {
                        self.replay_sharp(state, *atlas, *shape, vertices, view);
                    }
                },
            }
        }

        // put everything back as the game left it
        let state = self.queue_render_state.clone();
        self.apply_state(&state);
        self.gl.BindFramebuffer(gl::DRAW_FRAMEBUFFER, target as _);
        self.gl.Viewport(viewport[0], viewport[1], viewport[2], viewport[3]);
        self.gl.Scissor(scissor[0], scissor[1], scissor[2], scissor[3]);
        fb
    }

    unsafe fn replay_buffer(&mut self, state: &RenderState, atlas: u32, shape: PrimitiveShape, vertices: &[Vertex]) {
        self.apply_state(state);
        let old = std::mem::replace(&mut self.queue_render_state.interpolate_pixels, state.interpolate_pixels);
        let stale = self.smooth.stale;
        self.draw_buffer(atlas, shape, vertices);
        self.smooth.stale = stale;
        self.queue_render_state.interpolate_pixels = old;
    }

    /// Like `replay_buffer`, for a picture bigger than the game's: shapes keep the pixels they cover in the
    /// game's size (a line is as thick as one of its pixels) and letters are taken from their big picture.
    unsafe fn replay_sharp(
        &mut self,
        mut state: Box<RenderState>,
        atlas: u32,
        shape: PrimitiveShape,
        mut vertices: Vec<Vertex>,
        view: [f32; 2],
    ) {
        let m = state.viewproj_matrix;
        let flat = m[3] == 0.0 && m[7] == 0.0 && m[11] == 0.0 && m[15] == 1.0;
        if !flat || state.lighting.into() || view[0] <= 0.0 || view[1] <= 0.0 {
            return self.replay_buffer(&state, atlas, shape, &vertices)
        }
        let letters = self.smooth.letters.as_ref().filter(|l| l.atlas == atlas).map(|l| (l.rect, l.size, l.texture));
        let is_letter = |v: &Vertex| matches!(letters, Some(l) if v.normal[2] != 0.0 && v.atlas_xywh == l.0);
        for v in vertices.iter_mut().filter(|v| is_letter(v)) {
            v.pos[0] += v.normal[0];
            v.pos[1] += v.normal[1];
        }
        // from here on, positions are in the game's pixels (from the bottom left of the view)
        for v in &mut vertices {
            let [x, y, z] = v.pos;
            let p = |i: usize| x * m[i] + y * m[4 + i] + z * m[8 + i] + m[12 + i];
            v.pos = [(p(0) + 1.0) / 2.0 * view[0], (p(1) + 1.0) / 2.0 * view[1], p(2)];
        }
        state.viewproj_matrix = [
            2.0 / view[0], 0.0, 0.0, 0.0,
            0.0, 2.0 / view[1], 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            -1.0, -1.0, 0.0, 1.0,
        ];
        let vertices = match shape {
            PrimitiveShape::Point => vertices.iter().flat_map(point_square).collect(),
            PrimitiveShape::Line => vertices.chunks_exact(2).flat_map(|l| line_strip(&l[0], &l[1])).collect(),
            PrimitiveShape::Triangle => {
                vertices.chunks_exact_mut(3).for_each(align_triangle);
                vertices
            },
        };
        if !matches!(shape, PrimitiveShape::Triangle) {
            state.culling = false;
        }

        // runs of triangles that are letters, or that aren't
        let Some((_, size, texture)) = letters else {
            return self.replay_buffer(&state, atlas, PrimitiveShape::Triangle, &vertices)
        };
        let mut start = 0;
        while start < vertices.len() {
            let letter = is_letter(&vertices[start]);
            let mut end = start;
            while end < vertices.len() && is_letter(&vertices[end]) == letter {
                end += 3;
            }
            if letter {
                let mut run = vertices[start..end].to_vec();
                run.retain(|v| v.normal[2] > 0.0);
                for v in &mut run {
                    let place = v.normal[2] as u32 - 1;
                    v.tex_coord = [(place % 2049 * 2) as f32 / size[0], (place / 2049 * 2) as f32 / size[1]];
                    v.atlas_xywh = [0.0, 0.0, size[0], size[1]];
                }
                self.apply_state(&state);
                self.gl.BindTexture(gl::TEXTURE_2D, texture);
                self.gl.BufferData(gl::ARRAY_BUFFER, (size_of::<Vertex>() * run.len()) as _, run.as_ptr().cast(), gl::STREAM_DRAW);
                self.gl.DrawArrays(gl::TRIANGLES, 0, run.len() as i32);
            } else {
                self.replay_buffer(&state, atlas, PrimitiveShape::Triangle, &vertices[start..end]);
            }
            start = end;
        }
    }

    /// Gives the big picture of the letters. `atlas_ref` is the small one, already uploaded.
    pub fn set_letters(&mut self, atlas_ref: AtlasRef, picture: Option<(&[u8], u32, u32)>) {
        self.smooth.letters = None;
        let Some(rect) = self.get_rect(atlas_ref).copied() else { return };
        unsafe {
            if let (None, Some((pixels, width, height))) = (self.smooth.letters_texture, picture) {
                if width.max(height) > self.max_texture_size() {
                    return
                }
                let mut texture = 0;
                self.gl.GenTextures(1, &mut texture);
                self.gl.BindTexture(gl::TEXTURE_2D, texture);
                self.gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR_MIPMAP_LINEAR as _);
                self.gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as _);
                self.gl.TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAX_LEVEL, 3);
                let (rgba, byte) = (gl::RGBA, gl::UNSIGNED_BYTE);
                self.gl.TexImage2D(gl::TEXTURE_2D, 0, rgba as _, width as _, height as _, 0, rgba, byte, pixels.as_ptr().cast());
                self.gl.GenerateMipmap(gl::TEXTURE_2D);
                assert_eq!(self.gl.GetError(), 0);
                self.smooth.letters_texture = Some(texture);
            }
            let Some(texture) = self.smooth.letters_texture else { return };
            let (mut width, mut height) = (0, 0);
            self.gl.BindTexture(gl::TEXTURE_2D, texture);
            self.gl.GetTexLevelParameteriv(gl::TEXTURE_2D, 0, gl::TEXTURE_WIDTH, &mut width);
            self.gl.GetTexLevelParameteriv(gl::TEXTURE_2D, 0, gl::TEXTURE_HEIGHT, &mut height);
            let size = [width as f32, height as f32];
            self.smooth.letters = Some(Letters { atlas: rect.atlas_id, rect: rect.into(), texture, size });
        }
    }

    /// Shows the last frame drawn at the size of the window. False if it can't.
    pub fn present_sharp(&mut self, window_width: u32, window_height: u32, scaling: Scaling) -> bool {
        self.flush_queue();
        let scale = self.sharp_scale(window_width, window_height, scaling);
        let now = &self.smooth.current;
        if scale == 1 || self.smooth.recording || self.smooth.stale || !now.valid || !self.repeatable(now) {
            return false
        }
        let frame = std::mem::take(&mut self.smooth.current);
        self.show(&frame, &Moves::default(), scale, window_width, window_height, scaling);
        self.smooth.current = frame;
        true
    }

    /// The last frame drawn, `scale` times bigger (RGBA, from the top).
    #[cfg(feature = "fotos")]
    pub fn sharp_pixels(&mut self, scale: i32) -> Option<(Vec<u8>, u32, u32)> {
        self.flush_queue();
        let now = &self.smooth.current;
        if self.smooth.recording || self.smooth.stale || !now.valid || !self.repeatable(now) {
            return None
        }
        let frame = std::mem::take(&mut self.smooth.current);
        let (width, height) = unsafe { self.framebuffer_size() };
        let (width, height) = (width * scale, height * scale);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        unsafe {
            let fb = self.replay(&frame, &Moves::default(), scale);
            self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, fb.fbo);
            self.gl.ReadPixels(0, 0, width, height, gl::RGBA, gl::UNSIGNED_BYTE, pixels.as_mut_ptr().cast());
            self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, self.framebuffer.fbo);
        }
        self.smooth.current = frame;
        let rows: Vec<u8> = pixels.chunks_exact(width as usize * 4).rev().flatten().copied().collect();
        Some((rows, width as u32, height as u32))
    }

    fn show(&mut self, frame: &Frame, moves: &Moves, scale: i32, width: u32, height: u32, scaling: Scaling) {
        unsafe {
            let fb = self.replay(frame, moves, scale);
            let main = std::mem::replace(&mut self.framebuffer, fb);
            let scaling = match scaling {
                Scaling::Fixed(s) => Scaling::Fixed(s / f64::from(scale)),
                s => s,
            };
            self.present_framebuffer(width, height, scaling, scale > 1);
            self.framebuffer = main;
            self.gl.BindFramebuffer(gl::READ_FRAMEBUFFER, self.framebuffer.fbo);
        }
    }

    /// Shows the picture halfway between the last two frames. False if there is nothing to show.
    pub fn present_halfway(&mut self, window_width: u32, window_height: u32, scaling: Scaling) -> bool {
        self.flush_queue();
        let scale = self.sharp_scale(window_width, window_height, scaling);
        let (now, old) = (&self.smooth.current, &self.smooth.previous);
        if self.smooth.recording || !now.valid || !old.valid || now.slots.len() != old.slots.len() || !self.repeatable(now) {
            return false
        }
        let times = scale as f32;
        let cameras: Vec<_> = (0..now.slots.len()).map(|i| now.camera(old, i, times)).collect();
        let mut moving = cameras.iter().any(|c| c.0 != [0.0; 2]);
        let offsets: Vec<Vec<[f32; 2]>> = now
            .commands
            .iter()
            .map(|c| match c {
                Cmd::Draw { groups, slot, .. } => {
                    groups.iter().map(|&(_, owner, i)| now.offset(old, cameras[*slot].1, owner, i, times)).collect()
                },
                _ => Vec::new(),
            })
            .collect();
        moving |= offsets.iter().flatten().any(|o| *o != [0.0; 2]);
        if !moving {
            return false
        }

        let frame = std::mem::take(&mut self.smooth.current);
        self.show(&frame, &Moves { offsets, cameras }, scale, window_width, window_height, scaling);
        // it is still needed to compare with the next one, and to show it sharp
        self.smooth.current = frame;
        true
    }
}

/// Rectangles cover whole pixels of the game, so that there are no gaps next to the pictures.
fn align_triangle(t: &mut [Vertex]) {
    if t.iter().any(|v| !untextured(v)) {
        return
    }
    let same = |axis: usize| (0..3).any(|i| (t[i].pos[axis] - t[(i + 1) % 3].pos[axis]).abs() < 0.001);
    if same(0) && same(1) {
        for v in t {
            v.pos[0] = (v.pos[0] - 0.5).ceil();
            v.pos[1] = (v.pos[1] - 0.5).ceil();
        }
    }
}

/// The pixel that a point covers.
fn point_square(p: &Vertex) -> [Vertex; 6] {
    let [x, y] = [p.pos[0].floor(), p.pos[1].floor()];
    square(*p, *p, [x, y], [x + 1.0, y], [x + 1.0, y + 1.0], [x, y + 1.0])
}

/// The pixels that a line covers, as one strip as thick as a pixel.
fn line_strip(a: &Vertex, b: &Vertex) -> [Vertex; 6] {
    let along = usize::from((b.pos[1] - a.pos[1]).abs() > (b.pos[0] - a.pos[0]).abs());
    let across = 1 - along;
    let (start, end) = (a.pos[along], b.pos[along]);
    // a pixel is covered if the line goes over its middle; the last one isn't
    let edge = |v: f32| if end >= start { (v - 0.5).ceil() } else { (v - 0.5).floor() + 1.0 };
    let side = |v: f32, w: f32| if a.pos[across] == b.pos[across] { (v.floor(), v.floor() + 1.0) } else { (v - w, v + w) };
    let corner = |v: f32, w: f32| if along == 0 { [v, w] } else { [w, v] };
    let (s, e) = (edge(start), edge(end));
    let ((a1, a2), (b1, b2)) = (side(a.pos[across], 0.5), side(b.pos[across], 0.5));
    square(*a, *b, corner(s, a1), corner(e, b1), corner(e, b2), corner(s, a2))
}

/// Two triangles: corners 1 and 4 are like `a`; 2 and 3, like `b`.
fn square(a: Vertex, b: Vertex, p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], p4: [f32; 2]) -> [Vertex; 6] {
    let at = |v: Vertex, p: [f32; 2]| Vertex { pos: [p[0], p[1], v.pos[2]], ..v };
    [at(a, p1), at(b, p2), at(b, p3), at(a, p1), at(b, p3), at(a, p4)]
}
