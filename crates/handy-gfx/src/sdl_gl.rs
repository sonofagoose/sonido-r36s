//! Minimal `dlopen("libSDL2-2.0.so.0")` + OpenGL ES 2/3 single-pass triangle renderer.
//!
//! Links zero target graphics libraries at build time so `aarch64` cross-builds
//! need only `libc`, `libdl`, and `libm`.

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::ptr;

use handy_core::{Button, RawInput};
use libloading::Library;

use crate::canvas::{Canvas, LOGICAL_H, LOGICAL_W, Vertex};

const SDL_INIT_VIDEO: u32 = 0x0000_0020;
const SDL_WINDOW_OPENGL: u32 = 0x0000_0002;
const SDL_WINDOW_FULLSCREEN: u32 = 0x0000_0001;
const SDL_WINDOW_SHOWN: u32 = 0x0000_0004;
const SDL_WINDOWPOS_CENTERED: c_int = 0x2FFF_0000;

const SDL_GL_RED_SIZE: c_int = 0;
const SDL_GL_GREEN_SIZE: c_int = 1;
const SDL_GL_BLUE_SIZE: c_int = 2;
const SDL_GL_DOUBLEBUFFER: c_int = 5;
const SDL_GL_CONTEXT_MAJOR_VERSION: c_int = 17;
const SDL_GL_CONTEXT_MINOR_VERSION: c_int = 18;
const SDL_GL_CONTEXT_PROFILE_MASK: c_int = 21;
const SDL_GL_CONTEXT_PROFILE_ES: c_int = 4;

const SDL_QUIT: u32 = 0x100;

// SDL scancodes for desktop keyboard preview
const SC_A: usize = 4;
const SC_D: usize = 7;
const SC_E: usize = 8;
const SC_F: usize = 9;
const SC_G: usize = 10;
const SC_H: usize = 11;
const SC_J: usize = 13;
const SC_K: usize = 14;
const SC_Q: usize = 20;
const SC_R: usize = 21;
const SC_S: usize = 22;
const SC_U: usize = 24;
const SC_W: usize = 26;
const SC_Z: usize = 29;
const SC_1: usize = 30;
const SC_2: usize = 31;
const SC_RETURN: usize = 40;
const SC_ESCAPE: usize = 41;
const SC_TAB: usize = 43;
const SC_SPACE: usize = 44;
const SC_RIGHT: usize = 79;
const SC_LEFT: usize = 80;
const SC_DOWN: usize = 81;
const SC_UP: usize = 82;
const SC_LCTRL: usize = 224;
const SC_LSHIFT: usize = 225;

// GL constants
const GL_BLEND: c_uint = 0x0BE2;
const GL_SRC_ALPHA: c_uint = 0x0302;
const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
const GL_COLOR_BUFFER_BIT: c_uint = 0x4000;
const GL_TRIANGLES: c_uint = 0x0004;
const GL_FLOAT: c_uint = 0x1406;
const GL_ARRAY_BUFFER: c_uint = 0x8892;
const GL_STREAM_DRAW: c_uint = 0x88E0;
const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
const GL_VERTEX_SHADER: c_uint = 0x8B31;
const GL_COMPILE_STATUS: c_uint = 0x8B81;
const GL_LINK_STATUS: c_uint = 0x8B82;

#[repr(C)]
#[derive(Clone, Copy)]
struct SdlDisplayMode {
    format: u32,
    w: c_int,
    h: c_int,
    refresh_rate: c_int,
    driverdata: *mut c_void,
}

#[repr(C)]
struct SdlEvent {
    typ: u32,
    _pad: [u8; 52],
}

pub struct WindowConfig {
    pub title: String,
    pub windowed: bool,
    pub scale: u32,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            title: "HANDY // MIDI".into(),
            windowed: false,
            scale: 1,
        }
    }
}

