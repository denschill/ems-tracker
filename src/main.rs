#![windows_subsystem = "windows"]
mod app;
mod bodycam;
mod detect;
mod hotkey;
mod native;
mod shift;
use detect::*;
fn verify(dir: &str) {
    let mut result = String::new();
    for (i, name) in ["sample", "event1", "event2", "event3"].iter().enumerate() {
        let frame = image::open(std::path::Path::new(dir).join(format!("{name}.png")))
            .unwrap()
            .into_rgba8();
        let w = (frame.height() as f32 * 0.66) as u32;
        let h = frame.height() / 4;
        let crop =
            image::imageops::crop_imm(&frame, (frame.width() - w) / 2, frame.height() - h, w, h)
                .to_image();
        for scale in [1., 1.5, 2.] {
            let b = image::imageops::resize(
                &crop,
                (w as f32 * scale) as u32,
                (h as f32 * scale) as u32,
                image::imageops::FilterType::Triangle,
            );
            let mut det = Detector::new();
            let now = std::time::Instant::now();
            let types: Vec<_> = det.events(&b).iter().map(|a| a.kind).collect();
            assert_eq!(types, vec![i]);
            assert!(det.events(&b).is_empty());
            let empty = image::RgbaImage::new(b.width(), b.height());
            for _ in 0..4 {
                assert!(det.events(&empty).is_empty())
            }
            assert_eq!(det.events(&b).len(), 1);
            result += &format!(
                "{i} x{scale}: {types:?} {:?} repeat={}\n",
                now.elapsed(),
                det.events(&b).len()
            );
        }
    }
    std::fs::write("check.log", result).unwrap();
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.len() == 3 && args[1] == "--verify" {
        verify(&args[2]);
        return;
    }
    let smoke = args
        .get(1)
        .is_some_and(|s| s == "--smoke" || s == "--cycle");
    if !smoke && !native::single() {
        return;
    }
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/EMS.ico")).unwrap();
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_title("EMS Tracker")
        .with_inner_size([800., 568.])
        .with_decorations(false)
        .with_resizable(false)
        .with_transparent(true)
        .with_icon(icon);
    let opts = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "EMS Tracker",
        opts,
        Box::new(move |cc| Ok(Box::new(app::App::new(&cc.egui_ctx, smoke)))),
    ) {
        let _ = std::fs::write("startup.log", e.to_string());
    }
}
