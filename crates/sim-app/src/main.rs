#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use sim_app::app::PdLabApp;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn build_app_icon(size: u32) -> egui::IconData {
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    let s = size as f32;

    let blend = |dst: &mut [u8], r: f32, g: f32, b: f32, a: f32| {
        let a = a.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let dr = dst[0] as f32;
        let dg = dst[1] as f32;
        let db = dst[2] as f32;
        let da = dst[3] as f32 / 255.0;
        let out_a = a + da * (1.0 - a);
        if out_a > 1e-5 {
            dst[0] = ((r * a + dr * da * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
            dst[1] = ((g * a + dg * da * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
            dst[2] = ((b * a + db * da * (1.0 - a)) / out_a).clamp(0.0, 255.0) as u8;
            dst[3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
        }
    };

    let sd_rounded_rect = |px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32| -> f32 {
        let qx = (px - cx).abs() - (hw - r);
        let qy = (py - cy).abs() - (hh - r);
        let out = qx.max(0.0).hypot(qy.max(0.0));
        let inside = qx.max(qy).min(0.0);
        out + inside - r
    };

    let sd_segment = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32| -> f32 {
        let pax = px - ax;
        let pay = py - ay;
        let bax = bx - ax;
        let bay = by - ay;
        let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
        (pax - bax * h).hypot(pay - bay * h)
    };

    for y in 0..size {
        for x in 0..size {
            let nx = (x as f32 + 0.5) / s;
            let ny = (y as f32 + 0.5) / s;
            let idx = ((y * size + x) * 4) as usize;
            let px = &mut rgba[idx..idx + 4];

            // Outer dark slate rounded badge
            let d_outer = sd_rounded_rect(nx, ny, 0.5, 0.5, 0.44, 0.44, 0.14);
            let outer_cov = (0.5 - d_outer * s).clamp(0.0, 1.0);
            if outer_cov <= 0.0 {
                continue;
            }
            let bg_r = 21.0 + (1.0 - ny) * 14.0;
            let bg_g = 26.0 + (1.0 - ny) * 18.0;
            let bg_b = 33.0 + (1.0 - ny) * 22.0;
            blend(px, bg_r, bg_g, bg_b, outer_cov);

            // Subtle blueprint grid lines inside badge
            let d_inner = sd_rounded_rect(nx, ny, 0.5, 0.5, 0.40, 0.40, 0.11);
            if d_inner < 0.0 {
                let gx = ((nx * 8.0).fract() - 0.5).abs();
                let gy = ((ny * 8.0).fract() - 0.5).abs();
                if gx > 0.47 || gy > 0.47 {
                    blend(px, 70.0, 92.0, 114.0, 0.22);
                }
            }

            // Amber rim stroke
            let rim = (1.0 - ((d_outer + 0.018).abs() * s * 0.45)).clamp(0.0, 1.0);
            if rim > 0.0 && d_outer < 0.0 {
                blend(px, 217.0, 155.0, 38.0, rim * 0.92);
            }

            // Stylized Erlenmeyer flask silhouette in normalized coordinates
            let in_neck = (0.435..=0.565).contains(&nx) && (0.22..=0.40).contains(&ny);
            let in_lip = (0.395..=0.605).contains(&nx) && (0.19..=0.24).contains(&ny);
            let flask_t = ((ny - 0.39) / 0.36).clamp(0.0, 1.0);
            let body_hw = 0.065 + flask_t * 0.195;
            let in_body = (0.39..=0.77).contains(&ny) && (nx - 0.5).abs() <= body_hw;
            let in_flask = in_neck || in_lip || in_body;

            if in_flask {
                blend(px, 28.0, 42.0, 56.0, 0.92);
                // Glowing biotech reagent inside lower flask
                let wave = 0.56 + (nx * 14.0).sin() * 0.012;
                if in_body && ny >= wave {
                    let grad = ((ny - wave) / 0.21).clamp(0.0, 1.0);
                    blend(
                        px,
                        56.0 + grad * 18.0,
                        189.0 + grad * 33.0,
                        248.0 - grad * 120.0,
                        0.92,
                    );
                }
            }

            // Flask outline segments (bright slate-white)
            let outline_pts = [
                (0.40, 0.21, 0.60, 0.21),
                (0.435, 0.22, 0.435, 0.39),
                (0.565, 0.22, 0.565, 0.39),
                (0.435, 0.39, 0.245, 0.73),
                (0.565, 0.39, 0.755, 0.73),
                (0.245, 0.73, 0.27, 0.775),
                (0.755, 0.73, 0.73, 0.775),
                (0.27, 0.775, 0.73, 0.775),
            ];
            let mut min_d = f32::MAX;
            for (ax, ay, bx, by) in outline_pts {
                min_d = min_d.min(sd_segment(nx, ny, ax, ay, bx, by));
            }
            let stroke_cov = (1.0 - (min_d * s - s * 0.014).max(0.0) * 0.9).clamp(0.0, 1.0);
            if stroke_cov > 0.0 {
                blend(px, 244.0, 200.0, 105.0, stroke_cov);
            }

            // Rising bubbles
            for (bx, by, br) in [
                (0.45, 0.63, 0.025),
                (0.55, 0.58, 0.018),
                (0.49, 0.49, 0.015),
            ] {
                let bd = (nx - bx).hypot(ny - by) - br;
                let bcov = (0.5 - bd * s).clamp(0.0, 1.0);
                if bcov > 0.0 {
                    blend(px, 224.0, 247.0, 250.0, bcov * 0.85);
                }
            }
        }
    }

    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}

fn export_icon_png(path: &Path, size: u32) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let icon = build_app_icon(size);
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let w = std::io::BufWriter::new(file);
    let mut enc = png::Encoder::new(w, icon.width, icon.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&icon.rgba)
        .map_err(|e| e.to_string())
}

fn main() -> eframe::Result<()> {
    let mut args = std::env::args().skip(1);
    let mut smoke_dir: Option<PathBuf> = None;
    let mut smoke_preset: Option<String> = None;
    let mut export_icon_path: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        if arg == "--smoke-screenshot"
            && let Some(dir) = args.next()
        {
            smoke_dir = Some(PathBuf::from(dir));
        } else if arg == "--smoke-preset"
            && let Some(preset) = args.next()
        {
            smoke_preset = Some(preset);
        } else if arg == "--export-icon"
            && let Some(path) = args.next()
        {
            export_icon_path = Some(PathBuf::from(path));
        }
    }
    if let Some(path) = export_icon_path {
        if let Err(err) = export_icon_png(&path, 1024) {
            eprintln!("failed to export icon {}: {err}", path.display());
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(dir) = &smoke_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("PD Lab World — S1..S10 渐进微世界实验室")
        .with_app_id("pd-world")
        .with_icon(Arc::new(build_app_icon(128)))
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1024.0, 680.0]);

    #[cfg(target_os = "macos")]
    let renderer = match std::env::var("PD_WORLD_RENDERER").ok().as_deref() {
        Some("glow") => eframe::Renderer::Glow,
        _ => eframe::Renderer::Wgpu,
    };

    #[cfg(not(target_os = "macos"))]
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    #[cfg(target_os = "macos")]
    let options = eframe::NativeOptions {
        viewport,
        renderer,
        ..Default::default()
    };

    eframe::run_native(
        "PD Lab World",
        options,
        Box::new(move |cc| Ok(Box::new(PdLabApp::new(cc, smoke_dir, smoke_preset, None)))),
    )
}
