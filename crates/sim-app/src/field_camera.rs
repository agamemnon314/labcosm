//! Read-only camera playback. Both native capture and unattended replay
//! draw the client's real map. The software path consumes egui triangles,
//! never simulation entities or a parallel set of map graphics.
use crate::{art, camera::CameraProjection, hud::TasksUiState, tween::VisualStateTracker};
use egui::{Color32, Context, Pos2, Rect, Vec2};
use sim_core::WorldView;
use std::{fs, path::Path};

const EDGE: usize = 560;

pub struct Picture {
    scene: WorldView,
    seats: Option<Vec<sim_core::WorkerId>>,
    zoom: u8,
    pan: [i8; 2],
}

impl Picture {
    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Input {
            save: String,
            tick: u64,
            target: u32,
            zoom: u8,
            pan: [i8; 2],
        }
        let q: Input = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        if !(1..=3).contains(&q.zoom) || q.pan.iter().any(|d| d.unsigned_abs() > 3) {
            return Err("invalid lens".into());
        }
        // Only a recorded, completed development prefix can enter this path.
        let saved: serde_json::Value = serde_json::from_str(&q.save).map_err(|e| e.to_string())?;
        let campus = saved["config"]["version"] == "operations-demo-v2";
        if campus || saved["config"]["version"] == "operations-demo-v1" {
            if q.tick > saved["config"]["horizon"].as_u64().unwrap_or_default() {
                return Err("camera beyond episode".into());
            }
            let mut replay = sim_operations::campaign::Campaign::new(
                serde_json::from_value(saved["config"].clone()).map_err(|e| e.to_string())?,
            )?;
            let plans = saved["plans"].as_array().ok_or("missing journal")?;
            if q.tick > plans.len() as u64 * 20 || q.tick > 10000 {
                return Err("not an observed tick".into());
            }
            for t in 0..q.tick {
                if t % 20 == 0 {
                    replay.submit(&plans[t as usize / 20])?;
                }
                replay.step();
            }
            let mut scene = replay.floor();
            let seats = campus.then(|| {
                scene
                    .workers
                    .iter()
                    .filter(|w| replay.seated(w))
                    .map(|w| w.id)
                    .collect()
            });
            scene.station = scene
                .stations
                .iter()
                .find(|s| s.id.0 == q.target)
                .ok_or("unknown game camera")?
                .clone();
            return Ok(Self {
                scene,
                seats,
                zoom: q.zoom,
                pan: q.pan,
            });
        }
        let session = sim_operations::Session::restore(&q.save)?;
        Ok(Self {
            seats: None,
            scene: session.recorded_camera(q.tick, q.target)?,
            zoom: q.zoom,
            pan: q.pan,
        })
    }
    fn lens(&self, screen: Rect) -> (CameraProjection, Rect) {
        let center = self.scene.station.footprint_pos;
        let size = screen.width().min(screen.height());
        // A neutral v2 camera shows the full public facility. A pan inspects
        // a 13-cell neighbourhood with 4-cell steps, including interior rooms.
        if self.seats.is_some() {
            let extent = egui::vec2(self.scene.room.width as f32, self.scene.room.height as f32);
            let overview = self.pan == [0, 0] && self.zoom == 1;
            let span = if overview {
                extent.x.max(extent.y) + 1.0
            } else {
                13.0 / f32::from(self.zoom)
            };
            let eye = if overview {
                extent * 0.5
            } else {
                egui::vec2(
                    center.x as f32 + 0.5 + 4.0 * f32::from(self.pan[0]),
                    center.y as f32 + 0.5 + 4.0 * f32::from(self.pan[1]),
                )
                .max(Vec2::splat(span * 0.5))
                .min(extent - Vec2::splat(span * 0.5))
            };
            let cell = size / span;
            return (
                CameraProjection {
                    diagnostics: false,
                    room: self.scene.room,
                    board_origin: screen.center() - eye * cell,
                    cell_px: cell,
                },
                screen,
            );
        }
        let cell = size / 7.0 * f32::from(self.zoom);
        let offset = Vec2::new(center.x as f32 + 0.5, center.y as f32 + 0.5);
        let pan = Vec2::new(f32::from(self.pan[0]), f32::from(self.pan[1]));
        let clip = Rect::from_center_size(screen.center() - pan * cell, Vec2::splat(cell * 7.0))
            .intersect(screen);
        let proj = CameraProjection {
            diagnostics: false,
            room: self.scene.room,
            board_origin: screen.center() - (offset + pan) * cell,
            cell_px: cell,
        };
        (proj, clip)
    }
    pub fn paint(&self, ctx: &Context) {
        let screen = ctx.screen_rect();
        let (proj, clip) = self.lens(screen);
        let bg = ctx.layer_painter(egui::LayerId::background());
        bg.rect_filled(screen, 0.0, Color32::BLACK);
        let mut visuals = VisualStateTracker::default();
        let time = self.scene.now_tick.0 as f64;
        visuals.reset_from_view(&self.scene, time, false);
        art::draw_scene(
            &bg.with_clip_rect(clip),
            &self.scene,
            &visuals,
            &proj,
            None,
            None,
            &TasksUiState::default(),
            time,
            0.0,
            self.seats.as_deref(),
        );
        if self.seats.is_some() {
            let target = self.scene.station.interaction_pos;
            bg.circle_stroke(
                proj.cell_rect(target.x, target.y).center(),
                proj.cell_px * 0.6,
                (2., Color32::from_rgb(255, 196, 67)),
            );
        }
    }

    pub fn headless(&self) -> Result<egui::ColorImage, String> {
        let ctx = Context::default();
        if self.seats.is_some() {
            crate::theme::configure_fonts_and_style(&ctx, None);
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(EDGE as f32))),
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| self.paint(ctx));
        let tex = out
            .textures_delta
            .set
            .iter()
            .find(|(id, _)| *id == egui::TextureId::default())
            .ok_or("missing atlas")?;
        let egui::ImageData::Font(atlas) = &tex.1.image else {
            return Err("unknown atlas".into());
        };
        let alpha: Vec<_> = atlas.srgba_pixels(None).map(|p| p.a()).collect();
        let mut image = egui::ColorImage::new([EDGE, EDGE], Color32::BLACK);
        for shape in ctx.tessellate(out.shapes, 1.0) {
            let egui::epaint::Primitive::Mesh(mesh) = shape.primitive else {
                return Err("unsupported paint".into());
            };
            if mesh.texture_id != tex.0 {
                return Err("unexpected texture".into());
            }
            for ix in mesh.indices.as_chunks::<3>().0 {
                let tri = [ix[0], ix[1], ix[2]].map(|i| mesh.vertices[i as usize]);
                raster(&mut image, shape.clip_rect, tri, &alpha, atlas.size);
            }
        }
        Ok(image)
    }
}

