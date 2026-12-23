use crate::{detect::*, native};
use chrono::Local;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::*,
        Arc,
    },
    thread,
    time::Duration,
};
pub const FOLDERS: [&str; 4] = [
    "Таблетки",
    "Реанимации",
    "Справки о физическом здоровье",
    "Справки о психическом здоровье",
];
const TITLES: [&str; 5] = [
    "Таблетка",
    "Реанимация",
    "Справка о физическом здоровье",
    "Справка о психическом здоровье",
    "Архив",
];
pub fn session_info(p: &Path) -> Option<(chrono::NaiveDateTime, usize)> {
    let folder = p.file_name()?.to_str()?;
    if let Some(s) = folder.strip_prefix("Смена ") {
        let (id, when) = s.split_once(" — ")?;
        return Some((
            chrono::NaiveDateTime::parse_from_str(when, "%d.%m.%Y в %H-%M-%S").ok()?,
            id.parse().ok()?,
        ));
    }
    let mut fields = folder.split('_');
    let dt = chrono::NaiveDateTime::parse_from_str(
        &format!("{}_{}_{}", fields.next()?, fields.next()?, fields.next()?),
        "%Y-%m-%d_%H-%M-%S_%3f",
    )
    .ok()?;
    Some((dt, 0))
}
fn create_shift(
    base: &Path,
    config: &Path,
    start: chrono::NaiveDateTime,
) -> io::Result<(PathBuf, usize)> {
    fs::create_dir_all(base)?;
    let counter = config.join("last-shift.cfg");
    let previous = fs::read_to_string(&counter)
        .ok()
        .and_then(|n| n.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let all = dirs(base).into_iter().chain(dirs(config));
    let mut max = previous;
    let mut total = 0;
    for dir in all {
        total += 1;
        max = max.max(session_info(&dir).unwrap().1);
    }
    let number = max
        .max(total)
        .checked_add(1)
        .ok_or_else(|| io::Error::other("Ошибка номера смены"))?;
    let dir = base.join(format!(
        "Смена {number:04} — {}",
        start.format("%d.%m.%Y в %H-%M-%S")
    ));
    fs::create_dir(&dir)?;
    fs::create_dir(dir.join("preview"))?;
    fs::write(counter, number.to_string())?;
    Ok((dir, number))
}
fn photo_name(num: usize, k: usize, at: chrono::NaiveTime) -> String {
    format!("{num:04} — {} — {}.png", TITLES[k], at.format("%H-%M-%S"))
}
pub fn photo_time(p: &Path) -> String {
    let s = name(p);
    s.rsplit_once(" — ")
        .map(|(_, t)| t)
        .or_else(|| s.split('_').nth(1))
        .unwrap_or_default()
        .chars()
        .take(8)
        .collect::<String>()
        .replace('-', ":")
}
pub fn dirs(base: &Path) -> Vec<PathBuf> {
    let mut list: Vec<_> = base
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && session_info(p).is_some())
        .collect();
    list.sort_by_cached_key(|p| session_info(p));
    list.reverse();
    list
}
pub fn name(p: &Path) -> &str {
    p.file_stem().and_then(|n| n.to_str()).unwrap_or("")
}
fn direct_shots(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = dir
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort_by_key(|p| {
        name(p)
            .split([' ', '_'])
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(usize::MAX)
    });
    files
}
pub fn shots(dir: &Path) -> Vec<PathBuf> {
    let mut files = direct_shots(dir);
    let flat = files.len();
    for category in FOLDERS {
        files.extend(direct_shots(&dir.join(category)));
    }
    if files.len() > flat {
        files.sort_by_cached_key(|p| p.metadata().ok().and_then(|m| m.modified().ok()));
    }
    files
}
pub fn kind(p: &Path) -> usize {
    if let Some(label) = name(p).split(" — ").nth(1) {
        return TITLES.iter().position(|&v| v == label).unwrap_or(4);
    }
    name(p)
        .split('_')
        .nth(2)
        .and_then(|n| n.parse().ok())
        .filter(|&k| k < 5)
        .unwrap_or(0)
}
pub fn counts(files: &[PathBuf]) -> [usize; 4] {
    let mut c = [0; 4];
    for p in files {
        if let Some(n) = c.get_mut(kind(p)) {
            *n += 1
        }
    }
    c
}
pub fn summary(c: [usize; 4]) -> String {
    (0..4)
        .map(|k| format!("{}: {}", TYPES[k], c[k]))
        .collect::<Vec<_>>()
        .join("  ·  ")
}
pub enum Msg {
    Camera(bool, &'static str),
    Count([usize; 4], usize, Sender<()>),
    Restore([usize; 4]),
    Status(String),
    Error(String),
    Done(PathBuf),
    Screen([i32; 4]),
}
pub struct Shift {
    pub stop: Arc<AtomicBool>,
    pub rx: Receiver<Msg>,
}
fn send(agent: &ureq::Agent, token: &str, chat: &str, path: &Path) -> bool {
    let url = format!("https://api.telegram.org/bot{token}");
    if path.extension().is_some_and(|s| s == "txt") {
        let Ok(text) = fs::read_to_string(path) else {
            return false;
        };
        return agent
            .post(&format!("{url}/sendMessage"))
            .send_form(&[("chat_id", chat), ("text", &text)])
            .is_ok();
    }
    let Ok(bytes) = fs::read(path) else {
        return false;
    };
    let sep = "----EMSForma494ee87ff";
    let mut form=format!("--{sep}\r\nContent-Disposition: form-data; name=\"chat_id\"\r\n\r\n{chat}\r\n--{sep}\r\nContent-Disposition: form-data; name=\"document\"; filename=\"{}.png\"\r\nContent-Type: image/png\r\n\r\n",name(path)).into_bytes();
    form.extend(bytes);
    form.extend(format!("\r\n--{sep}--\r\n").as_bytes());
    agent
        .post(&format!("{url}/sendDocument"))
        .set(
            "Content-Type",
            &format!("multipart/form-data; boundary={sep}"),
        )
        .send_bytes(&form)
        .is_ok()
}
fn pending(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".pending");
    s.into()
}
static IN_FLIGHT: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
    std::sync::LazyLock::new(Default::default);
