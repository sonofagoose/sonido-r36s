//! Zero-sysroot `dlopen` SDL2 + OpenGL ES vector-arcade renderer (`Sonido Night`).

pub mod canvas;
pub mod font;
pub mod sdl_gl;
pub mod ui;

pub use canvas::{Canvas, Color};
pub use sdl_gl::{DisplayWindow, WindowConfig};
pub use ui::render_ui;