struct SdlApi {
    _lib: Library,
    init: unsafe extern "C" fn(u32) -> c_int,
    quit: unsafe extern "C" fn(),
    get_error: unsafe extern "C" fn() -> *const c_char,
    gl_set_attribute: unsafe extern "C" fn(c_int, c_int) -> c_int,
    create_window: unsafe extern "C" fn(*const c_char, c_int, c_int, c_int, c_int, u32) -> *mut c_void,
    destroy_window: unsafe extern "C" fn(*mut c_void),
    gl_create_context: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    gl_delete_context: unsafe extern "C" fn(*mut c_void),
    gl_set_swap_interval: unsafe extern "C" fn(c_int) -> c_int,
    gl_swap_window: unsafe extern "C" fn(*mut c_void),
    gl_get_proc_address: unsafe extern "C" fn(*const c_char) -> *const c_void,
    gl_get_drawable_size: unsafe extern "C" fn(*mut c_void, *mut c_int, *mut c_int),
    show_cursor: unsafe extern "C" fn(c_int) -> c_int,
    poll_event: unsafe extern "C" fn(*mut SdlEvent) -> c_int,
    get_keyboard_state: unsafe extern "C" fn(*mut c_int) -> *const u8,
    get_num_display_modes: unsafe extern "C" fn(c_int) -> c_int,
    get_display_mode: unsafe extern "C" fn(c_int, c_int, *mut SdlDisplayMode) -> c_int,
    set_window_display_mode: unsafe extern "C" fn(*mut c_void, *const SdlDisplayMode) -> c_int,
}

struct GlApi {
    viewport: unsafe extern "C" fn(c_int, c_int, c_int, c_int),
    clear_color: unsafe extern "C" fn(f32, f32, f32, f32),
    clear: unsafe extern "C" fn(c_uint),
    enable: unsafe extern "C" fn(c_uint),
    blend_func: unsafe extern "C" fn(c_uint, c_uint),
    create_shader: unsafe extern "C" fn(c_uint) -> c_uint,
    shader_source: unsafe extern "C" fn(c_uint, c_int, *const *const c_char, *const c_int),
    compile_shader: unsafe extern "C" fn(c_uint),
    get_shaderiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
    get_shader_info_log: unsafe extern "C" fn(c_uint, c_int, *mut c_int, *mut c_char),
    create_program: unsafe extern "C" fn() -> c_uint,
    attach_shader: unsafe extern "C" fn(c_uint, c_uint),
    bind_attrib_location: unsafe extern "C" fn(c_uint, c_uint, *const c_char),
    link_program: unsafe extern "C" fn(c_uint),
    get_programiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
    get_program_info_log: unsafe extern "C" fn(c_uint, c_int, *mut c_int, *mut c_char),
    delete_shader: unsafe extern "C" fn(c_uint),
    use_program: unsafe extern "C" fn(c_uint),
    gen_buffers: unsafe extern "C" fn(c_int, *mut c_uint),
    bind_buffer: unsafe extern "C" fn(c_uint, c_uint),
    buffer_data: unsafe extern "C" fn(c_uint, isize, *const c_void, c_uint),
    vertex_attrib_pointer: unsafe extern "C" fn(c_uint, c_int, c_uint, u8, c_int, *const c_void),
    enable_vertex_attrib_array: unsafe extern "C" fn(c_uint),
    draw_arrays: unsafe extern "C" fn(c_uint, c_int, c_int),
}

macro_rules! load_sym {
    ($lib:expr, $name:literal) => {{
        let sym = $lib
            .get::<*const c_void>($name)
            .map_err(|e| format!("missing SDL symbol {:?}: {e}", $name))?;
        std::mem::transmute_copy(&*sym)
    }};
}

macro_rules! load_gl {
    ($get_proc:expr, $name:literal) => {{
        let cname = CString::new($name).unwrap();
        let ptr = ($get_proc)(cname.as_ptr());
        if ptr.is_null() {
            return Err(format!("missing GL symbol {}", $name));
        }
        std::mem::transmute_copy(&ptr)
    }};
}