struct Upload(PathBuf);
impl Drop for Upload {
    fn drop(&mut self) {
        IN_FLIGHT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&self.0);
    }
}
fn enqueue(p: PathBuf, jobs: &Sender<Upload>) -> io::Result<()> {
    let mut active = IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner());
    if !pending(&p).exists() || !active.insert(p.clone()) {
        return Ok(());
    }
    drop(active);
    jobs.send(Upload(p))
        .map_err(|_| io::Error::other("Очередь недоступна"))
}
fn queue(p: PathBuf, chat: &str, jobs: &Sender<Upload>) -> io::Result<()> {
    if !chat.is_empty() {
        fs::write(pending(&p), chat)?;
        enqueue(p, jobs)?
    }
    Ok(())
}
fn save(dir: &Path, frame: &image::RgbaImage, hit: &Hit, num: usize) -> io::Result<PathBuf> {
    let category = dir.join(FOLDERS[hit.kind]);
    fs::create_dir_all(&category)?;
    let file = category.join(photo_name(num, hit.kind, Local::now().time()));
    frame.save(&file).map_err(io::Error::other)?;
    let [x, y, w, h] = hit.rect;
    let preview = image::imageops::crop_imm(frame, x, y, w, h).to_image();
    let _ = preview.save(dir.join("preview").join(file.file_name().unwrap()));
    Ok(file)
}
pub fn start(
    home: PathBuf,
    legacy: PathBuf,
    token: String,
    chat: String,
    watch: bool,
    stop: Arc<AtomicBool>,
    ctx: eframe::egui::Context,
) -> io::Result<Shift> {
    let start = Local::now();
    let (dir, number) = create_shift(&home, &legacy, start.naive_local())?;
    let (tx, rx) = channel();

    let flag = stop.clone();
    thread::spawn(move || {
        let (jobs, items) = channel::<Upload>();

        if !token.is_empty() {
            let status = tx.clone();
            let target = chat.clone();
            thread::spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(18))
                    .build();
                let mut failed = false;
                for job in items {
                    let file = &job.0;
                    let _ = status.send(Msg::Status("…".into()));
                    let mut ok = false;
                    for i in 0..3 {
                        if i > 0 {
                            thread::sleep(Duration::from_secs(i * 2))
                        }
                        if send(&agent, &token, &target, &file) {
                            ok = fs::remove_file(pending(&file)).is_ok();
                            break;
                        }
                    }
                    failed |= !ok;
                    let _ = status.send(Msg::Status(if failed { "!" } else { "OK" }.into()));
                }
            });
            for old in dirs(&home).into_iter().chain(dirs(&legacy)) {
                if flag.load(Ordering::Acquire) {
                    break;
                }
                for f in shots(&old).into_iter().chain([old.join("Итог.txt")]) {
                    if flag.load(Ordering::Acquire) {
                        break;
                    }
                    if f.exists()
                        && fs::read_to_string(pending(&f))
                            .is_ok_and(|s| s.trim_start_matches('\u{feff}') == chat)
                    {
                        let _ = enqueue(f, &jobs);
                    }
                }
            }
        }
        let mut det = Detector::new();
        let mut tally = [0usize; 4];

        let mut screen = [0; 4];
        let mut camera = crate::bodycam::Bodycam::new();
        let mut tick = std::time::Instant::now();
        while !flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(165));
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let Some((hwnd, area @ [x, y, w, h])) = native::game() else {
                if let Some(v) = camera.observe(None) {
                    let _ = tx.send(Msg::Camera(v, camera.reason));
                }
                continue;
            };
            if screen != area {
                screen = area;
                let _ = tx.send(Msg::Screen(area));
            }
            if watch && tick.elapsed() >= Duration::from_millis(480) {
                tick = std::time::Instant::now();
                let seen = native::grab(hwnd, crate::bodycam::Bodycam::region(area))
                    .map(|b| camera.recorded(&b, h));
                if let Some(v) = camera.observe(seen) {
                    let _ = tx.send(Msg::Camera(v, camera.reason));
                }
            }
            let cw = w.min(h * 66 / 100);
            let ch = h / 4;
            let left = (w - cw) / 2;
            let Some(b) = native::grab(hwnd, [x + left, y + h - ch, cw, ch]) else {
                continue;
            };
            let hits = det.events(&b);
            if hits.is_empty() {
                continue;
            }

            for mut hit in hits {
                if flag.load(Ordering::Acquire) {
                    break;
                }
                let mut next = tally;
                next[hit.kind] += 1;
                let (ack, painted) = channel();
                if tx.send(Msg::Count(next, hit.kind, ack)).is_err() {
                    break;
                }
                ctx.request_repaint();
                if painted.recv_timeout(Duration::from_millis(1600)).is_err() {
                    let _ = tx.send(Msg::Restore(tally));
                    let _ = tx.send(Msg::Error("Оверлей не обновился".into()));
                    continue;
                }
                let Some(frame) = native::after_present(hwnd, area) else {
                    let _ = tx.send(Msg::Restore(tally));
                    let _ = tx.send(Msg::Error("Игра не в фокусе".into()));
                    continue;
                };
                // Locate the toast again in the newly captured frame as it may have moved.
                let region = image::imageops::crop_imm(
                    &frame,
                    left as u32,
                    (h - ch) as u32,
                    cw as u32,
                    ch as u32,
                )
                .to_image();
                if let Some(current) = det
                    .detect(&region)
                    .into_iter()
                    .filter(|candidate| candidate.kind == hit.kind)
                    .min_by_key(|c| c.rect[1].abs_diff(hit.rect[1]))
                {
                    hit.rect = current.rect;
                } else {
                    let _ = tx.send(Msg::Restore(tally));
                    ctx.request_repaint();
                    continue;
                }
                hit.rect[0] += left as u32;
                hit.rect[1] += (h - ch) as u32;
                match save(&dir, &frame, &hit, next[hit.kind]) {
                    Ok(file) => {
                        tally = next;
                        if queue(file, &chat, &jobs).is_err() {
                            let _ = tx.send(Msg::Error("Ошибка очереди".into()));
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(Msg::Restore(tally));
                        let _ = tx.send(Msg::Error("Ошибка записи".into()));
                    }
                }
            }
        }
        let report = dir.join("Итог.txt");
        let text = format!(
            "EMS  •  Смена {number:04}  •  {} — {}\n{}",
            start.format("%d.%m.%Y %H:%M:%S"),
            Local::now().format("%d.%m.%Y %H:%M:%S"),
            summary(tally)
        );
        if fs::write(&report, text)
            .and_then(|_| queue(report, &chat, &jobs))
            .is_err()
        {
            let _ = tx.send(Msg::Error("Ошибка отчёта".into()));
        }
        drop(jobs);
        let _ = tx.send(Msg::Done(dir));
        ctx.request_repaint();
    });
    Ok(Shift { rx, stop })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbering() {
        let root = std::env::temp_dir().join(format!("ems-number-{}", std::process::id()));
        let settings = root.join("settings");
        fs::create_dir_all(&settings).unwrap();
        let old = root.join("2026-01-02_03-04-05_123_abcde");
        fs::create_dir(&old).unwrap();
        let at = chrono::NaiveDate::from_ymd_opt(2026, 12, 23)
            .unwrap()
            .and_hms_opt(17, 41, 3)
            .unwrap();
        let (dir, n) = create_shift(&root, &settings, at).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            dir.file_name().unwrap(),
            "Смена 0002 — 23.12.2026 в 17-41-03"
        );
        assert_eq!(dirs(&root), vec![dir.clone(), old.clone()]);
        assert_eq!(photo_time(Path::new("0001_16-59-10-908_0.png")), "16:59:10");
        for k in 0..4 {
            let f = PathBuf::from(photo_name(k + 1, k, at.time()));
            assert_eq!(kind(&f), k);
            assert_eq!(photo_time(&f), "17:41:03");
        }
        for category in FOLDERS {
            let path = dir.join(category);
            if path.exists() {
                fs::remove_dir(path).unwrap();
            }
        }
        fs::remove_dir(dir.join("preview")).unwrap();
        fs::remove_dir(dir).unwrap();
        let (next, n) = create_shift(&root, &settings, at).unwrap();
        assert_eq!(n, 3);
        fs::remove_dir(next.join("preview")).unwrap();
        fs::remove_dir(next).unwrap();
        fs::remove_file(settings.join("last-shift.cfg")).unwrap();
        fs::remove_dir(settings).unwrap();
        fs::remove_dir(old).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn history() {
        let root = std::env::temp_dir().join(format!("ems-history-{}", std::process::id()));
        let dir = root.join("2026-01-02_03-04-05_000");
        fs::create_dir_all(dir.join("preview")).unwrap();
        for k in 0..4 {
            let hit = Hit {
                kind: k,
                key: vec![],
                rect: [0, 0, 20, 10],
            };
            let path = save(&dir, &image::RgbaImage::new(64, 64), &hit, 1).unwrap();
            assert_eq!(path.parent().unwrap(), dir.join(FOLDERS[k]));
            assert!(name(&path).starts_with("0001"));
        }
        assert_eq!(dirs(&root), vec![dir.clone()]);
        assert_eq!(counts(&shots(&dir)), [1; 4]);
        assert_eq!(
            photo_name(1_000_000, 0, Local::now().time())
                .split_whitespace()
                .next(),
            Some("1000000")
        );
        assert_eq!(kind(Path::new("0001_21-00-00-000.png")), 0);
        assert_eq!(shots(&dir.join("preview")).len(), 4);
        for file in shots(&dir).into_iter().chain(shots(&dir.join("preview"))) {
            fs::remove_file(file).unwrap();
        }
        for category in FOLDERS {
            let path = dir.join(category);
            if path.exists() {
                fs::remove_dir(path).unwrap();
            }
        }
        fs::remove_dir(dir.join("preview")).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
// Filter only the history view. Original files and reports stay intact.
pub fn journal(files: Vec<PathBuf>) -> Vec<PathBuf> {
    fn stamp(p: &Path) -> Option<chrono::NaiveTime> {
        chrono::NaiveTime::parse_from_str(name(p).split('_').nth(1)?, "%H-%M-%S-%3f").ok()
    }
    fn duplicate(a: &Path, b: &Path) -> Option<bool> {
        if kind(a) != 0 || kind(b) != 0 {
            return None;
        }
        let dt = (stamp(b)? - stamp(a)?).num_milliseconds();
        if !(0..=950).contains(&dt) {
            return None;
        }
        let load = |p: &Path| {
            Some(
                image::open(p.parent()?.join("preview").join(p.file_name()?))
                    .ok()?
                    .to_rgba8(),
            )
        };
        Some(duplicate_previews(&load(a)?, &load(b)?))
    }
    let mut kept: Vec<PathBuf> = vec![];
    for path in files {
        if kept
            .last()
            .is_some_and(|a| duplicate(a, &path) == Some(true))
        {
            continue;
        }
        kept.push(path)
    }
    kept
}
#[cfg(test)]
#[test]
fn no_duplicate_job_between_shifts() {
    let f = std::env::temp_dir().join(format!("ems-queue-{}.png", std::process::id()));
    let (tx, rx) = channel();
    queue(f.clone(), "test", &tx).unwrap();
    let job = rx.recv().unwrap();
    enqueue(f.clone(), &tx).unwrap();
    assert!(rx.try_recv().is_err());
    drop(job);
    enqueue(f.clone(), &tx).unwrap();
    assert!(rx.try_recv().is_ok());
    fs::remove_file(pending(&f)).unwrap();
}
