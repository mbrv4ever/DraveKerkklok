// DraveKerkklok 1.0 - een klokje dat slaat zoals de kerk in Arnhem (Dravenlock, Roger & Claudio).
// Kwartier: 1 slag. Halfuur: 2 slagen. Heel uur: het aantal uren. Alleen overdag.
// Het klokgeluid wordt hier zelf berekend (geen geluidsbestanden).
#![windows_subsystem = "windows"]

use std::borrow::Cow;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use base64::Engine;
use serde_json::{json, Map, Value};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::IconExtWindows;
use tao::window::{Icon, WindowBuilder};
use wry::{WebContext, WebView, WebViewBuilder};

const APP: &str = "DraveKerkklok";
const VERSIE: &str = env!("CARGO_PKG_VERSION");
const PAGINA: &str = include_str!("klok.html");
const LOGO: &[u8] = include_bytes!("../assets/icon256.png");
const RATE: u32 = 22050;

enum Ev {
    Ipc(String),
    Slaat(u32),
}

fn app_map() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_else(|| PathBuf::from("."))
}
fn cfg_pad() -> PathBuf {
    app_map().join("dravekerkklok_config.json")
}
fn log_fout(s: &str) {
    let p = app_map().join("cache");
    let _ = std::fs::create_dir_all(&p);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p.join("error.log")) {
        let _ = writeln!(f, "{}", s);
    }
}
fn lees_cfg() -> Map<String, Value> {
    std::fs::read_to_string(cfg_pad()).ok()
        .and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
        .and_then(|v| v.as_object().cloned()).unwrap_or_default()
}
fn bewaar_cfg(c: &Map<String, Value>) {
    if let Ok(s) = serde_json::to_string_pretty(&Value::Object(c.clone())) {
        let _ = std::fs::write(cfg_pad(), s);
    }
}
fn getal(c: &Map<String, Value>, k: &str, d: f64) -> f64 {
    c.get(k).and_then(|v| v.as_f64()).unwrap_or(d)
}

// ---------------------------------------------------------------- Windows
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
#[repr(C)]
struct SysTime { j: u16, m: u16, wd: u16, d: u16, u: u16, mi: u16, s: u16, ms: u16 }
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(t: *mut SysTime);
}
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(snd: *const u8, hmod: isize, flags: u32) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(h: isize, op: *const u16, file: *const u16, params: *const u16, dir: *const u16, show: i32) -> isize;
}
fn nu() -> (u16, u16, u16) {
    let mut t = SysTime { j: 0, m: 0, wd: 0, d: 0, u: 0, mi: 0, s: 0, ms: 0 };
    unsafe { GetLocalTime(&mut t) };
    (t.u, t.mi, t.s)
}
fn open_extern(url: &str) {
    if url.starts_with("https://") {
        let (op, f) = (wide("open"), wide(url));
        unsafe { ShellExecuteW(0, op.as_ptr(), f.as_ptr(), std::ptr::null(), std::ptr::null(), 1) };
    }
}
fn autostart(aan: bool) -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let k = match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Software\\Microsoft\\Windows\\CurrentVersion\\Run", winreg::enums::KEY_ALL_ACCESS) {
        Ok(k) => k,
        Err(_) => return false,
    };
    if aan {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        k.set_value(APP, &format!("\"{exe}\" --stil")).is_ok()
    } else {
        let _ = k.delete_value(APP);
        true
    }
}
fn autostart_staat() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
        .and_then(|k| k.get_value::<String, _>(APP)).is_ok()
}

