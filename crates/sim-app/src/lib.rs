pub mod app;
pub mod art;
pub mod camera;
#[cfg(not(target_arch = "wasm32"))]
pub mod field_camera;
pub mod hud;
pub mod platform;
pub mod theme;
pub mod tween;

#[cfg(target_arch = "wasm32")]
mod wasm_entry {
    use crate::app::PdLabApp;
    use wasm_bindgen::prelude::*;

    #[derive(Clone)]
    #[wasm_bindgen]
    pub struct WebHandle {
        runner: eframe::WebRunner,
    }

    #[wasm_bindgen]
    impl WebHandle {
        #[wasm_bindgen(constructor)]
        pub fn new() -> Self {
            eframe::WebLogger::init(log::LevelFilter::Info).ok();
            Self {
                runner: eframe::WebRunner::new(),
            }
        }

        #[wasm_bindgen]
        pub async fn start(
            &self,
            canvas: web_sys::HtmlCanvasElement,
            cjk_font_bytes: Option<Vec<u8>>,
        ) -> Result<(), JsValue> {
            self.runner
                .start(
                    canvas,
                    eframe::WebOptions::default(),
                    Box::new(move |cc| Ok(Box::new(PdLabApp::new_web(cc, cjk_font_bytes)))),
                )
                .await
        }

        #[wasm_bindgen]
        pub fn set_page_hidden(&self, hidden: bool) {
            if let Some(mut app) = self.runner.app_mut::<PdLabApp>() {
                app.set_hidden(hidden);
            }
        }

        #[wasm_bindgen]
        pub fn destroy(&self) {
            self.runner.destroy();
        }

        #[wasm_bindgen]
        pub fn has_panicked(&self) -> bool {
            self.runner.has_panicked()
        }

        #[wasm_bindgen]
        pub fn panic_message(&self) -> Option<String> {
            self.runner.panic_summary().map(|s| s.message())
        }
    }

    impl Default for WebHandle {
        fn default() -> Self {
            Self::new()
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_entry::WebHandle;
