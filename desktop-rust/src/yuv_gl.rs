use std::sync::{Arc, Mutex};

use eframe::egui_glow;
use eframe::glow::{self, HasContext};
use egui::{Rect, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AspectMode {
    Fit,
    Fill,
    Stretch,
}

impl AspectMode {
    pub fn next(self) -> Self {
        match self {
            AspectMode::Fit => AspectMode::Fill,
            AspectMode::Fill => AspectMode::Stretch,
            AspectMode::Stretch => AspectMode::Fit,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AspectMode::Fit => "Fit",
            AspectMode::Fill => "Fill",
            AspectMode::Stretch => "Stretch",
        }
    }
}

pub struct YuvFrame {
    pub width: usize,
    pub height: usize,
    pub yuv: Vec<u8>,
    pub full_range: bool,
    pub frame_index: u64,
}

struct GlState {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    tex_y: glow::Texture,
    tex_u: glow::Texture,
    tex_v: glow::Texture,
    u_tex_y: Option<glow::UniformLocation>,
    u_tex_u: Option<glow::UniformLocation>,
    u_tex_v: Option<glow::UniformLocation>,
    u_full_range: Option<glow::UniformLocation>,
    u_uv_scale: Option<glow::UniformLocation>,
    u_uv_offset: Option<glow::UniformLocation>,
    tex_w: i32,
    tex_h: i32,
    last_frame_idx: u64,
}

/// Zero-CPU-conversion OpenGL YUV420P -> RGB shader renderer shared across player sessions.
/// Eliminates the 3.7 MB/frame RGBA pipe + ColorImage heap loop that bottlenecked CPU playback.
pub struct YuvGlRenderer {
    gl_state: Option<GlState>,
    current: Arc<Mutex<Option<YuvFrame>>>,
    compile_failed: bool,
}

// Safety: OpenGL handles inside `gl_state` are only ever touched on the UI/GL thread inside
// `egui_glow::CallbackFn`. `current` is protected by a `Mutex`.
unsafe impl Send for YuvGlRenderer {}
unsafe impl Sync for YuvGlRenderer {}

impl YuvGlRenderer {
    pub fn new() -> Self {
        Self {
            gl_state: None,
            current: Arc::new(Mutex::new(None)),
            compile_failed: false,
        }
    }

    pub fn frame_slot(&self) -> Arc<Mutex<Option<YuvFrame>>> {
        Arc::clone(&self.current)
    }

    pub fn reset_frame_counter(&mut self) {
        if let Ok(mut g) = self.current.lock() {
            *g = None;
        }
        if let Some(st) = &mut self.gl_state {
            st.last_frame_idx = 0;
        }
    }

    pub fn paint(&mut self, gl: &glow::Context, dst_w: f32, dst_h: f32, aspect: AspectMode) {
        if self.compile_failed {
            return;
        }
        if self.gl_state.is_none() {
            match unsafe { init_gl(gl) } {
                Ok(st) => self.gl_state = Some(st),
                Err(_) => {
                    self.compile_failed = true;
                    return;
                }
            }
        }
        let Some(st) = self.gl_state.as_mut() else {
            return;
        };

        let mut full_range = false;
        let mut frame_w = st.tex_w;
        let mut frame_h = st.tex_h;
        let mut has_frame = st.tex_w > 0 && st.tex_h > 0;

        if let Ok(g) = self.current.lock() {
            if let Some(frame) = g.as_ref() {
                has_frame = true;
                full_range = frame.full_range;
                frame_w = frame.width as i32;
                frame_h = frame.height as i32;
                if frame.frame_index != st.last_frame_idx && frame.width > 0 && frame.height > 0 {
                    let y_len = frame.width * frame.height;
                    let cw = frame.width / 2;
                    let ch = frame.height / 2;
                    let uv_len = cw * ch;
                    if frame.yuv.len() >= y_len + uv_len * 2 {
                        let y_plane = &frame.yuv[..y_len];
                        let u_plane = &frame.yuv[y_len..y_len + uv_len];
                        let v_plane = &frame.yuv[y_len + uv_len..y_len + uv_len * 2];
                        unsafe {
                            let resize = st.tex_w != frame_w || st.tex_h != frame_h;
                            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
                            upload_plane(gl, st.tex_y, glow::TEXTURE0, frame_w, frame_h, y_plane, resize);
                            upload_plane(gl, st.tex_u, glow::TEXTURE1, cw as i32, ch as i32, u_plane, resize);
                            upload_plane(gl, st.tex_v, glow::TEXTURE2, cw as i32, ch as i32, v_plane, resize);
                            st.tex_w = frame_w;
                            st.tex_h = frame_h;
                            st.last_frame_idx = frame.frame_index;
                        }
                    }
                }
            }
        }

        if !has_frame || frame_w <= 0 || frame_h <= 0 || dst_w <= 0.0 || dst_h <= 0.0 {
            return;
        }

        // Compute UV crop/scale for Fill mode (Fit is handled by `PaintCallback::rect`).
        let (uv_sx, uv_sy, uv_ox, uv_oy) = match aspect {
            AspectMode::Fill => {
                let vid_ar = frame_w as f32 / frame_h as f32;
                let dst_ar = dst_w / dst_h;
                if dst_ar > vid_ar {
                    let sy = vid_ar / dst_ar;
                    (1.0, sy, 0.0, (1.0 - sy) * 0.5)
                } else {
                    let sx = dst_ar / vid_ar;
                    (sx, 1.0, (1.0 - sx) * 0.5, 0.0)
                }
            }
            AspectMode::Fit | AspectMode::Stretch => (1.0, 1.0, 0.0, 0.0),
        };

        unsafe {
            gl.use_program(Some(st.program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(st.tex_y));
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(st.tex_u));
            gl.active_texture(glow::TEXTURE2);
            gl.bind_texture(glow::TEXTURE_2D, Some(st.tex_v));

            if let Some(u) = &st.u_tex_y {
                gl.uniform_1_i32(Some(u), 0);
            }
            if let Some(u) = &st.u_tex_u {
                gl.uniform_1_i32(Some(u), 1);
            }
            if let Some(u) = &st.u_tex_v {
                gl.uniform_1_i32(Some(u), 2);
            }
            if let Some(u) = &st.u_full_range {
                gl.uniform_1_i32(Some(u), if full_range { 1 } else { 0 });
            }
            if let Some(u) = &st.u_uv_scale {
                gl.uniform_2_f32(Some(u), uv_sx, uv_sy);
            }
            if let Some(u) = &st.u_uv_offset {
                gl.uniform_2_f32(Some(u), uv_ox, uv_oy);
            }

            gl.bind_vertex_array(Some(st.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(st.vbo));
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
        }
    }

    pub fn make_paint_callback(
        renderer: Arc<Mutex<Self>>,
        container: Rect,
        video_size: (usize, usize),
        aspect: AspectMode,
    ) -> egui::PaintCallback {
        let draw_rect = match aspect {
            AspectMode::Fit if video_size.0 > 0 && video_size.1 > 0 => {
                let vid_sz = Vec2::new(video_size.0 as f32, video_size.1 as f32);
                let scale = (container.width() / vid_sz.x).min(container.height() / vid_sz.y);
                Rect::from_center_size(container.center(), vid_sz * scale)
            }
            _ => container,
        };
        let rw = draw_rect.width();
        let rh = draw_rect.height();

        let cb = egui_glow::CallbackFn::new(move |_info, painter| {
            if let Ok(mut r) = renderer.lock() {
                r.paint(painter.gl(), rw, rh, aspect);
            }
        });
        egui::PaintCallback {
            rect: draw_rect,
            callback: Arc::new(cb),
        }
    }
}

unsafe fn upload_plane(
    gl: &glow::Context,
    tex: glow::Texture,
    unit: u32,
    w: i32,
    h: i32,
    data: &[u8],
    resize: bool,
) {
    unsafe {
        gl.active_texture(unit);
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        if resize {
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8 as i32,
                w,
                h,
                0,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(data)),
            );
        } else {
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                w,
                h,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(data)),
            );
        }
    }
}

