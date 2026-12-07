#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use native as imp;
#[cfg(target_arch = "wasm32")]
use web as imp;

pub fn load_cjk_font_bytes() -> Option<Vec<u8>> {
    imp::load_cjk_font_bytes()
}

pub fn can_quit_app() -> bool {
    imp::can_quit_app()
}