// ---------------------------------------------------------------- het klokgeluid
/// Een kerkklok: een paar boventonen (hum, grondtoon, kleine terts, kwint, octaaf...) die elk
/// in hun eigen tempo uitsterven, met een korte tik van de hamer.
fn klok_wav(slagen: u32, uur: bool, volume: f32) -> Vec<u8> {
    let f0: f32 = if uur { 196.0 } else { 294.0 };
    let tussen: f32 = if uur { 2.4 } else { 1.9 };
    let duur = (slagen as f32 - 1.0) * tussen + if uur { 7.0 } else { 5.5 };
    let n = (duur * RATE as f32) as usize;
    let mut buf = vec![0f32; n];
    // (verhouding, sterkte, uitsterftijd in s)
    let delen: [(f32, f32, f32); 9] = [
        (0.5, 0.35, 4.5), (1.0, 0.55, 3.2), (1.19, 0.30, 2.4), (1.5, 0.22, 2.0), (2.0, 0.40, 1.6),
        (2.52, 0.14, 1.1), (2.66, 0.10, 1.0), (3.01, 0.12, 0.8), (4.16, 0.07, 0.5),
    ];
    let mut zaad: u32 = 12345;
    for k in 0..slagen {
        let start = (k as f32 * tussen * RATE as f32) as usize;
        let sterk = if k == 0 { 1.0 } else { 0.92 + 0.08 * ((k % 3) as f32 / 2.0) };
        for (i, smp) in buf.iter_mut().enumerate().skip(start) {
            let t = (i - start) as f32 / RATE as f32;
            if t > 8.0 { break; }
            let mut v = 0.0;
            for (j, (r, a, d)) in delen.iter().enumerate() {
                let f = f0 * r * (1.0 + 0.0015 * j as f32);
                // lichte zweving maakt het levendig
                let zw = 1.0 + 0.04 * (2.0 * std::f32::consts::PI * (0.7 + j as f32 * 0.3) * t).sin();
                v += a * (-t / d).exp() * (2.0 * std::f32::consts::PI * f * t).sin() * zw;
            }
            // hamertik: korte ruis met snel verval
            if t < 0.03 {
                zaad = zaad.wrapping_mul(1103515245).wrapping_add(12345);
                let ruis = ((zaad >> 16) & 0x7fff) as f32 / 16384.0 - 1.0;
                v += ruis * 0.25 * (1.0 - t / 0.03);
            }
            let aanzet = (t / 0.004).min(1.0);
            *smp += v * aanzet * sterk;
        }
    }
    let piek = buf.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    let schaal = 0.9 / piek * volume.clamp(0.05, 1.0);
    let mut wav = Vec::with_capacity(44 + n * 2);
    let data_len = (n * 2) as u32;
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    for x in buf {
        let s = (x * schaal * 32767.0).clamp(-32767.0, 32767.0) as i16;
        wav.extend_from_slice(&s.to_le_bytes());
    }
    wav
}
static GELUID: Mutex<Vec<u8>> = Mutex::new(Vec::new());
fn speel(slagen: u32, uur: bool, volume: f32) {
    let wav = klok_wav(slagen, uur, volume);
    if let Ok(mut g) = GELUID.lock() {
        unsafe { PlaySoundW(std::ptr::null(), 0, 0) }; // vorige stoppen
        *g = wav;
        // SND_MEMORY 0x4 | SND_ASYNC 0x1 | SND_NODEFAULT 0x2
        unsafe { PlaySoundW(g.as_ptr(), 0, 0x0004 | 0x0001 | 0x0002) };
    }
}

/// Hoeveel slagen hoort er bij dit moment? 0 = niet slaan.
fn slagen_op(u: u16, m: u16) -> u32 {
    match m {
        0 => { let h = (u % 12) as u32; if h == 0 { 12 } else { h } }
        30 => 2,
        15 | 45 => 1,
        _ => 0,
    }
}

