use image::{GrayImage, RgbaImage};
pub const TYPES: [&str; 4] = ["Таблетки", "Реанимации", "Физ. справки", "Псих. справки"];
pub struct Detector {
    templates: Vec<GrayImage>,
    states: [State; 4],
}
#[derive(Default)]
struct State {
    last: Vec<u8>,
    next: Vec<u8>,
    missed: u32,
}
pub struct Hit {
    pub kind: usize,
    pub rect: [u32; 4],
    pub key: Vec<u8>,
}
const W: usize = 92;
const H: usize = 30;
// Compare local strokes after compensating for the toast's subpixel motion.
fn similar(a: &[u8], b: &[u8]) -> bool {
    if a.len() != W * H || b.len() != W * H {
        return false;
    }
    if a == b {
        return true;
    }
    // First register the entire ID to half-sample precision. Then allow each
    // digit to shift by one sample to account for the toast scaling in.
    let mut best = (u32::MAX, 0, 0);
    for dy in -2i32..=2 {
        for dx in -4i32..=4 {
            let mut cost = 0u32;
            for x in 5..W - 5 {
                for y in 2..H - 2 {
                    let i = (x as i32 + dx) as usize * H + (y as i32 + dy) as usize;
                    cost += a[x * H + y].abs_diff(b[i]) as u32;
                }
            }
            best = best.min((cost, dx, dy));
        }
    }
    let (_, dx, dy) = best;
    for start in (0..W - 8).step_by(8) {
        let mut least = u32::MAX;
        for shift in -1..=1 {
            let mut err = 0;
            for x in start..(start + 16).min(W) {
                let nx = x as i32 + dx + shift;
                if !(0..W as i32).contains(&nx) {
                    continue;
                }
                for y in 2..H - 2 {
                    let delta =
                        a[x * H + y].abs_diff(b[nx as usize * H + (y as i32 + dy) as usize]) as u32;
                    err += delta * delta;
                }
            }
            least = least.min(err);
        }
        if least > 1_000_000 {
            return false;
        }
    }
    true
}
pub(crate) fn score(img: &RgbaImage, t: &GrayImage, x: i32, y: i32, s: f32) -> f32 {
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
                if k == 1 {
                    // Revive toasts end with a player ID. Reject continuing prose.
                    let bright = |a: f32, b: f32| {
                        let mut count = 0;
                        for yy in t + (3. * s) as i32..t + (14. * s) as i32 {
                            for xx in l + (a * s) as i32..l + (b * s) as i32 {
                                if img
                                    .get_pixel_checked(xx as u32, yy as u32)
                                    .is_some_and(|p| p[0].min(p[1]).min(p[2]) > 155)
                                {
                                    count += 1;
                                }
                            }
                        }
                        count
                    };
                    if bright(128., 145.) < 3 || bright(190., 219.) > 2 {
                        continue;
                    }
                }
                let key = fingerprint(img, k, l, t, s);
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
#[cfg(test)]
mod regression {
    use super::*;
    #[test]
    fn toast_animation() {
        let Some(dir) = std::env::var_os("EMS_PAIR") else {
            return;
        };
        let read = |file: &str| {
            let img = image::open(std::path::Path::new(&dir).join(file))
                .unwrap()
                .to_rgba8();
            let (w, h) = img.dimensions();
            let cw = h * 66 / 100;
            image::imageops::crop_imm(&img, (w - cw) / 2, h - h / 4, cw, h / 4).to_image()
        };
        let paths = ["0001_16-49-27-222_0.png", "0002_16-49-27-718_0.png"]
            .map(|n| std::path::Path::new(&dir).join(n));
        assert_eq!(crate::shift::journal(paths.to_vec()).len(), 1);
        let first = read("0001_16-49-27-222_0.png");
        let second = read("0002_16-49-27-718_0.png");
        let mut d = Detector::new();
        let a = d.detect(&first);
        let b = d.detect(&second);
        assert_eq!((a.len(), b.len()), (1, 1));
        assert!(similar(&a[0].key, &b[0].key));
        assert_eq!(d.events(&first).len(), 1);
        for _ in 0..8 {
            assert!(d.events(&second).is_empty(), "repeated event");
            assert!(d.events(&first).is_empty());
        }
        for _ in 0..6 {
            assert!(d.events(&second).is_empty(), "stable duplicate");
        }
        let mut changed = second.clone();
        let (x, y) = (b[0].rect[0] + 132, b[0].rect[1]);
        for i in 0..10 {
            for j in 0..23 {
                changed.put_pixel(x + i, y + j, *second.get_pixel(x + i + 10, y + j));
            }
        }
        assert!(!similar(&b[0].key, &d.detect(&changed)[0].key));
        assert!(d.events(&changed).is_empty());
        assert_eq!(d.events(&changed).len(), 1);
    }
}

fn fingerprint(img: &RgbaImage, k: usize, l: i32, t: i32, s: f32) -> Vec<u8> {
    let (w, h) = img.dimensions();
    let mut key = vec![];
    let off = [94, 128, 49, 49][k];

    for i in 0..W {
        for j in 0..H {
            let px = l as f32 + (off as f32 + i as f32 * 0.5) * s;
            let py = t as f32 + j as f32 * 0.5 * s;
            let x = (px as u32).min(w - 2);
            let y = (py as u32).min(h - 2);
            let v = |y| {
                img.get_pixel(x, y)[1] as f32 * (1. - px.fract())
                    + img.get_pixel(x + 1, y)[1] as f32 * px.fract()
            };
            key.push((v(y) * (1. - py.fract()) + v(y + 1) * py.fract()) as u8);
        }
    }
    let low = *key.iter().min().unwrap() as f32;
    let high = *key.iter().max().unwrap() as f32;
    for p in &mut key {
        *p = (((*p as f32 - low) / (high - low).max(1.) - 0.12) * 335.) as u8;
    }
    key
}
pub fn duplicate_previews(a: &RgbaImage, b: &RgbaImage) -> bool {
    let valid = |p: &RgbaImage| {
        p.width() > 95
            && p.width() < 850
            && (9.0..11.1).contains(&(p.width() as f32 / p.height() as f32))
    };
    if !valid(a) || !valid(b) {
        return false;
    }
    let key = |p: &RgbaImage| fingerprint(p, 0, 0, 0, (p.width() as f32 + 0.5) / 183.);
    let x = key(a);
    let y = key(b);
    x.iter().filter(|&&n| n > 160).count() > 75 && similar(&x, &y)
}
#[cfg(test)]
#[test]
fn second_pair() {
    let Some(dir) = std::env::var_os("EMS_SECOND") else {
        return;
    };
    let paths = ["0001_16-59-10-908_0.png", "0002_16-59-11-427_0.png"]
        .map(|n| std::path::Path::new(&dir).join(n));
    let mut d = Detector::new();
    let crops = paths.each_ref().map(|p| {
        let img = image::open(p).unwrap().to_rgba8();
        let (w, h) = img.dimensions();
        let cw = h * 66 / 100;
        image::imageops::crop_imm(&img, (w - cw) / 2, h - h / 4, cw, h / 4).to_image()
    });
    let hist = crate::shift::journal(paths.to_vec()).len();
    let mut count = 0;
    for i in [0, 1, 1, 1, 0, 0, 1, 1] {
        count += d.events(&crops[i]).len();
    }
    assert_eq!((hist, count), (1, 1));
}

#[test]
fn inventory_toast() {
    let Some(path) = std::env::var_os("EMS_INVENTORY") else {
        return;
    };
    let f = image::open(path).unwrap().to_rgba8();
    let (w, h) = f.dimensions();
    let cw = h * 66 / 100;
    let region = image::imageops::crop_imm(&f, (w - cw) / 2, h - h / 4, cw, h / 4).to_image();
    for scale in [1., 0.75, 0.5, 1.5] {
        let img = image::imageops::resize(
            &region,
            (cw as f32 * scale) as u32,
            (region.height() as f32 * scale) as u32,
            image::imageops::FilterType::Triangle,
        );
        let hits = Detector::new().detect(&img);
        assert!(
            hits.is_empty(),
            "scale {scale}, kind {}, rect {:?}",
            hits[0].kind,
            hits[0].rect
        );
    }
}