pub struct DisplayWindow {
    sdl: SdlApi,
    gl: GlApi,
    win: *mut c_void,
    ctx: *mut c_void,
    prog: c_uint,
    vbo: c_uint,
    pub quit_requested: bool,
}

const VERT_SRC: &str = r#"#version 100
attribute vec2 a_pos;
attribute vec4 a_col;
varying vec4 v_col;
void main() {
    float nx = (a_pos.x / 640.0) * 2.0 - 1.0;
    float ny = 1.0 - (a_pos.y / 480.0) * 2.0;
    gl_Position = vec4(nx, ny, 0.0, 1.0);
    v_col = a_col;
}
"#;

const FRAG_SRC: &str = r#"#version 100
precision mediump float;
varying vec4 v_col;
void main() {
    gl_FragColor = v_col;
}
"#;

impl DisplayWindow {
    pub fn open(cfg: &WindowConfig) -> Result<Self, String> {
        let lib = unsafe {
            Library::new("libSDL2-2.0.so.0")
                .or_else(|_| Library::new("libSDL2.so"))
                .map_err(|e| format!("failed to dlopen SDL2: {e}"))?
        };

        let sdl = unsafe {
            SdlApi {
                init: load_sym!(lib, b"SDL_Init\0"),
                quit: load_sym!(lib, b"SDL_Quit\0"),
                get_error: load_sym!(lib, b"SDL_GetError\0"),
                gl_set_attribute: load_sym!(lib, b"SDL_GL_SetAttribute\0"),
                create_window: load_sym!(lib, b"SDL_CreateWindow\0"),
                destroy_window: load_sym!(lib, b"SDL_DestroyWindow\0"),
                gl_create_context: load_sym!(lib, b"SDL_GL_CreateContext\0"),
                gl_delete_context: load_sym!(lib, b"SDL_GL_DeleteContext\0"),
                gl_set_swap_interval: load_sym!(lib, b"SDL_GL_SetSwapInterval\0"),
                gl_swap_window: load_sym!(lib, b"SDL_GL_SwapWindow\0"),
                gl_get_proc_address: load_sym!(lib, b"SDL_GL_GetProcAddress\0"),
                gl_get_drawable_size: load_sym!(lib, b"SDL_GL_GetDrawableSize\0"),
                show_cursor: load_sym!(lib, b"SDL_ShowCursor\0"),
                poll_event: load_sym!(lib, b"SDL_PollEvent\0"),
                get_keyboard_state: load_sym!(lib, b"SDL_GetKeyboardState\0"),
                get_num_display_modes: load_sym!(lib, b"SDL_GetNumDisplayModes\0"),
                get_display_mode: load_sym!(lib, b"SDL_GetDisplayMode\0"),
                set_window_display_mode: load_sym!(lib, b"SDL_SetWindowDisplayMode\0"),
                _lib: lib,
            }
        };

        unsafe {
            if (sdl.init)(SDL_INIT_VIDEO) != 0 {
                let err = CStr::from_ptr((sdl.get_error)()).to_string_lossy();
                return Err(format!("SDL_Init failed: {err}"));
            }
            (sdl.gl_set_attribute)(SDL_GL_RED_SIZE, 8);
            (sdl.gl_set_attribute)(SDL_GL_GREEN_SIZE, 8);
            (sdl.gl_set_attribute)(SDL_GL_BLUE_SIZE, 8);
            (sdl.gl_set_attribute)(SDL_GL_DOUBLEBUFFER, 1);
            (sdl.gl_set_attribute)(SDL_GL_CONTEXT_PROFILE_MASK, SDL_GL_CONTEXT_PROFILE_ES);
            (sdl.gl_set_attribute)(SDL_GL_CONTEXT_MAJOR_VERSION, 2);
            (sdl.gl_set_attribute)(SDL_GL_CONTEXT_MINOR_VERSION, 0);

            let title = CString::new(cfg.title.as_str()).unwrap();
            let scale = cfg.scale.max(1) as c_int;
            let w = LOGICAL_W as c_int * if cfg.windowed { scale } else { 1 };
            let h = LOGICAL_H as c_int * if cfg.windowed { scale } else { 1 };
            let flags = SDL_WINDOW_OPENGL
                | SDL_WINDOW_SHOWN
                | if cfg.windowed { 0 } else { SDL_WINDOW_FULLSCREEN };

            let win = (sdl.create_window)(
                title.as_ptr(),
                SDL_WINDOWPOS_CENTERED,
                SDL_WINDOWPOS_CENTERED,
                w,
                h,
                flags,
            );
            if win.is_null() {
                let err = CStr::from_ptr((sdl.get_error)()).to_string_lossy();
                (sdl.quit)();
                return Err(format!("SDL_CreateWindow failed: {err}"));
            }

            // Pick 60 Hz display mode on fullscreen handheld (640x480@60.02Hz vs 58.46Hz)
            if !cfg.windowed {
                (sdl.show_cursor)(0);
                let n = (sdl.get_num_display_modes)(0);
                let mut best: Option<SdlDisplayMode> = None;
                for i in 0..n {
                    let mut m = SdlDisplayMode {
                        format: 0,
                        w: 0,
                        h: 0,
                        refresh_rate: 0,
                        driverdata: ptr::null_mut(),
                    };
                    if (sdl.get_display_mode)(0, i, &mut m) == 0 && m.w == 640 && m.h == 480 {
                        if best.is_none() || (m.refresh_rate - 60).abs() < (best.unwrap().refresh_rate - 60).abs() {
                            best = Some(m);
                        }
                    }
                }
                if let Some(m) = best {
                    (sdl.set_window_display_mode)(win, &m);
                }
            }

            let ctx = (sdl.gl_create_context)(win);
            if ctx.is_null() {
                let err = CStr::from_ptr((sdl.get_error)()).to_string_lossy();
                (sdl.destroy_window)(win);
                (sdl.quit)();
                return Err(format!("SDL_GL_CreateContext failed: {err}"));
            }
            (sdl.gl_set_swap_interval)(1);

            let gl = GlApi {
                viewport: load_gl!(sdl.gl_get_proc_address, "glViewport"),
                clear_color: load_gl!(sdl.gl_get_proc_address, "glClearColor"),
                clear: load_gl!(sdl.gl_get_proc_address, "glClear"),
                enable: load_gl!(sdl.gl_get_proc_address, "glEnable"),
                blend_func: load_gl!(sdl.gl_get_proc_address, "glBlendFunc"),
                create_shader: load_gl!(sdl.gl_get_proc_address, "glCreateShader"),
                shader_source: load_gl!(sdl.gl_get_proc_address, "glShaderSource"),
                compile_shader: load_gl!(sdl.gl_get_proc_address, "glCompileShader"),
                get_shaderiv: load_gl!(sdl.gl_get_proc_address, "glGetShaderiv"),
                get_shader_info_log: load_gl!(sdl.gl_get_proc_address, "glGetShaderInfoLog"),
                create_program: load_gl!(sdl.gl_get_proc_address, "glCreateProgram"),
                attach_shader: load_gl!(sdl.gl_get_proc_address, "glAttachShader"),
                bind_attrib_location: load_gl!(sdl.gl_get_proc_address, "glBindAttribLocation"),
                link_program: load_gl!(sdl.gl_get_proc_address, "glLinkProgram"),
                get_programiv: load_gl!(sdl.gl_get_proc_address, "glGetProgramiv"),
                get_program_info_log: load_gl!(sdl.gl_get_proc_address, "glGetProgramInfoLog"),
                delete_shader: load_gl!(sdl.gl_get_proc_address, "glDeleteShader"),
                use_program: load_gl!(sdl.gl_get_proc_address, "glUseProgram"),
                gen_buffers: load_gl!(sdl.gl_get_proc_address, "glGenBuffers"),
                bind_buffer: load_gl!(sdl.gl_get_proc_address, "glBindBuffer"),
                buffer_data: load_gl!(sdl.gl_get_proc_address, "glBufferData"),
                vertex_attrib_pointer: load_gl!(sdl.gl_get_proc_address, "glVertexAttribPointer"),
                enable_vertex_attrib_array: load_gl!(sdl.gl_get_proc_address, "glEnableVertexAttribArray"),
                draw_arrays: load_gl!(sdl.gl_get_proc_address, "glDrawArrays"),
            };

            let vs = compile_shader(&gl, GL_VERTEX_SHADER, VERT_SRC)?;
            let fs = compile_shader(&gl, GL_FRAGMENT_SHADER, FRAG_SRC)?;
            let prog = (gl.create_program)();
            (gl.attach_shader)(prog, vs);
            (gl.attach_shader)(prog, fs);
            let a_pos = CString::new("a_pos").unwrap();
            let a_col = CString::new("a_col").unwrap();
            (gl.bind_attrib_location)(prog, 0, a_pos.as_ptr());
            (gl.bind_attrib_location)(prog, 1, a_col.as_ptr());
            (gl.link_program)(prog);
            (gl.delete_shader)(vs);
            (gl.delete_shader)(fs);

            let mut ok: c_int = 0;
            (gl.get_programiv)(prog, GL_LINK_STATUS, &mut ok);
            if ok == 0 {
                let mut buf = [0u8; 512];
                (gl.get_program_info_log)(prog, 512, ptr::null_mut(), buf.as_mut_ptr() as *mut c_char);
                let msg = CStr::from_ptr(buf.as_ptr() as *const c_char).to_string_lossy();
                return Err(format!("GL program link failed: {msg}"));
            }

            let mut vbo: c_uint = 0;
            (gl.gen_buffers)(1, &mut vbo);

            Ok(Self {
                sdl,
                gl,
                win,
                ctx,
                prog,
                vbo,
                quit_requested: false,
            })
        }
    }

