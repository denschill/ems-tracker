use crate::detect::score;
use image::{GrayImage, RgbaImage};
#[derive(Clone, Default)]
pub(crate) struct Sample {
    panel: bool,
    dot: bool,
    seconds: Vec<bool>,
}
pub struct Bodycam {
    last: Vec<bool>,
    still: u32,
    word: GrayImage,
    record: GrayImage,
    pub missing: u32,
    pub warning: bool,
    pub reason: &'static str,
}
impl Bodycam {
    pub fn new() -> Self {
        Self {
            word: GrayImage::from_raw(92, 24, include_bytes!("../assets/body.gray").to_vec())
                .unwrap(),
            record: GrayImage::from_raw(78, 20, include_bytes!("../assets/rec.gray").to_vec())
                .unwrap(),
            last: Vec::new(),
            still: 0,
            missing: 0,
            warning: false,
            reason: "",
        }
    }
    pub fn region([x, y, w, h]: [i32; 4]) -> [i32; 4] {
        [x, y + h * 70 / 100, w.min(h * 41 / 100), h * 11 / 100]
    }
    pub fn recorded(&self, b: &RgbaImage, h: i32) -> Sample {
        let s = h as f32 / 1440.;
        let mut best = (0., 0, 0, 0.);
        for scale in [s, s * 0.97, s * 1.03] {
            for y in ((h as f32 * 0.024) as i32..(h as f32 * 0.061) as i32).step_by(if s > 0.85 {
                2
            } else {
                1
            }) {
                for x in ((h as f32 * 0.056) as i32..(h as f32 * 0.096) as i32)
                    .step_by(if s > 0.85 { 2 } else { 1 })
                {
                    let v = score(b, &self.word, x, y, scale);
                    if v > best.0 {
                        best = (v, x, y, scale)
                    }
                }
            }
        }
        let (val, x, y, z) = best;
        let mut rec = 0f32;
        for dy in -3..=3 {
            for dx in -3..=3 {
                rec = rec.max(score(
                    b,
                    &self.record,
                    x + dx,
                    y + (27. * z).round() as i32 + dy,
                    z,
                ));
            }
        }
        let mut red = 0;
        let (cx, cy) = (x + (439. * z) as i32, y + (6. * z) as i32);
        let r = (16. * s) as i32;
        for j in (cy - r).max(0)..(cy + r).min(b.height() as i32) {
            for i in (cx - r).max(0)..(cx + r).min(b.width() as i32) {
                let p = b.get_pixel(i as u32, j as u32);
                if p[0] > 172 && p[1] < 109 && p[2] < 117 {
                    red += 1
                }
            }
        }
        let dot = red as f32 > 34. * s * s;
        let panel = val > 0.48 && (rec > 0.47 || dot);
        let mut seconds = vec![];
        if panel {
            // The seconds are below "Rec from"; ignore the date, chat and moving scenery.
            for j in 54..71 {
                for i in 56..80 {
                    let px = (x + (i as f32 * s).round() as i32).clamp(0, b.width() as i32 - 1);
                    let py = (y + (j as f32 * s).round() as i32).clamp(0, b.height() as i32 - 1);
                    let p = b.get_pixel(px as u32, py as u32);
                    seconds.push(p[0].min(p[1]).min(p[2]) > 144);
                }
            }
        }
        Sample {
            dot,
            panel,
            seconds,
        }
    }
    pub fn observe(&mut self, sample: Option<Sample>) -> Option<bool> {
        let old = self.warning;
        let previous = self.reason;
        match sample {
            None => {
                self.missing = 0;
                self.still = 0;
                self.last.clear();
                self.warning = false;
            }
            Some(frame) => {
                if frame.dot && frame.panel {
                    self.missing = 0
                } else {
                    self.missing += 1
                }
                let changed = frame.panel
                    && !self.last.is_empty()
                    && frame
                        .seconds
                        .iter()
                        .zip(&self.last)
                        .filter(|(a, b)| a != b)
                        .count()
                        >= 12;
                if changed {
                    self.still = 0;
                } else {
                    self.still += 1;
                }
                if frame.panel {
                    self.last = frame.seconds;
                }
                if self.missing >= 6 || self.still >= 7 {
                    self.reason = if !frame.panel {
                        "Бодикамера не видна"
                    } else if self.missing >= 6 {
                        "Бодикамера: нет точки записи"
                    } else {
                        "Бодикамера: таймер стоит"
                    };
                    self.warning = true
                } else if self.missing == 0 && self.still < 3 {
                    self.warning = false
                }
            }
        }
        (old != self.warning || self.warning && self.reason != previous).then_some(self.warning)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn debounce() {
        let mut cam = Bodycam::new();
        for _ in 0..5 {
            assert_eq!(cam.observe(Some(Sample::default())), None)
        }
        assert_eq!(cam.observe(Some(Sample::default())), Some(true));
        assert_eq!(cam.observe(None), Some(false));
    }
    #[test]
    fn timer_and_dot() {
        let mut cam = Bodycam::new();
        for i in 0..24 {
            cam.observe(Some(Sample {
                panel: true,
                dot: i % 3 == 0,
                seconds: vec![i % 4 < 2; 408],
            }));
            assert!(!cam.warning)
        }
        for _ in 0..8 {
            cam.observe(Some(Sample {
                panel: true,
                dot: true,
                seconds: vec![false; 408],
            }));
        }
        assert!(cam.warning);
        assert_eq!(
            cam.observe(Some(Sample {
                panel: true,
                dot: true,
                seconds: vec![true; 408]
            })),
            Some(false)
        );
        for i in 0..6 {
            cam.observe(Some(Sample {
                panel: true,
                dot: false,
                seconds: vec![i % 2 == 0; 408],
            }));
        }
        assert!(cam.warning)
    }
    #[test]
    fn actual_off_and_on() {
        let Some(off) = std::env::var_os("EMS_SECOND") else {
            return;
        };
        let on = std::env::var_os("EMS_PAIR").unwrap();
        let mut cam = Bodycam::new();
        let read = |path: std::path::PathBuf| {
            let img = image::open(path).unwrap().into_rgba8();
            let h = img.height() as i32;
            let [_, y, w, r] = Bodycam::region([0, 0, img.width() as i32, h]);
            let crop = image::imageops::crop_imm(&img, 0, y as u32, w as u32, r as u32).to_image();
            Bodycam::new().recorded(&crop, h)
        };
        let a = read(std::path::Path::new(&off).join("0001_16-59-10-908_0.png"));
        let b = read(std::path::Path::new(&off).join("0002_16-59-11-427_0.png"));
        let c = read(std::path::Path::new(&on).join("0001_16-49-27-222_0.png"));
        let d = read(std::path::Path::new(&on).join("0002_16-49-27-718_0.png"));
        assert!(a.panel && b.panel && !a.dot && !b.dot && c.dot && d.dot);
        for i in 0..6 {
            cam.observe(Some(if i % 2 == 0 { a.clone() } else { b.clone() }));
        }
        assert!(cam.warning);
        for i in 0..16 {
            cam.observe(Some(if i % 2 == 0 { c.clone() } else { d.clone() }));
        }
        assert!(!cam.warning);
    }
    #[test]
    fn frames() {
        let Some(dir) = std::env::var_os("EMS_PAIR") else {
            return;
        };
        let mut paths: Vec<std::path::PathBuf> =
            ["0001_16-49-27-222_0.png", "0002_16-49-27-718_0.png"]
                .into_iter()
                .map(|n| std::path::Path::new(&dir).join(n))
                .collect();
        paths.push(std::env::var_os("EMS_GAME_SAMPLE").unwrap().into());
        paths.extend(["../event1.png", "../event2.png", "../event3.png"].map(Into::into));
        let cam = Bodycam::new();
        let mut hits = vec![];
        for file in paths {
            let f = image::open(file).unwrap().into_rgba8();
            let h = f.height() as i32;
            let [_, y, w, r] = Bodycam::region([0, 0, f.width() as i32, h]);
            let mut crop =
                image::imageops::crop_imm(&f, 0, y as u32, w as u32, r as u32).to_image();
            hits.push(cam.recorded(&crop, h).panel);
            for (x, _, p) in crop.enumerate_pixels_mut() {
                if x < (h / 5) as u32 {
                    *p = image::Rgba([55, 55, 55, 255]);
                }
            }
            assert!(!cam.recorded(&crop, h).panel);
        }
        assert!(hits.iter().all(|&v| v), "{hits:?}");
    }
}
