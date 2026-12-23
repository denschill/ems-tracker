use image::{GrayImage, RgbaImage};
pub const TYPES: [&str; 4] = ["Таблетки", "Реанимации", "Физ. справки", "Псих. справки"];
pub struct Detector {
    templates: Vec<GrayImage>,
    states: [State; 4],
}
#[derive(Default)]
struct State {
    last: Vec<bool>,
    next: Vec<bool>,
    missed: u32,
}
pub struct Hit {
    pub kind: usize,
    pub rect: [u32; 4],
    pub key: Vec<bool>,
}
fn similar(a: &[bool], b: &[bool]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.chunks(60)
            .zip(b.chunks(60))
            .all(|(u, v)| u.iter().zip(v).filter(|(i, j)| i != j).count() < 12)
}
fn score(img: &RgbaImage, t: &GrayImage, x: i32, y: i32, s: f32) -> f32 {
    if x < 0
        || y < 0
        || x + (t.width() as f32 * s).ceil() as i32 >= img.width() as i32
        || y + (t.height() as f32 * s).ceil() as i32 >= img.height() as i32
    {
        return -1.;
    }
    let (mut a, mut b, mut c, mut d, mut e, mut n) = (0., 0., 0., 0., 0., 0.);
    let step = if t.width() > 40 { 5 } else { 2 };
    for i in (0..t.len()).step_by(step) {
        let u = t.as_raw()[i] as f32;
        let px = x + ((i as u32 % t.width()) as f32 * s).round() as i32;
        let py = y + ((i as u32 / t.width()) as f32 * s).round() as i32;
        let v = img.get_pixel(px as u32, py as u32)[1] as f32;
        a += u;
        b += v;
        c += u * u;
        d += v * v;
        e += u * v;
        n += 1.;
    }
    if d * n - b * b < 300. * n * n {
        return 0.;
    }
    (e * n - a * b) / ((c * n - a * a) * (d * n - b * b)).sqrt()
}
impl Detector {
    pub fn new() -> Self {
        let data: [&[u8]; 5] = [
            include_bytes!("../assets/pill.png"),
            include_bytes!("../assets/revive.png"),
            include_bytes!("../assets/issued.png"),
            include_bytes!("../assets/physical.png"),
            include_bytes!("../assets/mental.png"),
        ];
        Self {
            templates: data
                .iter()
                .map(|b| image::load_from_memory(b).unwrap().to_luma8())
                .collect(),
            states: Default::default(),
        }
    }
    pub fn detect(&self, img: &RgbaImage) -> Vec<Hit> {
        let (w, h) = img.dimensions();
        let green = |x, y| {
            let p = img.get_pixel(x, y);
            p[1] > 118 && p[1].saturating_sub(p[0]) > 52 && p[1].saturating_sub(p[2]) > 12
        };
        let mut hits = vec![];
        let mut skip = 0;
        let mut attempts = 0;
        for y in (4..h.saturating_sub(5)).step_by(2) {
            if y < skip {
                continue;
            }
            for x in 2..w / 2 {
                if !green(x, y) || green(x - 1, y) {
                    continue;
                }
                let scale = (w / 2 - x) as f32 / 174.;
                if !(0.58..3.5).contains(&scale)
                    || !green(x + 2, y)
                    || !green(x + (12. * scale) as u32, y)
                    || green(x + (18. * scale) as u32, y)
                {
                    continue;
                }
                attempts += 1;
                if attempts > 24 {
                    return hits;
                }
                let mut best = (0.67f32, 0, 0, 0, 0.);
                for k in 0..3 {
                    let base = if k == 2 { scale * 1.405 } else { scale };
                    let left =
                        x as i32 + (if k == 2 { 17. * base } else { 22. * base }).round() as i32;
                    for j in -3..=3 {
                        let s = base + j as f32 * 0.017;
                        for dx in -2..=2 {
                            for dy in -((10. * scale) as i32)..=2 {
                                let v = score(img, &self.templates[k], left + dx, y as i32 + dy, s);
                                if v > best.0 {
                                    best = (v, k, left + dx, y as i32 + dy, s)
                                }
                            }
                        }
                    }
                }
                let (_, mut k, l, t, s) = best;
                if s == 0. {
                    continue;
                }
                if k == 2 {
                    if best.0 < 0.75 {
                        continue;
                    }
                    if best.0 < 0.83 {
                        skip = y + (12. * scale) as u32;
                        break;
                    }
                    let mut word = (0.77f32, 0);
                    for m in 3..5 {
                        for row in [0, 16] {
                            for xx in
                                (if row == 0 { (60. * s) as i32 } else { 0 })..(205. * s) as i32
                            {
                                for dy in -((3. * s) as i32)..=((2. * s) as i32) {
                                    let v = score(
                                        img,
                                        &self.templates[m],
                                        l + xx,
                                        t + (row as f32 * s).round() as i32 + dy,
                                        s,
                                    );
                                    if v > word.0 {
                                        word = (v, m - 1)
                                    }
                                }
                            }
                        }
                    }
                    if word.1 == 0 {
                        continue;
                    }
                    k = word.1;
                }
                let mut key = vec![];
                let off = [94, 128, 49, 49][k];
                for i in 0..44 {
                    for j in 0..15 {
                        let px = (l + ((off + i) as f32 * s).round() as i32).min(w as i32 - 1);
                        let py = (t + (j as f32 * s).round() as i32).min(h as i32 - 1);
                        key.push(img.get_pixel(px as u32, py as u32)[1] > 145)
                    }
                }
                let width = ((if k >= 2 { 225. } else { 183. }) * s) as u32;
                hits.push(Hit {
                    kind: k,
                    key,
                    rect: [
                        l as u32,
                        t as u32,
                        width.min(w - l as u32),
                        ((if k >= 2 { 32. } else { 17. }) * s as f32)
                            .ceil()
                            .min((h - t as u32) as f32) as u32,
                    ],
                });
                skip = y + (18. * scale) as u32;
                break;
            }
        }
        hits
    }
    pub fn events(&mut self, img: &RgbaImage) -> Vec<Hit> {
        let hits = self.detect(img);
        let mut out = vec![];
        for (k, state) in self.states.iter_mut().enumerate() {
            if !hits.iter().any(|hit| hit.kind == k) {
                state.missed += 1;
                state.next.clear();
                if state.missed >= 4 {
                    state.last.clear()
                }
            }
        }
        for hit in hits {
            let state = &mut self.states[hit.kind];
            state.missed = 0;
            if similar(&state.last, &hit.key) {
                state.next.clear();
                continue;
            }
            if !state.last.is_empty() && !similar(&state.next, &hit.key) {
                state.next = hit.key;
                continue;
            }
            state.last = hit.key.clone();
            state.next.clear();
            out.push(hit);
        }
        out
    }
}
