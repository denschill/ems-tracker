use crate::hotkey::{Binding, Listener};
use crate::{detect::*, native, shift::*};
use eframe::egui::{ViewportCommand as Cmd, *};
use std::{
    fs,
    path::PathBuf,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
const MINT: Color32 = Color32::from_rgb(99, 234, 190);
const DARK: Color32 = Color32::from_rgb(19, 20, 24);
const TILE: Color32 = Color32::from_rgb(36, 38, 44);
const BLUE: Color32 = Color32::from_rgb(103, 194, 255);
const GREY: Color32 = Color32::from_rgb(171, 177, 191);
const LABELS: [&str; 6] = [
    "Таблетки",
    "Реанимации",
    "Физ. справки",
    "Псих. справки",
    "Таймер смены",
    "Telegram",
];
const COLORS: [Color32; 4] = [
    MINT,
    Color32::from_rgb(255, 130, 148),
    BLUE,
    Color32::from_rgb(196, 166, 255),
];
fn open(p: &std::path::Path) {
    let _ = Command::new("explorer.exe").arg(p).spawn();
}
fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
fn txt(ui: &Ui, x: f32, y: f32, t: &str, size: f32, c: Color32, strong: bool) {
    ui.painter().text(
        pos2(x, y),
        Align2::LEFT_CENTER,
        t,
        if strong {
            bold(size)
        } else {
            FontId::proportional(size)
        },
        c,
    );
}
fn target(ui: &Ui, key: &str, r: Rect) -> Response {
    ui.interact(r, Id::new(key), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
fn action(ui: &Ui, r: Rect, key: &str, accent: bool) -> bool {
    let response = target(ui, key, r);
    let color = if accent { MINT } else { TILE };
    ui.painter().rect_filled(
        r,
        12.,
        if response.hovered() {
            color.gamma_multiply(0.83)
        } else {
            color
        },
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        key,
        bold(15.),
        if accent { DARK } else { Color32::WHITE },
    );
    response.clicked()
}
fn date(p: &std::path::Path) -> String {
    let Some((dt, id)) = session_info(p) else {
        return String::new();
    };
    if id == 0 {
        dt.format("%d.%m.%Y   %H:%M:%S").to_string()
    } else {
        format!("№{id:04}   {}", dt.format("%d.%m.%Y   %H:%M"))
    }
}
fn valid_token(token: &str) -> bool {
    token.split_once(':').is_some_and(|(a, b)| {
        !a.is_empty()
            && a.bytes().all(|c| c.is_ascii_digit())
            && !b.is_empty()
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    })
}
fn probe(key: String, chat: String) -> Result<String, String> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(9))
        .build();
    let api = |method: &str, form: &[(&str, &str)]| -> Result<serde_json::Value, String> {
        let resp = agent
            .post(&format!("https://api.telegram.org/bot{key}/{method}"))
            .send_form(form);
        match resp {
            Ok(v) => {
                serde_json::from_str::<serde_json::Value>(&v.into_string().unwrap_or_default())
                    .ok()
                    .filter(|v| v["ok"] == true)
                    .map(|v| v["result"].clone())
                    .ok_or("Не удалось прочитать ответ Telegram.".into())
            }
            Err(ureq::Error::Status(429, _)) => {
                Err("Слишком много запросов. Повторите позже.".into())
            }
            Err(ureq::Error::Status(401 | 404, _)) => Err("Telegram отклонил токен бота.".into()),
            Err(ureq::Error::Status(400 | 403, _)) => {
                Err("Чат недоступен. Проверьте Chat ID и нажмите «Старт» в боте.".into())
            }
            _ => Err("Не удалось подключиться к Telegram. Проверьте сеть.".into()),
        }
    };
    let me = api("getMe", &[])?;
    let user = me["username"].as_str().unwrap_or("bot");
    if chat.is_empty() {
        return Ok(format!(
            "@{user} на связи. Для проверки чата введите Chat ID."
        ));
    }
    api("getChat", &[("chat_id", &chat)])?;
    Ok(format!("@{user} на связи. Чат доступен."))
}
#[path = "icons.rs"]
mod icons;
use icons::icon;
const WIDTHS: [f32; 6] = [133., 148., 154., 163., 119., 75.];
#[derive(Clone, PartialEq)]
struct Options {
    visible: [bool; 6],
    scale: f32,
    alpha: u8,
    side: usize,
    labels: bool,
}
impl Options {
    fn read(home: &std::path::Path) -> Self {
        let text = fs::read_to_string(home.join("overlay.cfg")).unwrap_or_default();
        let mut v: Vec<_> = text.split_whitespace().collect();
        if v.len() == 10 {
            v.remove(4);
        }
        Self {
            visible: std::array::from_fn(|i| v.get(i) != Some(&"0")),
            scale: v
                .get(6)
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(1.)
                .clamp(0.75, 1.5),
            alpha: v.get(7).and_then(|v| v.parse().ok()).unwrap_or(226),
            labels: v.get(9) != Some(&"0"),
            side: v.get(8).and_then(|v| v.parse().ok()).unwrap_or(0).min(3),
        }
    }
    fn save(&self, home: &std::path::Path) -> bool {
        let flags = self
            .visible
            .iter()
            .map(|&v| if v { "1" } else { "0" })
            .collect::<Vec<_>>()
            .join(" ");
        fs::write(
            home.join("overlay.cfg"),
            format!(
                "{flags} {} {} {} {} v2",
                self.scale, self.alpha, self.side, self.labels as u8
            ),
        )
        .is_ok()
    }
    fn widths(&self) -> [f32; 6] {
        if self.labels {
            WIDTHS
        } else {
            [77., 77., 77., 77., 119., 75.]
        }
    }
    fn size(&self) -> Vec2 {
        if self.side >= 2 {
            vec2(
                if self.labels { 196. } else { 118. },
                (if self.labels { 46. } else { 14. })
                    + self.visible.iter().filter(|&&v| v).count() as f32 * 35.,
            )
        } else {
            vec2(
                (if self.labels { 88. } else { 37. })
                    + self
                        .widths()
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| self.visible[*i])
                        .map(|(_, w)| *w)
                        .sum::<f32>(),
                39.,
            )
        }
    }
    fn fit_counts(&self, c: [usize; 4]) -> (Vec2, [f32; 6]) {
        let mut size = self.size();
        let mut widths = self.widths();
        let mut widest = 0f32;
        for i in 0..4 {
            if self.visible[i] {
                let extra = (c[i].to_string().len().saturating_sub(2) as f32) * 9.;
                widest = widest.max(extra);
                widths[i] += extra;
                if self.side < 2 {
                    size.x += extra;
                }
            }
        }
        if self.side >= 2 {
            size.x += widest;
        }
        (size, widths)
    }
    fn paint(
        &self,
        ui: &Ui,
        area: Rect,
        c: [usize; 4],
        clock: &str,
        tg: &str,
        flash: Option<(usize, Instant)>,
    ) {
        let p = ui.painter();
        let (size, widths) = self.fit_counts(c);
        let s = self
            .scale
            .min((area.width() - 8.) / size.x)
            .min((area.height() - 6.) / size.y);
        let r = Rect::from_center_size(area.center(), size * s);
        let vert = self.side >= 2;
        let at = |x, y| r.min + vec2(x, y) * s;
        p.rect(
            r,
            13. * s,
            Color32::from_rgba_unmultiplied(23, 26, 31, self.alpha),
            Stroke::new(1_f32, Color32::from_white_alpha(39)),
            StrokeKind::Inside,
        );
        let text = |pos, align, t: &str| {
            p.text(
                pos,
                align,
                t,
                FontId::proportional(14.5 * s),
                Color32::WHITE,
            );
        };
        let y = if vert { 21. } else { 19.5 };
        if self.labels || !vert {
            p.circle_filled(at(17., y), 4.4 * s, MINT);
        }
        if self.labels {
            p.text(
                at(30., y),
                Align2::LEFT_CENTER,
                "EMS",
                bold(15. * s),
                Color32::WHITE,
            );
        }
        let mut x = if self.labels { 81. } else { 30. };
        let mut row = if self.labels { 40. } else { 7. };
        let divider = Stroke::new(1_f32, Color32::from_white_alpha(70));
        if vert && self.labels {
            p.line_segment([at(13., row), at(size.x - 13., row)], divider);
        }
        for (i, &w) in widths.iter().enumerate() {
            if !self.visible[i] {
                continue;
            }
            if !vert {
                p.line_segment([at(x, 11.), at(x, 28.)], divider);
            }
            let cy = if vert { row + 17.5 } else { y };
            let ix = if vert { 21. } else { x + 23. };
            let color = match i {
                0..=3 => COLORS[i],
                4 => Color32::WHITE,
                _ => Color32::from_rgb(51, 174, 248),
            };
            let age = flash
                .filter(|(k, _)| *k == i)
                .map(|(_, t)| t.elapsed().as_secs_f32())
                .unwrap_or(1.);
            let pulse = (std::f32::consts::PI * (age / 0.42).min(1.)).sin();
            if pulse > 0.01 {
                p.circle_filled(
                    at(ix, cy),
                    s * (11. + 5. * pulse),
                    color.gamma_multiply(0.18 * pulse),
                );
            }
            icon(p, i, at(ix, cy), s * (1. + pulse * 0.24), color);
            if vert && self.labels {
                text(
                    at(39., cy),
                    Align2::LEFT_CENTER,
                    [
                        "Таблетки",
                        "Реанимации",
                        "Физ. справки",
                        "Псих. справки",
                        "Время",
                        "Telegram",
                    ][i],
                );
            }
            let end = if vert { size.x - 15. } else { x + w - 15. };
            if i == 5 {
                let pos = at(end - 6., cy);
                match tg {
                    "idle" => {
                        p.circle_stroke(pos, 3.7 * s, Stroke::new(1.6 * s, BLUE));
                    }
                    "OK" => icon(p, 6, pos, s, Color32::WHITE),
                    "!" => icon(p, 9, pos, s, COLORS[1]),
                    "…" => {
                        for dx in [-5., 0., 5.] {
                            p.circle_filled(pos + vec2(dx * s, 0.), 1.4 * s, GREY);
                        }
                    }
                    _ => icon(p, 10, pos, s, GREY),
                }
            } else {
                let value = if i == 4 {
                    clock.to_string()
                } else if !vert && self.labels {
                    format!("{} {}", LABELS[i], c[i])
                } else {
                    c[i].to_string()
                };
                if vert {
                    text(at(end, cy), Align2::RIGHT_CENTER, &value)
                } else {
                    text(at(ix + 16., cy), Align2::LEFT_CENTER, &value)
                }
                if let Some((k, t)) = flash {
                    let age = t.elapsed().as_secs_f32();
                    if k == i && age < 1. {
                        p.text(
                            at(end - 9., cy - 14. - (1. - (1. - age).powi(3)) * 21.),
                            Align2::CENTER_BOTTOM,
                            "+1",
                            bold(15. * s),
                            MINT.gamma_multiply(1. - age * age),
                        );
                    }
                }
            }
            row += 35.;
            x += w;
        }
    }
}
pub struct App {
    watch: bool,
    warning: bool,
    reason: &'static str,
    changed: Instant,
    bind: Binding,
    draft: Binding,
    listening: bool,
    listener: Option<Listener>,
    home: PathBuf,
    storage: Option<PathBuf>,
    page: u8,
    opt: Options,
    token: String,
    chat: String,
    info: String,
    saved: Option<Instant>,
    feedback: Option<Result<String, String>>,
    check: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    dirs: Vec<PathBuf>,
    files: Vec<Vec<PathBuf>>,
    selected: usize,
    session: Option<Shift>,
    tally: [usize; 4],
    started: Instant,
    flash: Option<(usize, Instant)>,
    tg: String,
    closing: bool,
    menu_pos: Option<Pos2>,
    paint_ack: Option<std::sync::mpsc::Sender<()>>,
    smoke: bool,
    frames: usize,
    update: Arc<AtomicBool>,
    thumbs: std::collections::HashMap<PathBuf, TextureHandle>,
}
impl App {
    pub fn new(ctx: &Context, smoke: bool) -> Self {
        let mut fonts = FontDefinitions::default();
        if let Ok(data) = fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
            fonts
                .font_data
                .insert("segoe".into(), FontData::from_owned(data).into());
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .insert(0, "segoe".into());
        }
        let mut names = fonts.families[&FontFamily::Proportional].clone();
        if let Ok(data) = fs::read("C:\\Windows\\Fonts\\seguisb.ttf") {
            fonts
                .font_data
                .insert("sb".into(), FontData::from_owned(data).into());
            names.insert(0, "sb".into());
        }
        fonts
            .families
            .insert(FontFamily::Name("semibold".into()), names);
        ctx.set_fonts(fonts);
        ctx.style_mut(|style| {
            style.visuals = Visuals::dark();
            style.visuals.selection.bg_fill = MINT;
            style.visuals.selection.stroke.color = DARK;
            style.visuals.override_text_color = Some(Color32::WHITE);
            style.spacing.item_spacing = vec2(10., 10.);
            style.spacing.interact_size.y = 28.;
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(15.));
        });
        let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default());
        let mut home = base.join("EMS Tracker");
        if !home.exists() && base.join("UMS Tracker").exists() {
            home = base.join("UMS Tracker")
        }
        if smoke {
            home = PathBuf::from("test-profile")
        }
        let _ = fs::create_dir_all(&home);
        let credentials = fs::read(home.join("settings.bin"))
            .ok()
            .and_then(|mut b| native::protect(&mut b, false))
            .and_then(|v| String::from_utf8(v).ok())
            .unwrap_or_default();
        let (token, chat) = credentials.split_once('\n').unwrap_or(("", ""));
        let storage = if smoke {
            Some(home.join("mock"))
        } else {
            native::documents().map(|d| d.join("EMS Tracker").join("Смены"))
        };
        let mut dirs = dirs(&home);
        if let Some(root) = &storage {
            dirs.extend(crate::shift::dirs(root));
            dirs.sort_by_cached_key(|p| std::cmp::Reverse(session_info(p)));
        }
        let files = dirs.iter().map(|d| journal(shots(d))).collect();
        let update = Arc::new(AtomicBool::new(false));
        let flag = update.clone();
        if !smoke {
            std::thread::spawn(move || {
                if let Ok(response) =
                    ureq::get("https://api.github.com/repos/denschill/ems-tracker/releases")
                        .set("User-Agent", "EMS-Tracker")
                        .timeout(Duration::from_secs(6))
                        .call()
                {
                    if let Ok(serde_json::Value::Array(data)) =
                        serde_json::from_str(&response.into_string().unwrap_or_default())
                    {
                        for r in data {
                            if let Some(tag) = r["tag_name"].as_str() {
                                let parts: Vec<u32> = tag
                                    .trim_start_matches('v')
                                    .split('-')
                                    .next()
                                    .unwrap_or("")
                                    .split('.')
                                    .filter_map(|s| s.parse().ok())
                                    .collect();
                                if parts.as_slice() > [1, 1, 0].as_slice() || tag == "v1.1.0" {
                                    flag.store(true, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                }
            });
        }
        Self {
            watch: fs::read_to_string(home.join("camera.cfg"))
                .unwrap_or_default()
                .trim()
                != "0",
            warning: false,
            reason: "Бодикамера: нет точки записи",
            changed: Instant::now(),
            bind: Binding::load(&home),
            draft: Binding::load(&home),
            listening: false,
            listener: None,
            storage,
            opt: Options::read(&home),
            home,
            token: token.into(),
            chat: chat.into(),
            dirs,
            files,
            page: 0,
            info: String::new(),
            saved: None,
            feedback: None,
            check: None,
            selected: 0,
            session: None,
            tally: [0; 4],
            started: Instant::now(),
            flash: None,
            tg: "–".into(),
            closing: false,
            menu_pos: None,
            paint_ack: None,
            smoke,
            frames: 0,
            update,
            thumbs: Default::default(),
        }
    }
    fn begin(&mut self, ctx: &Context) {
        let saved = fs::read(self.home.join("settings.bin"))
            .ok()
            .and_then(|mut b| native::protect(&mut b, false))
            .and_then(|v| String::from_utf8(v).ok())
            .unwrap_or_default();
        let (key, target) = saved.split_once('\n').unwrap_or(("", ""));
        self.token = key.to_string();
        self.chat = target.to_string();
        if self.smoke {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let listener = match self
            .bind
            .listen_for_shift(Some((stop.clone(), ctx.clone())))
        {
            Ok(l) => l,
            Err(e) => {
                self.info = e;
                return;
            }
        };
        let Some(storage) = self.storage.clone() else {
            self.info = "Папка «Документы» недоступна".into();
            return;
        };
        match start(
            storage,
            self.home.clone(),
            self.token.clone(),
            self.chat.clone(),
            self.watch,
            stop,
            ctx.clone(),
        ) {
            Err(e) => self.info = e.to_string(),
            Ok(session) => {
                self.started = Instant::now();
                self.menu_pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
                self.listener = Some(listener);
                self.session = Some(session);
                self.info.clear();
                if !self.chat.is_empty() {
                    self.tg = "idle".into()
                }
                ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::AlwaysOnTop));
                ctx.send_viewport_cmd(Cmd::MousePassthrough(true));
                let size = ctx.input(|i| i.viewport().monitor_size.unwrap_or(vec2(1280., 720.)));
                self.position(ctx, 0., 0., size.x, size.y);
            }
        }
    }
    fn position(&self, ctx: &Context, x: f32, y: f32, w: f32, h: f32) {
        let mut size = (self.opt.fit_counts([1_000_000; 4]).0 * self.opt.scale
            + if self.opt.side >= 2 {
                vec2(26., 62.)
            } else {
                vec2(20., 94.)
            })
        .min(vec2(w, h));
        if self.watch {
            size.x = size.x.max(306.).min(w);
            size.y = size.y.max(self.opt.size().y * self.opt.scale + 104.).min(h)
        }
        let cx = x + (w - size.x) / 2.;
        let cy = y + (h - size.y) / 2.;
        let point = match self.opt.side {
            1 => pos2(cx, y + h - size.y),
            2 => pos2(x, cy),
            3 => pos2(x + w - size.x, cy),
            _ => pos2(cx, y),
        };
        ctx.send_viewport_cmd(Cmd::InnerSize(size));
        ctx.send_viewport_cmd(Cmd::OuterPosition(point));
    }
    fn notice(&self, ui: &Ui, alpha: f32, t: f32) {
        if alpha <= 0. {
            return;
        }
        let p = ui.painter();
        let area = ui.max_rect();
        let y = if self.opt.side == 1 {
            area.top() + 23. + (1. - alpha) * 9.
        } else {
            area.bottom() - 23. - (1. - alpha) * 9.
        };
        let center = pos2(area.center().x, y);
        let r = Rect::from_center_size(center, vec2(286., 37.));
        let tint = Color32::from_rgb(255, 147, 114).gamma_multiply(alpha);
        p.rect(
            r,
            12.,
            Color32::from_rgb(48, 28, 30).gamma_multiply(alpha),
            Stroke::new(1_f32, tint.gamma_multiply(0.5)),
            StrokeKind::Inside,
        );
        let c = center - vec2(123., 0.);
        let pulse = (1. + (t * 4.).sin()) * 0.5;
        p.circle_filled(c, 6. + pulse * 4., tint.gamma_multiply(0.20 * (1. - pulse)));
        p.circle_filled(c, 4.2, tint);
        p.text(
            center + vec2(9., 0.),
            Align2::CENTER_CENTER,
            self.reason,
            bold(15.),
            Color32::WHITE.gamma_multiply(alpha),
        );
    }
    fn return_home(&mut self, ctx: &Context, dir: PathBuf) {
        self.listener.take();
        self.paint_ack = None;
        self.session.take();
        self.closing = false;
        self.warning = false;
        self.flash = None;
        self.tg = "–".into();
        self.tally = [0; 4];
        self.selected = 0;
        self.thumbs.clear();
        self.page = 0;
        self.changed = Instant::now();
        self.files.insert(0, journal(shots(&dir)));
        self.dirs.insert(0, dir);
        ctx.send_viewport_cmd(Cmd::MousePassthrough(false));
        ctx.send_viewport_cmd(Cmd::WindowLevel(WindowLevel::Normal));
        ctx.send_viewport_cmd(Cmd::Minimized(false));
        ctx.send_viewport_cmd(Cmd::Visible(true));
        ctx.send_viewport_cmd(Cmd::InnerSize(vec2(800., 568.)));
        if let Some(pos) = self.menu_pos.take() {
            ctx.send_viewport_cmd(Cmd::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(Cmd::Focus);
        ctx.request_repaint();
    }
    fn overlay(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.listener.as_ref().is_some_and(Listener::pressed)
            || ctx.input(|i| i.viewport().close_requested())
        {
            self.closing = true;
            self.session
                .as_ref()
                .unwrap()
                .stop
                .store(true, Ordering::Relaxed);
            ctx.send_viewport_cmd(Cmd::CancelClose);
        }
        if self.paint_ack.is_some()
            && ctx.input(|i| {
                i.events
                    .iter()
                    .any(|ev| matches!(ev, Event::Screenshot { .. }))
            })
        {
            if let Some(ack) = self.paint_ack.take() {
                let _ = ack.send(());
            }
        }
        let mut done = None;
        for m in self.session.as_ref().unwrap().rx.try_iter() {
            match m {
                Msg::Restore(c) => {
                    self.tally = c;
                    self.flash = None;
                    self.paint_ack = None;
                }
                Msg::Count(c, k, ack) => {
                    self.info.clear();
                    self.paint_ack = Some(ack);
                    ctx.send_viewport_cmd(Cmd::Screenshot(Default::default()));
                    self.tally = c;
                    self.flash = Some((k, Instant::now()))
                }
                Msg::Screen([x, y, w, h]) => {
                    let d = ctx.pixels_per_point();
                    self.position(&ctx, x as f32 / d, y as f32 / d, w as f32 / d, h as f32 / d)
                }
                Msg::Camera(missing, reason) => {
                    self.warning = missing;
                    if missing {
                        self.reason = reason
                    }
                }
                Msg::Status(s) => self.tg = s,
                Msg::Error(s) => self.info = s,
                Msg::Done(dir) => done = Some(dir),
            }
        }
        if let Some(dir) = done {
            self.return_home(&ctx, dir);
            return;
        }
        let t = self.started.elapsed().as_secs();
        let clock = format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60);
        self.opt
            .paint(ui, ui.max_rect(), self.tally, &clock, &self.tg, self.flash);
        let fade = ctx.animate_bool_with_time(
            Id::new("body-alert"),
            self.warning && !self.closing && self.info.is_empty(),
            0.32,
        );
        self.notice(ui, fade, self.started.elapsed().as_secs_f32());
        if self.closing || !self.info.is_empty() {
            ui.painter().text(
                ui.max_rect().center_bottom(),
                Align2::CENTER_BOTTOM,
                if self.closing {
                    "Завершаю смену…"
                } else {
                    &self.info
                },
                FontId::proportional(15.),
                MINT,
            );
        }
        ctx.request_repaint_after(Duration::from_millis(45));
    }
    fn navigate(&mut self, page: u8) {
        self.listening = false;
        self.draft = self.bind;
        self.info.clear();
        self.saved = None;
        self.check = None;
        self.feedback = None;
        self.opt = Options::read(&self.home);
        let data = fs::read(self.home.join("settings.bin"))
            .ok()
            .and_then(|mut b| native::protect(&mut b, false))
            .and_then(|v| String::from_utf8(v).ok())
            .unwrap_or_default();
        let (a, b) = data.split_once('\n').unwrap_or(("", ""));
        self.token = a.into();
        self.chat = b.into();
        self.changed = Instant::now();
        self.page = page;
    }
    fn main_page(&mut self, ui: &mut Ui) {
        let p = ui.painter();
        txt(ui, 38., 122., "Здравствуйте!", 32., Color32::WHITE, true);
        txt(ui, 39., 163., "Статистика за всё время", 15., GREY, false);
        let mut tally = [0; 4];
        for files in &self.files {
            for (i, k) in counts(files).into_iter().enumerate() {
                tally[i] += k;
            }
        }
        p.rect_filled(rect(38., 197., 724., 132.), 18., TILE);
        for i in 0..4 {
            let x = 38. + 181. * i as f32;
            if i > 0 {
                p.vline(x, 220.0..=306., Stroke::new(1_f32, Color32::from_gray(58)));
            }
            icon(p, i, pos2(x + 33., 231.), 1.06, COLORS[i]);
            txt(ui, x + 52., 231., LABELS[i], 14., GREY, false);
            txt(
                ui,
                x + 22.,
                282.,
                &tally[i].to_string(),
                34.,
                Color32::WHITE,
                true,
            );
        }
        txt(
            ui,
            40.,
            368.,
            &format!("Всего смен   {}", self.dirs.len()),
            16.,
            Color32::WHITE,
            true,
        );
        if let Some(d) = self.dirs.first() {
            txt(
                ui,
                230.,
                368.,
                &format!("Последняя смена   {}", date(d)),
                15.,
                GREY,
                false,
            );
        }
        if action(ui, rect(38., 411., 360., 54.), "Начать смену", true) {
            self.begin(ui.ctx())
        }
        if action(ui, rect(412., 411., 350., 54.), "Просмотреть смены", false) {
            self.navigate(3)
        }
        txt(
            ui,
            40.,
            514.,
            if self.chat.is_empty() {
                "Локальное сохранение"
            } else {
                "Telegram включён"
            },
            14.,
            GREY,
            false,
        );
        ui.painter().text(
            pos2(762., 514.),
            Align2::RIGHT_CENTER,
            format!("Завершить смену   {}", self.bind.label()),
            FontId::proportional(14.),
            GREY,
        );
        if self.update.load(Ordering::Relaxed)
            && action(ui, rect(580., 108., 181., 38.), "Новая версия", false)
        {
            ui.ctx().open_url(OpenUrl::new_tab(
                "https://github.com/denschill/ems-tracker/releases",
            ))
        }
    }
    fn preferences(&mut self, ui: &mut Ui) {
        txt(ui, 38., 115., "Настройки", 29., Color32::WHITE, true);
        let p = ui.painter();
        let location = ["Сверху", "Снизу", "Слева", "Справа"][self.opt.side];
        let values = [
            format!("{}  ·  {:.0}%", location, self.opt.scale * 100.),
            self.bind.label(),
            if self.chat.is_empty() {
                "Выключен".into()
            } else {
                "Настроен".into()
            },
        ];
        for (i, (id, title, sub, color)) in [
            (1, "Оверлей", "Расположение, счётчики и подписи", MINT),
            (
                5,
                "Горячая клавиша",
                "Завершение смены и сохранение отчёта",
                COLORS[3],
            ),
            (2, "Telegram", "Подключение бота и проверка связи", BLUE),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(38., 154. + i as f32 * 98., 724., 86.);
            let t = target(ui, title, r);
            let y = r.center().y;
            p.rect_filled(
                r,
                16.,
                if t.hovered() {
                    Color32::from_rgb(46, 49, 57)
                } else {
                    TILE
                },
            );
            let c = pos2(85., y);
            p.rect_filled(
                Rect::from_center_size(c, vec2(48., 48.)),
                14.,
                color.gamma_multiply(0.14),
            );
            let stroke = Stroke::new(1.8_f32, color);
            match id {
                1 => {
                    p.rect_stroke(
                        Rect::from_center_size(c - vec2(0., 2.), vec2(25., 16.)),
                        3.,
                        stroke,
                        StrokeKind::Middle,
                    );
                    p.line_segment([c + vec2(-6., 10.), c + vec2(6., 10.)], stroke);
                    p.line_segment([c + vec2(-8., -5.), c + vec2(8., -5.)], stroke);
                }
                5 => {
                    p.rect_stroke(
                        Rect::from_center_size(c, vec2(28., 19.)),
                        3.,
                        stroke,
                        StrokeKind::Middle,
                    );
                    for dx in -2..=2 {
                        for dy in [-4., 0.] {
                            p.circle_filled(c + vec2(dx as f32 * 4.5, dy), 1.1, color);
                        }
                    }
                    p.line_segment([c + vec2(-6., 5.), c + vec2(6., 5.)], stroke);
                }
                _ => icon(p, 5, c, 1.32, color),
            }
            txt(ui, 129., y - 13., title, 18., Color32::WHITE, true);
            txt(ui, 129., y + 15., sub, 14., GREY, false);
            p.text(
                pos2(698., y),
                Align2::RIGHT_CENTER,
                &values[i],
                FontId::proportional(15.),
                GREY,
            );
            p.add(Shape::line(
                vec![pos2(721., y - 6.), pos2(727., y), pos2(721., y + 6.)],
                Stroke::new(1.8_f32, GREY),
            ));
            if t.clicked() {
                self.navigate(id)
            }
        }
        let r = rect(38., 448., 724., 86.);
        let t = target(ui, "body-toggle", r);
        if t.clicked() {
            let next = !self.watch;
            if fs::write(self.home.join("camera.cfg"), if next { "1" } else { "0" }).is_ok() {
                self.watch = next;
                self.info.clear()
            } else {
                self.info = "Не удалось сохранить настройку".into()
            }
        }
        p.rect_filled(
            r,
            16.,
            if t.hovered() {
                Color32::from_rgb(46, 49, 57)
            } else {
                TILE
            },
        );
        let c = pos2(85., 491.);
        let amber = Color32::from_rgb(255, 170, 103);
        p.rect_filled(
            Rect::from_center_size(c, vec2(48., 48.)),
            14.,
            amber.gamma_multiply(0.14),
        );
        p.rect_stroke(
            Rect::from_center_size(c, vec2(19., 26.)),
            5.,
            Stroke::new(1.8_f32, amber),
            StrokeKind::Middle,
        );
        p.circle_stroke(c - vec2(0., 3.), 4.4, Stroke::new(1.8_f32, amber));
        p.circle_filled(c + vec2(0., 7.), 1.7, amber);
        txt(ui, 129., 478., "Боди-камера", 18., Color32::WHITE, true);
        txt(
            ui,
            129.,
            506.,
            "Следить за красной точкой и движением таймера",
            14.,
            GREY,
            false,
        );
        let progress = ui
            .ctx()
            .animate_bool_with_time(Id::new("cam-switch"), self.watch, 0.16);
        p.rect_filled(
            rect(685., 480., 42., 22.),
            11.,
            if self.watch {
                MINT
            } else {
                Color32::from_gray(80)
            },
        );
        p.circle_filled(
            pos2(696. + progress * 20., 491.),
            8.,
            if self.watch { DARK } else { Color32::WHITE },
        );
    }
    fn keys(&mut self, ui: &mut Ui) {
        txt(ui, 38., 110., "Горячая клавиша", 27., Color32::WHITE, true);
        txt(
            ui,
            38.,
            153.,
            "Сочетание действует во время смены, даже когда игра в фокусе.",
            15.,
            GREY,
            false,
        );
        let p = ui.painter();
        p.rect_filled(rect(38., 192., 724., 120.), 16., TILE);
        txt(ui, 60., 228., "Завершение смены", 18., Color32::WHITE, true);
        txt(
            ui,
            60.,
            270.,
            "Остановить запись и сохранить отчёт",
            14.,
            GREY,
            false,
        );
        let r = rect(438., 224., 300., 55.);
        let resp = target(ui, "capture", r);
        p.rect(
            r,
            12.,
            DARK,
            Stroke::new(
                1_f32,
                if self.listening || resp.hovered() {
                    MINT
                } else {
                    Color32::from_gray(77)
                },
            ),
            StrokeKind::Inside,
        );
        let label = self.draft.label();
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            if self.listening {
                "Нажмите сочетание…"
            } else {
                &label
            },
            bold(17.),
            MINT,
        );
        if self.listening {
            let focused = ui.ctx().input(|i| i.focused);
            if !focused {
                self.listening = false
            } else if let Some(key) = ui
                .ctx()
                .input(|i| i.events.iter().find_map(Binding::capture))
            {
                match key {
                    Ok(new) => {
                        if let Some(key) = new {
                            self.draft = key
                        }
                        self.listening = false;
                        self.info.clear()
                    }
                    Err(msg) => self.info = msg.into(),
                }
            }
        }
        if resp.clicked() {
            self.listening = !self.listening;
            self.info.clear()
        }
        txt(
            ui,
            39.,
            351.,
            if self.listening {
                "Нажмите клавиши одновременно. Для отмены нажмите Esc."
            } else {
                "Нажмите на сочетание, введите новое и нажмите «Сохранить»."
            },
            15.,
            GREY,
            false,
        );
        txt(ui,39.,386.,"F1–F24, Insert, Delete, Home, End, Page Up, Page Down. Буквы и цифры — с Ctrl, Alt или Shift.",14.,GREY,false);
        if action(ui, rect(38., 449., 180., 47.), "Сохранить", true) {
            if self.listening {
                self.info = "Сначала введите сочетание или нажмите Esc.".into()
            } else {
                match self.draft.listen() {
                    Err(e) => self.info = e,
                    Ok(_) => {
                        if self.draft.save(&self.home).is_ok() {
                            self.bind = self.draft;
                            self.navigate(6)
                        } else {
                            self.info = "Не удалось записать сочетание.".into()
                        }
                    }
                }
            }
        }
        if action(ui, rect(232., 449., 215., 47.), "По умолчанию", false) {
            self.listening = false;
            self.info.clear();
            self.draft = Binding::default()
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        let before = self.opt.clone();
        let p = ui.painter().clone();
        txt(ui, 38., 108., "Оверлей", 27., Color32::WHITE, true);
        txt(
            ui,
            38.,
            144.,
            "Скрытые события по-прежнему попадают в отчёт.",
            15.,
            GREY,
            false,
        );
        let vertical = self.opt.side >= 2;
        let (x, w, top) = if vertical {
            (38., 448., 181.)
        } else {
            (38., 724., 261.)
        };
        for i in 0..6 {
            let cw = (w - 12.) / 2.;
            let bx = x + (i % 2) as f32 * (cw + 12.);
            let y = top + (i / 2) as f32 * 44.;
            let r = rect(bx, y, cw, 38.);
            let response = target(ui, LABELS[i], r);
            if response.clicked() {
                self.opt.visible[i] = !self.opt.visible[i]
            }
            if response.hovered() {
                p.rect_filled(r, 9., TILE);
            }
            let on = self.opt.visible[i];
            icon(
                &p,
                i,
                pos2(bx + 14., y + 19.),
                0.92,
                if i < 4 {
                    COLORS[i]
                } else if i == 4 {
                    GREY
                } else {
                    BLUE
                },
            );
            txt(ui, bx + 35., y + 19., LABELS[i], 15., Color32::WHITE, false);
            p.rect_filled(
                rect(bx + cw - 47., y + 9., 36., 20.),
                10.,
                if on { MINT } else { Color32::from_gray(76) },
            );
            p.circle_filled(
                pos2(bx + cw - if on { 21. } else { 37. }, y + 19.),
                7.4,
                if on { DARK } else { Color32::WHITE },
            );
        }
        let segments = rect(411., 92., 351., 40.);
        p.rect_filled(segments, 12., TILE);
        for (i, label) in ["Сверху", "Снизу", "Слева", "Справа"].iter().enumerate()
        {
            let r = rect(415. + 86. * i as f32, 96., 85., 32.);
            let t = target(ui, label, r);
            if t.clicked() {
                self.opt.side = i;
            }
            if self.opt.side == i {
                p.rect_filled(r, 9., Color32::from_rgb(60, 65, 74));
            }
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                *label,
                bold(14.),
                if self.opt.side == i {
                    Color32::WHITE
                } else {
                    GREY
                },
            );
        }
        let preview = if vertical {
            rect(518., 172., 244., 292.)
        } else {
            rect(38., 174., 724., 72.)
        };
        p.rect_filled(preview, 14., Color32::from_rgb(43, 49, 57));
        self.opt
            .paint(ui, preview, [27, 5, 8, 3], "01:12:34", "OK", None);
        let ny = if vertical { 337. } else { 419. };
        for i in 0..2 {
            let xx = if vertical { 38. } else { 38. + 369. * i as f32 };
            let yy = if vertical { ny + i as f32 * 49. } else { ny };
            let len = if vertical { 242. } else { 151. };
            txt(
                ui,
                xx,
                yy,
                if i == 0 {
                    "Размер"
                } else {
                    "Плотность фона"
                },
                14.,
                GREY,
                false,
            );
            let left = xx + 125.;
            let t = ui
                .interact(
                    rect(left - 6., yy - 12., len + 12., 24.),
                    Id::new(("slider", i)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if let Some(pos) = t.interact_pointer_pos() {
                let v = ((pos.x - left) / len).clamp(0., 1.);
                if i == 0 {
                    self.opt.scale = 0.75 + (15. * v).round() * 0.05
                } else {
                    self.opt.alpha = (65. + 190. * v) as u8
                }
            }
            let (v, val) = if i == 0 {
                ((self.opt.scale - 0.75) / 0.75, self.opt.scale * 100.)
            } else {
                (
                    (self.opt.alpha as f32 - 65.) / 190.,
                    self.opt.alpha as f32 / 2.55,
                )
            };
            p.rect_filled(rect(left, yy - 2., len, 4.), 2., Color32::from_gray(73));
            p.rect_filled(rect(left, yy - 2., len * v, 4.), 2., MINT);
            p.circle_filled(pos2(left + v * len, yy), 7., Color32::WHITE);
            txt(
                ui,
                left + len + 20.,
                yy,
                &format!("{val:.0}%"),
                14.,
                Color32::WHITE,
                true,
            );
        }
        if action(ui, rect(38., 481., 183., 46.), "Сохранить", true) {
            if self.opt.save(&self.home) {
                self.saved = Some(Instant::now());
                self.info.clear()
            } else {
                self.info = "Ошибка записи".into()
            }
        }
        if action(ui, rect(234., 481., 162., 46.), "Показать всё", false) {
            self.opt.visible = [true; 6]
        }
        let label_rect = rect(588., 484., 174., 40.);
        if target(ui, "labels", label_rect).clicked() {
            self.opt.labels = !self.opt.labels
        }
        txt(ui, 636., 504., "Подписи", 15., Color32::WHITE, false);
        p.rect_filled(
            rect(726., 494., 36., 20.),
            10.,
            if self.opt.labels {
                MINT
            } else {
                Color32::from_gray(76)
            },
        );
        p.circle_filled(
            pos2(if self.opt.labels { 752. } else { 736. }, 504.),
            7.4,
            if self.opt.labels {
                DARK
            } else {
                Color32::WHITE
            },
        );
        if before != self.opt {
            self.saved = None
        }
        if self
            .saved
            .is_some_and(|t| t.elapsed() < Duration::from_secs(3))
        {
            icon(&p, 6, pos2(421., 504.), 0.93, MINT);
            txt(ui, 440., 504., "Оверлей сохранён", 15., MINT, false);
            ui.ctx().request_repaint_after(Duration::from_millis(300))
        }
    }
    fn telegram(&mut self, ui: &mut Ui) {
        txt(ui, 38., 109., "Telegram", 27., Color32::WHITE, true);
        txt(
            ui,
            38.,
            147.,
            "Бот отправляет полные снимки экрана и итог смены в выбранный чат.",
            15.,
            GREY,
            false,
        );
        for i in 0..2 {
            let y = 193. + i as f32 * 91.;
            txt(
                ui,
                38.,
                y,
                if i == 0 {
                    "Токен бота"
                } else {
                    "Chat ID"
                },
                15.,
                Color32::WHITE,
                true,
            );
            let r = rect(38., y + 19., 724., 46.);
            ui.painter().rect_filled(r, 10., TILE);
            let field = if i == 0 {
                &mut self.token
            } else {
                &mut self.chat
            };
            let input = TextEdit::singleline(field)
                .password(i == 0)
                .frame(false)
                .font(FontId::proportional(16.))
                .desired_width(693.)
                .hint_text(if i == 0 {
                    "Введите токен"
                } else {
                    "Числовой идентификатор чата"
                });
            if ui.put(r.shrink2(vec2(14., 9.)), input).changed() {
                self.check = None;
                self.feedback = None;
            }
        }
        txt(
            ui,
            38.,
            381.,
            "Чтобы отключить отправку, очистите оба поля и сохраните изменения.",
            14.,
            GREY,
            false,
        );
        if let Some(rx) = &self.check {
            if let Ok(result) = rx.try_recv() {
                self.feedback = Some(result);
                self.check = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(90));
            }
        }
        let save = action(ui, rect(38., 416., 183., 46.), "Сохранить", true);
        let check = action(
            ui,
            rect(234., 416., 196., 46.),
            if self.check.is_some() {
                "Проверяю…"
            } else {
                "Проверить связь"
            },
            false,
        ) && self.check.is_none();
        if save || check {
            let key = self.token.trim().to_owned();
            let chat = self.chat.trim().to_owned();
            if save && key.is_empty() && chat.is_empty()
                || valid_token(&key) && (chat.parse::<i64>().is_ok() || check && chat.is_empty())
            {
                if check {
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.check = Some(rx);
                    self.feedback = None;
                    ui.ctx().request_repaint();
                    std::thread::spawn(move || {
                        let _ = tx.send(probe(key, chat));
                    });
                } else {
                    let mut bytes = format!("{key}\n{chat}").into_bytes();
                    if native::protect(&mut bytes, true)
                        .is_some_and(|v| fs::write(self.home.join("settings.bin"), v).is_ok())
                    {
                        self.navigate(6)
                    } else {
                        self.feedback = Some(Err("Не удалось записать настройки.".into()))
                    }
                }
            } else {
                self.feedback = Some(Err("Проверьте токен и числовой Chat ID.".into()));
            }
        }
        if let Some(result) = &self.feedback {
            match result {
                Ok(s) => txt(ui, 38., 504., s, 15., MINT, false),
                Err(s) => txt(ui, 38., 504., s, 15., COLORS[1], false),
            }
        } else {
            txt(
                ui,
                38.,
                504.,
                "Проверка не отправляет сообщений или снимков.",
                14.,
                GREY,
                false,
            )
        }
    }
    fn history(&mut self, ui: &mut Ui) {
        let detail = self.page == 4;
        if detail {
            if action(ui, rect(38., 92., 106., 38.), "‹  К сменам", false) {
                self.page = 3;
                return;
            }
            txt(
                ui,
                164.,
                111.,
                &date(&self.dirs[self.selected]),
                21.,
                Color32::WHITE,
                true,
            );
            txt(
                ui,
                38.,
                157.,
                &summary(counts(&self.files[self.selected])),
                14.,
                GREY,
                false,
            );
        } else {
            txt(ui, 38., 110., "История смен", 27., Color32::WHITE, true);
            txt(
                ui,
                38.,
                154.,
                "Выберите смену, чтобы увидеть события и открыть снимки.",
                15.,
                GREY,
                false,
            );
        }
        if action(ui, rect(600., 92., 162., 40.), "Открыть папку", false) {
            if detail {
                open(&self.dirs[self.selected])
            } else if let Some(root) = &self.storage {
                if fs::create_dir_all(root).is_ok() {
                    open(root)
                } else {
                    self.info = "Не удалось открыть папку смен.".into()
                }
            } else {
                self.info = "Папка «Документы» недоступна.".into()
            }
        }
        let n = if detail {
            self.files[self.selected].len()
        } else {
            self.dirs.len()
        };
        if n == 0 {
            icon(ui.painter(), 8, pos2(400., 293.), 2., MINT);
            ui.painter().text(
                pos2(400., 345.),
                Align2::CENTER_CENTER,
                if detail {
                    "Нет снимков"
                } else {
                    "Здесь появится первая завершённая смена"
                },
                bold(18.),
                GREY,
            );
            return;
        }
        ui.scope_builder(
            UiBuilder::new().max_rect(rect(38., 190., 724., 333.)),
            |ui| {
                ScrollArea::vertical()
                    .id_salt(("history", detail, self.selected))
                    .show_rows(ui, 64., n, |ui, range| {
                        for idx in range {
                            let (r, _) = ui.allocate_exact_size(vec2(704., 64.), Sense::hover());
                            let y = r.center().y;
                            ui.painter().rect_filled(r, 12., TILE);
                            if !detail {
                                let date = date(&self.dirs[idx]);
                                let c = counts(&self.files[idx]);
                                txt(ui, 53., y, &date, 15., Color32::WHITE, true);
                                for (k, num) in c.iter().enumerate() {
                                    let x = 307. + k as f32 * 95.;
                                    icon(ui.painter(), k, pos2(x, y), 0.95, COLORS[k]);
                                    txt(
                                        ui,
                                        x + 18.,
                                        y,
                                        &num.to_string(),
                                        15.,
                                        Color32::WHITE,
                                        true,
                                    );
                                }
                                txt(ui, 708., y, "›", 25., GREY, false);
                                if target(ui, &format!("shift{idx}"), r).clicked() {
                                    self.selected = idx;
                                    self.page = 4;
                                    self.thumbs.clear();
                                    break;
                                }
                            } else {
                                let file = &self.files[self.selected][idx];
                                let k = kind(file);
                                let time = photo_time(file);
                                txt(ui, 53., y, &time, 15., GREY, false);
                                if k < 4 {
                                    icon(ui.painter(), k, pos2(152., y), 0.9, COLORS[k]);
                                }
                                txt(
                                    ui,
                                    170.,
                                    y,
                                    TYPES.get(k).unwrap_or(&"Архив"),
                                    14.,
                                    Color32::WHITE,
                                    true,
                                );
                                let thumb = self.dirs[self.selected]
                                    .join("preview")
                                    .join(file.file_name().unwrap());
                                if !self.thumbs.contains_key(file) {
                                    if let Ok(b) = image::open(thumb) {
                                        let b = b.to_rgba8();
                                        let img = ColorImage::from_rgba_unmultiplied(
                                            [b.width() as usize, b.height() as usize],
                                            &b,
                                        );
                                        self.thumbs.insert(
                                            file.clone(),
                                            ui.ctx().load_texture("thumb", img, Default::default()),
                                        );
                                    }
                                }
                                if let Some(tex) = self.thumbs.get(file) {
                                    let size = tex.size_vec2();
                                    let s = (201. / size.x).min(40. / size.y);
                                    ui.painter().image(
                                        tex.id(),
                                        Rect::from_center_size(pos2(408., y), size * s),
                                        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                                        Color32::WHITE,
                                    );
                                }
                                for (j, t) in ["Открыть", "Копировать"].iter().enumerate()
                                {
                                    let x = 528. + j as f32 * 90.;
                                    txt(ui, x, y, t, 14., MINT, true);
                                    if target(
                                        ui,
                                        &format!("entry{idx}-{j}"),
                                        rect(x, y - 18., 88., 36.),
                                    )
                                    .clicked()
                                    {
                                        if j == 0 {
                                            open(file)
                                        } else if let Ok(b) = image::open(file) {
                                            let b = b.into_rgba8();
                                            ui.ctx().copy_image(
                                                ColorImage::from_rgba_unmultiplied(
                                                    [b.width() as usize, b.height() as usize],
                                                    &b,
                                                ),
                                            );
                                            self.info = "Снимок скопирован".into()
                                        }
                                    }
                                }
                            }
                        }
                    });
            },
        );
    }
}
impl eframe::App for App {
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if self.smoke && self.frames == 0 && std::env::args().nth(1).as_deref() == Some("--cycle") {
            self.frames = 1;
            let (tx, rx) = std::sync::mpsc::channel();
            self.session = Some(Shift {
                rx,
                stop: Arc::new(AtomicBool::new(false)),
            });
            self.opt = Options::read(&self.home);
            self.tally = [0; 4];
            self.menu_pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));
            ctx.send_viewport_cmd(Cmd::MousePassthrough(true));
            ctx.send_viewport_cmd(Cmd::InnerSize(vec2(940., 150.)));
            let root = self
                .home
                .join("mock")
                .join("Смена 0001 — 01.01.2026 в 10-00-00");
            let wake = ctx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                let (ack, done) = std::sync::mpsc::channel();
                tx.send(Msg::Count([1, 0, 0, 0], 0, ack)).unwrap();
                wake.request_repaint();
                let ok = done.recv_timeout(Duration::from_secs(3)).is_ok();
                if ok {
                    let _ = std::fs::write("first-event.log", "ack");
                }
                let _ = tx.send(Msg::Done(root));
                wake.request_repaint();
            });
        }
        if self.smoke && std::env::args().nth(1).as_deref() == Some("--cycle") {
            ctx.input(|i| {
                for e in &i.events {
                    if let Event::Screenshot { image, .. } = e {
                        let buf: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        let file = if self.session.is_some() {
                            "cycle-hud.png"
                        } else {
                            "cycle-menu.png"
                        };
                        let _ = image::save_buffer(
                            file,
                            &buf,
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        );
                    }
                }
            });
            if self.session.is_none() {
                self.frames += 1;
                if self.frames == 14 {
                    ctx.send_viewport_cmd(Cmd::Screenshot(Default::default()));
                }
                if self.frames >= 24 {
                    ctx.send_viewport_cmd(Cmd::Close);
                    return;
                }
                ctx.request_repaint_after(Duration::from_millis(20));
            }
        }
        if self.session.is_some() {
            CentralPanel::default()
                .frame(Frame::NONE)
                .show(ctx, |ui| self.overlay(ui));
            return;
        }
        if self.smoke && std::env::args().nth(1).as_deref() != Some("--cycle") {
            self.frames += 1;
            let i = (self.frames - 1) / 7;
            if i >= 12 {
                ctx.send_viewport_cmd(Cmd::Close);
                return;
            }
            let file = [
                "home",
                "settings",
                "side",
                "telegram",
                "history",
                "hud",
                "vertical",
                "keys",
                "compact",
                "compact-side",
                "preferences",
                "warning",
            ][i];
            self.page = [0, 1, 1, 2, 3, 1, 1, 5, 1, 1, 6, 1][i];
            if i == 2 {
                self.saved = Some(Instant::now());
            }
            self.opt.labels = i < 8;
            self.opt.side = if i == 2 || i == 6 || i == 9 { 3 } else { 0 };
            if self.frames % 7 == 3 {
                ctx.send_viewport_cmd(Cmd::Screenshot(Default::default()))
            }
            let dpi = ctx.pixels_per_point();
            ctx.input(|input| {
                for event in &input.events {
                    if let Event::Screenshot { image, .. } = event {
                        let buf: Vec<_> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                        let frame = image::RgbaImage::from_raw(
                            image.width() as u32,
                            image.height() as u32,
                            buf,
                        )
                        .unwrap();
                        let size = if i == 11 {
                            vec2(650., 142.) * dpi
                        } else if matches!(i, 5 | 6 | 8 | 9) {
                            self.opt.size() * dpi + vec2(20., 20.)
                        } else {
                            vec2(frame.width() as f32, frame.height() as f32)
                        };
                        let w = frame.width().min(size.x as u32);
                        let h = frame.height().min(size.y as u32);
                        let _ = image::imageops::crop_imm(
                            &frame,
                            (frame.width() - w) / 2,
                            (frame.height() - h) / 2,
                            w,
                            h,
                        )
                        .to_image()
                        .save(format!("{file}.png"));
                    }
                }
            });
            ctx.request_repaint();
            if i == 11 {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    let a = Rect::from_center_size(ui.max_rect().center(), vec2(650., 142.));
                    ui.scope_builder(UiBuilder::new().max_rect(a), |ui| {
                        self.opt.paint(ui, a, [1, 0, 0, 0], "00:04:35", "OK", None);
                        self.notice(ui, 1., 0.);
                    });
                });
                return;
            }
            if matches!(i, 5 | 6 | 8 | 9) {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    self.opt
                        .paint(ui, ui.max_rect(), [27, 5, 8, 3], "01:12:34", "OK", None)
                });
                return;
            }
        }
        CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
            let p = ui.painter().clone();
            p.rect(
                rect(0., 0., 800., 568.),
                22.,
                DARK,
                Stroke::new(1_f32, Color32::from_gray(65)),
                StrokeKind::Inside,
            );
            p.hline(1.0..=799., 72., Stroke::new(1_f32, Color32::from_gray(49)));
            if ui
                .interact(rect(0., 0., 800., 72.), Id::new("drag"), Sense::drag())
                .drag_started()
            {
                ctx.send_viewport_cmd(Cmd::StartDrag)
            }
            if self.page == 0 {
                p.rect_filled(rect(34., 20., 32., 32.), 10., MINT);
                for size in [vec2(6., 18.), vec2(18., 6.)] {
                    p.rect_filled(Rect::from_center_size(pos2(50., 36.), size), 1.5, DARK);
                }
                txt(ui, 78., 36., "EMS Tracker", 18., Color32::WHITE, true);
            } else {
                let inside = matches!(self.page, 1 | 2 | 5);
                let back = target(ui, "back", rect(24., 15., 153., 42.));
                let color = if back.hovered() { MINT } else { Color32::WHITE };
                p.add(Shape::line(
                    vec![pos2(48., 29.), pos2(41., 36.), pos2(48., 43.)],
                    Stroke::new(2_f32, color),
                ));
                txt(
                    ui,
                    62.,
                    36.,
                    if inside {
                        "Настройки"
                    } else {
                        "На главную"
                    },
                    16.,
                    color,
                    true,
                );
                if back.clicked() {
                    self.navigate(if inside { 6 } else { 0 })
                }
            }
            if matches!(self.page, 0 | 3 | 4) {
                let r = rect(542., 16., 137., 40.);
                let gear = target(ui, "preferences", r);
                let col = if gear.hovered() {
                    MINT
                } else {
                    Color32::from_gray(214)
                };
                if gear.hovered() {
                    p.rect_filled(r, 11., TILE);
                }
                let center = pos2(562., 36.);
                p.circle_stroke(center, 7.1, Stroke::new(2_f32, col));
                p.circle_stroke(center, 2.6, Stroke::new(1.6_f32, col));
                for i in 0..8 {
                    let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                    p.line_segment([center + v * 7., center + v * 10.], Stroke::new(3_f32, col));
                }
                txt(ui, 582., 36., "Настройки", 15., col, true);
                if gear.clicked() {
                    self.navigate(6)
                }
            }
            for (id, x) in [(10, 713.), (9, 756.)] {
                let r = rect(x - 17., 19., 34., 34.);
                let t = target(ui, &format!("window{id}"), r);
                if t.hovered() {
                    p.rect_filled(
                        r,
                        9.,
                        if id == 9 {
                            Color32::from_rgb(150, 40, 56)
                        } else {
                            TILE
                        },
                    );
                }
                icon(&p, id, r.center(), 0.85, Color32::WHITE);
                if t.clicked() {
                    ctx.send_viewport_cmd(if id == 9 {
                        Cmd::Close
                    } else {
                        Cmd::Minimized(true)
                    })
                }
            }
            if !self.smoke {
                let f = (self.changed.elapsed().as_secs_f32() / 0.17).min(1.);
                ui.set_opacity(0.3 + 0.7 * (1. - (1. - f).powi(3)));
                if f < 1. {
                    ctx.request_repaint();
                }
            }
            match self.page {
                0 => self.main_page(ui),
                1 => self.settings(ui),
                2 => self.telegram(ui),
                5 => self.keys(ui),
                6 => self.preferences(ui),
                _ => self.history(ui),
            }
            if !self.info.is_empty() {
                txt(ui, 38., 545., &self.info, 14., GREY, false)
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_round_trip() {
        let dir = std::env::temp_dir().join(format!("ems-ui-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("overlay.cfg"), "1 0 1 1 0 1 0 1.15 196 1").unwrap();
        let mut opt = Options::read(&dir);
        assert_eq!(opt.visible, [true, false, true, true, true, false]);
        assert_eq!(opt.side, 1);
        assert_eq!(opt.alpha, 196);
        opt.visible = [true, false, true, false, true, false];
        opt.side = 3;
        opt.labels = false;
        opt.scale = 1.25;
        opt.alpha = 160;
        assert!(opt.save(&dir));
        let loaded = Options::read(&dir);
        assert_eq!(loaded.visible, opt.visible);
        assert_eq!(loaded.alpha, opt.alpha);
        assert_eq!(loaded.scale, opt.scale);
        assert_eq!(loaded.side, 3);
        assert!(!loaded.labels);
        fs::remove_file(dir.join("overlay.cfg")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn offline_ui() {
        let ctx = Context::default();
        let mut app = App::new(&ctx, true);
        let draw = |events: Vec<Event>, app: &mut App| {
            let input = RawInput {
                screen_rect: Some(rect(0., 0., 800., 568.)),
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                    if app.page == 6 {
                        app.preferences(ui)
                    } else if app.page == 2 {
                        app.telegram(ui)
                    } else {
                        app.settings(ui)
                    }
                });
            });
        };
        let click = |x, y, app: &mut App| {
            let pos = pos2(x, y);
            draw(vec![Event::PointerMoved(pos)], app);
            for pressed in [true, false] {
                draw(
                    vec![Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    }],
                    app,
                );
            }
        };
        app.home = std::env::temp_dir().join(format!("ems-buttons-{}", std::process::id()));
        fs::create_dir_all(&app.home).unwrap();
        app.opt.side = 0;
        app.page = 6;
        click(305., 217., &mut app);
        assert_eq!(app.page, 1);
        app.page = 6;
        click(305., 305., &mut app);
        assert_eq!(app.page, 5);
        app.page = 6;
        click(305., 395., &mut app);
        assert_eq!(app.page, 2);
        app.page = 1;
        click(720., 112., &mut app);
        assert_eq!(app.opt.side, 3);
        let old = app.opt.visible[0];
        click(210., 199., &mut app);
        assert_ne!(app.opt.visible[0], old);
        click(100., 502., &mut app);
        assert!(app.saved.is_some());
        assert_eq!(app.page, 1);
        app.page = 2;
        app.token.clear();
        app.chat.clear();
        click(339., 438., &mut app);
        assert!(matches!(app.feedback, Some(Err(_))));
        let _ = std::fs::remove_file(app.home.join("overlay.cfg"));
    }
    #[test]
    fn encrypted_settings() {
        let mut dummy = b"example\n123".to_vec();
        let mut enc = native::protect(&mut dummy, true).unwrap();
        assert_ne!(dummy, enc);
        assert_eq!(native::protect(&mut enc, false).unwrap(), dummy);
    }
}
#[cfg(test)]
mod lifecycle {
    use super::*;
    #[test]
    fn two_shifts_same_window() {
        let ctx = Context::default();
        let mut app = App::new(&ctx, true);
        let root = std::env::temp_dir().join(format!("ems-cycle-{}", std::process::id()));
        let home = root.join("settings");
        fs::create_dir_all(&home).unwrap();
        app.dirs.clear();
        app.files.clear();
        for n in 1..=2 {
            let stop = Arc::new(AtomicBool::new(true));
            let session = start(
                root.clone(),
                home.clone(),
                String::new(),
                String::new(),
                false,
                stop,
                ctx.clone(),
            )
            .unwrap();
            app.session = Some(session);
            app.closing = true;
            app.warning = true;
            app.tally = [9; 4];
            app.menu_pos = Some(pos2(130., 80.));
            let since = Instant::now();
            loop {
                let output = ctx.run(RawInput::default(), |ctx| {
                    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
                        if app.session.is_some() {
                            app.overlay(ui)
                        } else {
                            app.main_page(ui)
                        }
                    });
                });
                if app.session.is_none() {
                    let cmds = &output.viewport_output[&ViewportId::ROOT].commands;
                    assert!(cmds
                        .iter()
                        .any(|c| matches!(c, Cmd::MousePassthrough(false))));
                    assert!(cmds
                        .iter()
                        .any(|c| matches!(c, Cmd::WindowLevel(WindowLevel::Normal))));
                    assert!(cmds
                        .iter()
                        .any(|c| matches!(c,Cmd::InnerSize(size) if *size==vec2(800.,568.))));
                    assert!(cmds
                        .iter()
                        .any(|c| matches!(c,Cmd::OuterPosition(pos) if *pos==pos2(130.,80.))));
                    assert!(cmds.iter().any(|c| matches!(c, Cmd::Focus)));
                    assert!(!cmds.iter().any(|c| matches!(c, Cmd::Close)));
                    break;
                }
                assert!(since.elapsed() < Duration::from_secs(3));
                std::thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(app.page, 0);
            assert!(!app.warning && !app.closing);
            assert_eq!(app.tally, [0; 4]);
            assert_eq!(app.dirs.len(), n);
            assert_eq!(app.files.len(), n);
            assert!(app.dirs[0].join("Итог.txt").is_file());
        }
        for dir in app.dirs {
            fs::remove_file(dir.join("Итог.txt")).unwrap();
            fs::remove_dir(dir.join("preview")).unwrap();
            fs::remove_dir(dir).unwrap();
        }
        fs::remove_file(home.join("last-shift.cfg")).unwrap();
        fs::remove_dir(home).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