fn main() {
    std::panic::set_hook(Box::new(|info| log_fout(&format!("paniek: {info}"))));
    let stil_start = std::env::args().any(|a| a == "--stil");
    let cfg = Arc::new(Mutex::new(lees_cfg()));
    let mut init = cfg.lock().unwrap().clone();
    init.insert("version".into(), json!(VERSIE));
    init.insert("autostart".into(), json!(autostart_staat()));
    init.insert("logo".into(), json!(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(LOGO))));
    let init = format!("window.__kkCfg = {};", Value::Object(init));

    let ev = EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy: EventLoopProxy<Ev> = ev.create_proxy();

    // de klok zelf: kijkt elke seconde hoe laat het is
    {
        let cfg = cfg.clone();
        let p = proxy.clone();
        std::thread::spawn(move || {
            let mut laatst: (u16, u16) = (99, 99);
            loop {
                std::thread::sleep(std::time::Duration::from_millis(400));
                let (u, m, s) = nu();
                if s > 5 || (u, m) == laatst {
                    continue;
                }
                let n = slagen_op(u, m);
                if n == 0 {
                    continue;
                }
                laatst = (u, m);
                let c = cfg.lock().map(|c| c.clone()).unwrap_or_default();
                let aan = c.get("aan").and_then(|v| v.as_bool()).unwrap_or(true);
                let van = getal(&c, "van", 8.0) as u32;
                let tot = getal(&c, "tot", 22.0) as u32;
                let t = u as u32 * 60 + m as u32;
                if !aan || van >= tot || t < van * 60 || t > tot * 60 {
                    continue;
                }
                let vol = getal(&c, "vol", 70.0) as f32 / 100.0;
                speel(n, m == 0, vol);
                let _ = p.send_event(Ev::Slaat(n));
            }
        });
    }

    let mut wb = WindowBuilder::new().with_title(APP).with_inner_size(tao::dpi::LogicalSize::new(460.0, 800.0)).with_visible(true);
    if let Ok(icon) = Icon::from_resource(1, None) {
        wb = wb.with_window_icon(Some(icon));
    }
    let win = match wb.build(&ev) {
        Ok(w) => w,
        Err(e) => { log_fout(&format!("venster: {e}")); return; }
    };
    if stil_start {
        win.set_minimized(true);
    }
    let data = app_map().join("cache").join("webview");
    let _ = std::fs::create_dir_all(&data);
    let mut ctx = WebContext::new(Some(data));
    let p2 = proxy.clone();
    let wv: WebView = match WebViewBuilder::new_with_web_context(&mut ctx)
        .with_initialization_script(&init)
        .with_custom_protocol("kerkklok".into(), |_id, req| {
            if req.uri().path() == "/" {
                wry::http::Response::builder().header("Content-Type", "text/html; charset=utf-8").body(Cow::Borrowed(PAGINA.as_bytes())).unwrap()
            } else {
                wry::http::Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap()
            }
        })
        .with_url("http://kerkklok.localhost/")
        .with_ipc_handler(move |req| { let _ = p2.send_event(Ev::Ipc(req.body().clone())); })
        .with_navigation_handler(|url| url.starts_with("http://kerkklok.localhost") || url.starts_with("about:"))
        .with_devtools(false)
        .build(&win)
    {
        Ok(w) => w,
        Err(e) => { log_fout(&format!("webview: {e}")); return; }
    };
    let zoom = getal(&cfg.lock().unwrap(), "zoom", 1.0);
    let _ = wv.zoom(zoom);

    ev.run(move |event, _, cf| {
        *cf = ControlFlow::Wait;
        let _ = &ctx;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *cf = ControlFlow::Exit,
            Event::UserEvent(Ev::Slaat(n)) => {
                let _ = wv.evaluate_script(&format!("try{{KK.slaat({n})}}catch(_){{}}"));
            }
            Event::UserEvent(Ev::Ipc(s)) => {
                let v: Value = match serde_json::from_str(&s) { Ok(v) => v, Err(_) => return };
                match v.get("cmd").and_then(|x| x.as_str()).unwrap_or("") {
                    "cfg" => {
                        if let (Some(k), Ok(mut c)) = (v.get("key").and_then(|x| x.as_str()), cfg.lock()) {
                            c.insert(k.to_string(), v.get("value").cloned().unwrap_or(Value::Null));
                            bewaar_cfg(&c);
                        }
                    }
                    "proef" => {
                        let n = v.get("slagen").and_then(|x| x.as_u64()).unwrap_or(1).clamp(1, 12) as u32;
                        let uur = v.get("soort").and_then(|x| x.as_str()) == Some("uur");
                        let vol = getal(&cfg.lock().unwrap(), "vol", 70.0) as f32 / 100.0;
                        speel(n, uur, vol);
                        let _ = wv.evaluate_script(&format!("try{{KK.slaat({n})}}catch(_){{}}"));
                    }
                    "autostart" => {
                        let aan = v.get("aan").and_then(|x| x.as_bool()).unwrap_or(false);
                        let ok = autostart(aan);
                        let staat = autostart_staat();
                        if !ok { log_fout("autostart: kon register niet aanpassen"); }
                        let _ = wv.evaluate_script(&format!("try{{KK.autostart({staat})}}catch(_){{}}"));
                    }
                    "open_url" => open_extern(v.get("url").and_then(|x| x.as_str()).unwrap_or("")),
                    _ => {}
                }
            }
            _ => {}
        }
    });
}