unsafe fn make_plane_tex(gl: &glow::Context) -> Result<glow::Texture, String> {
    unsafe {
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
        Ok(tex)
    }
}

unsafe fn init_gl(gl: &glow::Context) -> Result<GlState, String> {
    unsafe {
        let sv = egui_glow::ShaderVersion::get(gl);
        let decl = sv.version_declaration();
        let modern = sv.is_new_shader_interface();

        let (vert_src, frag_src) = if modern {
            (
                format!(
                    "{decl}\n\
                    in vec2 a_pos;\n\
                    in vec2 a_uv;\n\
                    uniform vec2 u_uv_scale;\n\
                    uniform vec2 u_uv_offset;\n\
                    out vec2 v_uv;\n\
                    void main() {{\n\
                        gl_Position = vec4(a_pos, 0.0, 1.0);\n\
                        v_uv = a_uv * u_uv_scale + u_uv_offset;\n\
                    }}\n"
                ),
                format!(
                    "{decl}\n\
                    precision mediump float;\n\
                    in vec2 v_uv;\n\
                    uniform sampler2D u_tex_y;\n\
                    uniform sampler2D u_tex_u;\n\
                    uniform sampler2D u_tex_v;\n\
                    uniform int u_full_range;\n\
                    out vec4 f_color;\n\
                    void main() {{\n\
                        float y = texture(u_tex_y, v_uv).r;\n\
                        float u = texture(u_tex_u, v_uv).r - 0.5;\n\
                        float v = texture(u_tex_v, v_uv).r - 0.5;\n\
                        vec3 rgb;\n\
                        if (u_full_range == 1) {{\n\
                            rgb = vec3(\n\
                                y + 1.402 * v,\n\
                                y - 0.344136 * u - 0.714136 * v,\n\
                                y + 1.772 * u\n\
                            );\n\
                        }} else {{\n\
                            float yl = (y - 0.0627451) * 1.1643835;\n\
                            rgb = vec3(\n\
                                yl + 1.792741 * v,\n\
                                yl - 0.213249 * u - 0.532909 * v,\n\
                                yl + 2.112402 * u\n\
                            );\n\
                        }}\n\
                        f_color = vec4(clamp(rgb, 0.0, 1.0), 1.0);\n\
                    }}\n"
                ),
            )
        } else {
            (
                format!(
                    "{decl}\n\
                    attribute vec2 a_pos;\n\
                    attribute vec2 a_uv;\n\
                    uniform vec2 u_uv_scale;\n\
                    uniform vec2 u_uv_offset;\n\
                    varying vec2 v_uv;\n\
                    void main() {{\n\
                        gl_Position = vec4(a_pos, 0.0, 1.0);\n\
                        v_uv = a_uv * u_uv_scale + u_uv_offset;\n\
                    }}\n"
                ),
                format!(
                    "{decl}\n\
                    precision mediump float;\n\
                    varying vec2 v_uv;\n\
                    uniform sampler2D u_tex_y;\n\
                    uniform sampler2D u_tex_u;\n\
                    uniform sampler2D u_tex_v;\n\
                    uniform int u_full_range;\n\
                    void main() {{\n\
                        float y = texture2D(u_tex_y, v_uv).r;\n\
                        float u = texture2D(u_tex_u, v_uv).r - 0.5;\n\
                        float v = texture2D(u_tex_v, v_uv).r - 0.5;\n\
                        vec3 rgb;\n\
                        if (u_full_range == 1) {{\n\
                            rgb = vec3(\n\
                                y + 1.402 * v,\n\
                                y - 0.344136 * u - 0.714136 * v,\n\
                                y + 1.772 * u\n\
                            );\n\
                        }} else {{\n\
                            float yl = (y - 0.0627451) * 1.1643835;\n\
                            rgb = vec3(\n\
                                yl + 1.792741 * v,\n\
                                yl - 0.213249 * u - 0.532909 * v,\n\
                                yl + 2.112402 * u\n\
                            );\n\
                        }}\n\
                        gl_FragColor = vec4(clamp(rgb, 0.0, 1.0), 1.0);\n\
                    }}\n"
                ),
            )
        };

        let program = gl.create_program()?;
        let vs = gl.create_shader(glow::VERTEX_SHADER)?;
        gl.shader_source(vs, &vert_src);
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            return Err(gl.get_shader_info_log(vs));
        }
        let fs = gl.create_shader(glow::FRAGMENT_SHADER)?;
        gl.shader_source(fs, &frag_src);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            return Err(gl.get_shader_info_log(fs));
        }
        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }

        // Fullscreen quad: (x, y, u, v) — v flipped so top row of YUV maps to top of screen.
        let vertices: [f32; 16] = [
            -1.0, -1.0, 0.0, 1.0,
             1.0, -1.0, 1.0, 1.0,
            -1.0,  1.0, 0.0, 0.0,
             1.0,  1.0, 1.0, 0.0,
        ];
        let v_bytes = std::slice::from_raw_parts(
            vertices.as_ptr() as *const u8,
            std::mem::size_of_val(&vertices),
        );
        let vao = gl.create_vertex_array()?;
        gl.bind_vertex_array(Some(vao));
        let vbo = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, v_bytes, glow::STATIC_DRAW);

        let stride = (4 * std::mem::size_of::<f32>()) as i32;
        if let Some(loc) = gl.get_attrib_location(program, "a_pos") {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, stride, 0);
        }
        if let Some(loc) = gl.get_attrib_location(program, "a_uv") {
            gl.enable_vertex_attrib_array(loc);
            gl.vertex_attrib_pointer_f32(loc, 2, glow::FLOAT, false, stride, 8);
        }
        gl.bind_vertex_array(None);

        let tex_y = make_plane_tex(gl)?;
        let tex_u = make_plane_tex(gl)?;
        let tex_v = make_plane_tex(gl)?;

        Ok(GlState {
            u_tex_y: gl.get_uniform_location(program, "u_tex_y"),
            u_tex_u: gl.get_uniform_location(program, "u_tex_u"),
            u_tex_v: gl.get_uniform_location(program, "u_tex_v"),
            u_full_range: gl.get_uniform_location(program, "u_full_range"),
            u_uv_scale: gl.get_uniform_location(program, "u_uv_scale"),
            u_uv_offset: gl.get_uniform_location(program, "u_uv_offset"),
            program,
            vao,
            vbo,
            tex_y,
            tex_u,
            tex_v,
            tex_w: 0,
            tex_h: 0,
            last_frame_idx: 0,
        })
    }
}
