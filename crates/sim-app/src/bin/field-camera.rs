#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), String> {
    use sim_app::field_camera::{Picture, write_png};
    use std::path::PathBuf;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 3 {
        return Err("field-camera headless|native capture.json out.png".into());
    }
    let scene = Picture::load(args[1].as_ref())?;
    let path = PathBuf::from(&args[2]);
    if args[0] == "headless" {
        return write_png(&path, &scene.headless()?);
    }
    if args[0] != "native" {
        return Err("invalid mode".into());
    }
    struct Capture {
        scene: Picture,
        path: PathBuf,
        frame: u8,
    }
    impl eframe::App for Capture {
        fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
            ctx.set_pixels_per_point(1.0);
            if self.frame == 2 {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::Vec2::splat(560.0)));
            }
            self.scene.paint(ctx);
            self.frame = self.frame.saturating_add(1);
            if self.frame == 6 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            if let Some(img) = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            }) {
                write_png(&self.path, &img).expect("native screenshot");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([560.0, 560.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "Labcosm camera",
        options,
        Box::new(move |_| {
            Ok(Box::new(Capture {
                scene,
                path,
                frame: 0,
            }))
        }),
    )
    .map_err(|e| e.to_string())
}