    /// Pump SDL events and fill a keyboard-simulated `RawInput` (used in laptop preview).
    pub fn poll_keyboard_input(&mut self) -> RawInput {
        unsafe {
            let mut ev = SdlEvent {
                typ: 0,
                _pad: [0; 52],
            };
            while (self.sdl.poll_event)(&mut ev) != 0 {
                if ev.typ == SDL_QUIT {
                    self.quit_requested = true;
                }
            }

            let mut nkeys: c_int = 0;
            let ks = (self.sdl.get_keyboard_state)(&mut nkeys);
            let mut raw = RawInput::default();
            if ks.is_null() || nkeys <= 0 {
                return raw;
            }
            let slice = std::slice::from_raw_parts(ks, nkeys as usize);
            let key = |sc: usize| slice.get(sc).copied().unwrap_or(0) != 0;

            if key(SC_ESCAPE) {
                self.quit_requested = true;
            }
            // Left stick: WASD
            raw.left_x = (if key(SC_D) { 1.0 } else { 0.0 }) - (if key(SC_A) { 1.0 } else { 0.0 });
            raw.left_y = (if key(SC_S) { 1.0 } else { 0.0 }) - (if key(SC_W) { 1.0 } else { 0.0 });
            // Right stick: Arrow keys
            raw.right_x =
                (if key(SC_RIGHT) { 1.0 } else { 0.0 }) - (if key(SC_LEFT) { 1.0 } else { 0.0 });
            raw.right_y =
                (if key(SC_DOWN) { 1.0 } else { 0.0 }) - (if key(SC_UP) { 1.0 } else { 0.0 });

            raw.buttons.set(Button::SouthB, key(SC_SPACE));
            raw.buttons.set(Button::EastA, key(SC_LSHIFT));
            raw.buttons.set(Button::WestY, key(SC_F));
            raw.buttons.set(Button::NorthX, key(SC_G));
            raw.buttons.set(Button::L1, key(SC_Q));
            raw.buttons.set(Button::R1, key(SC_E));
            raw.buttons.set(Button::L2, key(SC_Z));
            raw.buttons.set(Button::R2, key(SC_R));
            raw.buttons.set(Button::L3, key(SC_1));
            raw.buttons.set(Button::R3, key(SC_2));
            raw.buttons.set(Button::Select, key(SC_TAB));
            raw.buttons.set(Button::Start, key(SC_RETURN));
            raw.buttons.set(Button::Fn, key(SC_LCTRL));
            raw.buttons.set(Button::DpadUp, key(SC_U));
            raw.buttons.set(Button::DpadDown, key(SC_J));
            raw.buttons.set(Button::DpadLeft, key(SC_H));
            raw.buttons.set(Button::DpadRight, key(SC_K));
            raw
        }
    }