// Interpolate the renderer's premultiplied sRGB colors and font coverage.
fn raster(
    dst: &mut egui::ColorImage,
    clip: Rect,
    triangle: [egui::epaint::Vertex; 3],
    alpha: &[u8],
    dims: [usize; 2],
) {
    let [a, b, c] = triangle.map(|v| v.pos);
    let cross = |p: Vec2, q: Vec2| p.x * q.y - p.y * q.x;
    let area = cross(b - a, c - a);
    if area.abs() < 1e-6 {
        return;
    }
    let bounds = Rect::from_min_max(a.min(b).min(c), a.max(b).max(c)).intersect(clip);
    if !bounds.is_positive() {
        return;
    }
    let start = |x: f32| (x - 0.5).ceil().clamp(0., EDGE as f32) as usize;
    for y in start(bounds.top())..start(bounds.bottom()) {
        for x in start(bounds.left())..start(bounds.right()) {
            let p = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let u = cross(b - p, c - p) / area;
            let v = cross(c - p, a - p) / area;
            let w = 1.0 - u - v;
            if u < -1e-6 || v < -1e-6 || w < -1e-6 {
                continue;
            }
            let [r, s, t] = triangle;
            let uv = r.uv.to_vec2() * u + s.uv.to_vec2() * v + t.uv.to_vec2() * w;
            let uv_index = |n: usize, d: f32| ((d * n as f32) as usize).min(n - 1);
            let mask =
                alpha[uv_index(dims[1], uv.y) * dims[0] + uv_index(dims[0], uv.x)] as f32 / 255.;
            let src = |k: usize| {
                mask * (r.color[k] as f32 * u + s.color[k] as f32 * v + t.color[k] as f32 * w)
            };
            let rem = 1. - src(3) / 255.;
            let old = dst[(x, y)];
            let blend = |k: usize| (src(k) + rem * old[k] as f32).round() as u8;
            dst[(x, y)] = Color32::from_rgb(blend(0), blend(1), blend(2));
        }
    }
}

pub fn write_png(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    let [w, h] = image.size;
    let mut enc = png::Encoder::new(
        fs::File::create_new(path).map_err(|e| e.to_string())?,
        w as u32,
        h as u32,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .map_err(|e| e.to_string())?
        .write_image_data(image.as_raw())
        .map_err(|e| e.to_string())
}

#[test]
fn campus_camera_rejects_unseen_time() {
    use serde_json::json;
    let path = std::env::temp_dir().join(format!("campus-camera-{}.json", std::process::id()));
    let load = |tick: u64, n: usize| {
        let save = json!({"config":{"version":"operations-demo-v2","horizon":20,"layout":0,"seed":11,"environment":1},"plans":vec![json!({"tick":0});n]});
        fs::write(
            &path,
            json!({"save":save.to_string(),"target":1,"tick":tick,"zoom":1,"pan":[0,0]})
                .to_string(),
        )
        .unwrap();
        Picture::load(&path)
    };
    let picture = load(20, 1).unwrap();
    assert!(picture.seats.is_some());
    let (proj, clip) = picture.lens(Rect::from_min_size(Pos2::ZERO, Vec2::splat(EDGE as f32)));
    for slot in &picture.scene.storage_slots {
        let pos = slot.pos;
        assert!(clip.contains_rect(proj.cell_rect(pos.x, pos.y)));
    }
    assert!(load(20, 0).is_err());
    assert_eq!(load(21, 2).err().as_deref(), Some("camera beyond episode"));
    fs::remove_file(path).unwrap();
}
