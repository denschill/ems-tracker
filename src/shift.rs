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
pub fn dirs(base: &Path) -> Vec<PathBuf> {
    let mut list: Vec<_> = base
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && name(p).as_bytes().get(4) == Some(&b'-'))
        .collect();
    list.sort_unstable();
    list.reverse();
    list
}
pub fn name(p: &Path) -> &str {
    p.file_stem().and_then(|n| n.to_str()).unwrap_or("")
}
pub fn shots(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = dir
        .read_dir()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    files.sort();
    files
}
pub fn kind(p: &Path) -> usize {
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
    Count([usize; 4], usize),
    Status(String),
    Error(String),
    Done,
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
fn queue(p: PathBuf, chat: &str, jobs: &Sender<PathBuf>) -> io::Result<()> {
    if !chat.is_empty() {
        fs::write(pending(&p), chat)?;
        jobs.send(p).map_err(io::Error::other)?
    }
    Ok(())
}
fn save(dir: &Path, frame: &image::RgbaImage, hit: &Hit, num: usize) -> io::Result<PathBuf> {
    let file = dir.join(format!(
        "{num:04}_{}_{}.png",
        Local::now().format("%H-%M-%S-%3f"),
        hit.kind
    ));
    frame.save(&file).map_err(io::Error::other)?;
    let [x, y, w, h] = hit.rect;
    let preview = image::imageops::crop_imm(frame, x, y, w, h).to_image();
    let _ = preview.save(dir.join("preview").join(file.file_name().unwrap()));
    Ok(file)
}
pub fn start(home: PathBuf, legacy: PathBuf, token: String, chat: String) -> io::Result<Shift> {
    let start = Local::now();
    fs::create_dir_all(&home)?;
    let dir = home.join(start.format("%Y-%m-%d_%H-%M-%S_%3f").to_string());
    fs::create_dir(&dir)?;
    fs::create_dir(dir.join("preview"))?;
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    thread::spawn(move || {
        let (jobs, items) = channel::<PathBuf>();
        let (end, wait) = channel();
        if !token.is_empty() {
            let status = tx.clone();
            let target = chat.clone();
            thread::spawn(move || {
                let agent = ureq::AgentBuilder::new()
                    .timeout(Duration::from_secs(18))
                    .build();
                let mut failed = false;
                for file in items {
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
                let _ = end.send(());
            });
            for old in dirs(&home).into_iter().chain(dirs(&legacy)) {
                for f in shots(&old).into_iter().chain([old.join("Итог.txt")]) {
                    if f.exists()
                        && fs::read_to_string(pending(&f))
                            .is_ok_and(|s| s.trim_start_matches('\u{feff}') == chat)
                    {
                        let _ = jobs.send(f);
                    }
                }
            }
        }
        let mut det = Detector::new();
        let mut tally = [0usize; 4];

        let mut screen = [0; 4];
        while !flag.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(165));
            if flag.load(Ordering::Relaxed) {
                break;
            }
            let Some((hwnd, area @ [x, y, w, h])) = native::game() else {
                continue;
            };
            if screen != area {
                screen = area;
                let _ = tx.send(Msg::Screen(area));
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
            let Some(mut frame) = native::grab(hwnd, area) else {
                continue;
            };
            image::imageops::replace(&mut frame, &b, left.into(), (h - ch).into());
            for mut hit in hits {
                hit.rect[0] += left as u32;
                hit.rect[1] += (h - ch) as u32;
                match save(&dir, &frame, &hit, tally.iter().sum::<usize>() + 1) {
                    Ok(file) => {
                        tally[hit.kind] += 1;
                        let _ = tx.send(Msg::Count(tally, hit.kind));
                        if queue(file, &chat, &jobs).is_err() {
                            let _ = tx.send(Msg::Error("Ошибка очереди".into()));
                        }
                    }
                    Err(_) => {
                        let _ = tx.send(Msg::Error("Ошибка записи".into()));
                    }
                }
            }
        }
        let report = dir.join("Итог.txt");
        let text = format!(
            "EMS  •  {} — {}\n{}",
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
        if !chat.is_empty() {
            let _ = wait.recv_timeout(Duration::from_secs(12));
        }
        let _ = tx.send(Msg::Done);
    });
    Ok(Shift { rx, stop })
}
#[cfg(test)]
mod tests {
    use super::*;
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
            save(&dir, &image::RgbaImage::new(64, 64), &hit, k + 1).unwrap();
        }
        assert_eq!(dirs(&root), vec![dir.clone()]);
        assert_eq!(counts(&shots(&dir)), [1; 4]);
        assert_eq!(kind(Path::new("0001_21-00-00-000.png")), 0);
        assert_eq!(shots(&dir.join("preview")).len(), 4);
        for file in shots(&dir).into_iter().chain(shots(&dir.join("preview"))) {
            fs::remove_file(file).unwrap();
        }
        fs::remove_dir(dir.join("preview")).unwrap();
        fs::remove_dir(dir).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