    /// Upload batched vertices and present one frame (vsync-locked).
    pub fn present(&mut self, canvas: &Canvas) {
        unsafe {
            let mut dw: c_int = 640;
            let mut dh: c_int = 480;
            (self.sdl.gl_get_drawable_size)(self.win, &mut dw, &mut dh);
            (self.gl.viewport)(0, 0, dw, dh);
            // Sonido Night void background (#07060E)
            (self.gl.clear_color)(7.0 / 255.0, 6.0 / 255.0, 14.0 / 255.0, 1.0);
            (self.gl.clear)(GL_COLOR_BUFFER_BIT);

            let verts = canvas.vertices();
            if !verts.is_empty() {
                (self.gl.enable)(GL_BLEND);
                (self.gl.blend_func)(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
                (self.gl.use_program)(self.prog);
                (self.gl.bind_buffer)(GL_ARRAY_BUFFER, self.vbo);
                (self.gl.buffer_data)(
                    GL_ARRAY_BUFFER,
                    std::mem::size_of_val(verts) as isize,
                    verts.as_ptr() as *const c_void,
                    GL_STREAM_DRAW,
                );
                let stride = std::mem::size_of::<Vertex>() as c_int;
                (self.gl.enable_vertex_attrib_array)(0);
                (self.gl.vertex_attrib_pointer)(0, 2, GL_FLOAT, 0, stride, ptr::null());
                (self.gl.enable_vertex_attrib_array)(1);
                (self.gl.vertex_attrib_pointer)(
                    1,
                    4,
                    GL_FLOAT,
                    0,
                    stride,
                    (2 * std::mem::size_of::<f32>()) as *const c_void,
                );
                (self.gl.draw_arrays)(GL_TRIANGLES, 0, verts.len() as c_int);
            }
            (self.sdl.gl_swap_window)(self.win);
        }
    }
}

impl Drop for DisplayWindow {
    fn drop(&mut self) {
        unsafe {
            (self.sdl.gl_delete_context)(self.ctx);
            (self.sdl.destroy_window)(self.win);
            (self.sdl.quit)();
        }
    }
}

unsafe fn compile_shader(gl: &GlApi, kind: c_uint, src: &str) -> Result<c_uint, String> {
    let sh = unsafe { (gl.create_shader)(kind) };
    let csrc = CString::new(src).unwrap();
    let ptr = csrc.as_ptr();
    unsafe {
        (gl.shader_source)(sh, 1, &ptr, ptr::null());
        (gl.compile_shader)(sh);
        let mut ok: c_int = 0;
        (gl.get_shaderiv)(sh, GL_COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut buf = [0u8; 512];
            (gl.get_shader_info_log)(sh, 512, ptr::null_mut(), buf.as_mut_ptr() as *mut c_char);
            let msg = CStr::from_ptr(buf.as_ptr() as *const c_char).to_string_lossy();
            return Err(format!("shader compile failed: {msg}"));
        }
    }
    Ok(sh)
}
