use crate::config::Config;
use chrono::{Local, Timelike};
use slint::ComponentHandle;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, TrayIconBuilder, TrayIconEvent};

slint::include_modules!();

#[link(name = "PowrProf")]
extern "system" {
    fn SetSuspendState(hibernate: u8, force_critical: u8, disable_wake_event: u8) -> u8;
}

fn trigger_sleep() {
    unsafe {
        SetSuspendState(0, 0, 0);
    }
}

fn config_path() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("config.json")))
        .unwrap_or_else(|| PathBuf::from("config.json"))
}

fn detect_local_ip() -> String {
    if let Ok(socket) = UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn load_tray_icon() -> Icon {
    let bytes = include_bytes!("../assets/icon.png");
    let img = image::load_from_memory(bytes)
        .expect("Failed to decode embedded icon.png")
        .into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).expect("Failed to create tray icon")
}

fn start_scheduler(shared_cfg: Arc<Mutex<Config>>) {
    thread::spawn(move || {
        let mut last_triggered_date = String::new();
        loop {
            thread::sleep(Duration::from_secs(15));
            let (enabled, hour, minute) = {
                let cfg = shared_cfg.lock().unwrap();
                (cfg.enabled, cfg.hour, cfg.minute)
            };
            if !enabled {
                continue;
            }
            let now = Local::now();
            if now.hour() == hour && now.minute() == minute {
                let today = now.format("%Y-%m-%d").to_string();
                if last_triggered_date != today {
                    last_triggered_date = today;
                    trigger_sleep();
                }
            }
        }
    });
}

fn handle_client(mut stream: TcpStream, expected_token: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 4096];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");

    if first_line.starts_with("GET /ping") {
        let _ = stream.write_all(b"HTTP/1.1 200 OK
Content-Length: 2
Connection: close

OK");
        let _ = stream.flush();
        return;
    }

    if first_line.starts_with("POST /sleep") {
        let mut provided_token = "";
        for line in req.lines().skip(1) {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("x-token") {
                    provided_token = v.trim();
                    break;
                }
            }
        }

        if provided_token == expected_token {
            let _ = stream.write_all(b"HTTP/1.1 200 OK
Content-Length: 2
Connection: close

OK");
            let _ = stream.flush();
            drop(stream);
            thread::sleep(Duration::from_millis(400));
            trigger_sleep();
        } else {
            let _ = stream.write_all(
                b"HTTP/1.1 403 Forbidden
Content-Length: 9
Connection: close

Forbidden",
            );
            let _ = stream.flush();
        }
        return;
    }

    let _ = stream.write_all(
        b"HTTP/1.1 404 Not Found
Content-Length: 9
Connection: close

Not Found",
    );
}

fn start_http_server(shared_cfg: Arc<Mutex<Config>>) {
    thread::spawn(move || loop {
        let port = shared_cfg.lock().unwrap().port;
        let addr = format!("0.0.0.0:{}", port);
        let listener = match TcpListener::bind(&addr) {
            Ok(l) => l,
            Err(_) => {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        let _ = listener.set_nonblocking(true);

        loop {
            let (current_port, token) = {
                let cfg = shared_cfg.lock().unwrap();
                (cfg.port, cfg.token.clone())
            };
            if current_port != port {
                break;
            }

            match listener.accept() {
                Ok((stream, _)) => {
                    let tok = token.clone();
                    thread::spawn(move || handle_client(stream, &tok));
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(50));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(200));
                }
            }
        }
    });
}

pub fn run() {
    let cfg_path = config_path();
    let initial_cfg = Config::load_or_create(&cfg_path);
    let shared_cfg = Arc::new(Mutex::new(initial_cfg.clone()));

    start_scheduler(shared_cfg.clone());
    start_http_server(shared_cfg.clone());

    let ui = AppWindow::new().expect("Failed to create Slint window");
    ui.set_is_android(false);
    ui.set_schedule_enabled(initial_cfg.enabled);
    ui.set_schedule_hour(format!("{:02}", initial_cfg.hour).into());
    ui.set_schedule_minute(format!("{:02}", initial_cfg.minute).into());
    ui.set_local_ip(detect_local_ip().into());
    ui.set_port(initial_cfg.port.to_string().into());
    ui.set_token(initial_cfg.token.into());

    // System tray setup
    let tray_menu = Menu::new();
    let open_item = MenuItem::new("Открыть", true, None);
    let quit_item = MenuItem::new("Выход", true, None);
    let open_id = open_item.id().clone();
    let quit_id = quit_item.id().clone();
    let _ = tray_menu.append(&open_item);
    let _ = tray_menu.append(&quit_item);

    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_tooltip("AsrSleep")
        .with_icon(load_tray_icon())
        .build()
        .expect("Failed to create system tray icon");

    // Hide to tray on close button
    ui.window().on_close_requested(|| slint::CloseRequestResponse::HideWindow);

    // Save button handler
    let ui_weak = ui.as_weak();
    let cfg_for_save = shared_cfg.clone();
    let path_for_save = cfg_path.clone();
    ui.on_save_clicked(move || {
        if let Some(ui) = ui_weak.upgrade() {
            let hour = ui.get_schedule_hour().trim().parse::<u32>().unwrap_or(2).min(23);
            let minute = ui.get_schedule_minute().trim().parse::<u32>().unwrap_or(0).min(59);
            let port = ui.get_port().trim().parse::<u16>().unwrap_or(8765);
            let token = ui.get_token().trim().to_string();
            let enabled = ui.get_schedule_enabled();

            ui.set_schedule_hour(format!("{:02}", hour).into());
            ui.set_schedule_minute(format!("{:02}", minute).into());
            ui.set_port(port.to_string().into());

            let mut cfg = cfg_for_save.lock().unwrap();
            cfg.enabled = enabled;
            cfg.hour = hour;
            cfg.minute = minute;
            cfg.port = port;
            cfg.token = token;

            match cfg.save(&path_for_save) {
                Ok(_) => {
                    ui.set_status_kind(1);
                    ui.set_status_text("Настройки сохранены в config.json".into());
                }
                Err(_) => {
                    ui.set_status_kind(2);
                    ui.set_status_text("Ошибка сохранения config.json".into());
                }
            }
        }
    });

    // Poll tray events on main thread
    let ui_weak_tray = ui.as_weak();
    let tray_timer = slint::Timer::default();
    tray_timer.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == open_id {
                if let Some(ui) = ui_weak_tray.upgrade() {
                    let _ = ui.show();
                }
            } else if event.id == quit_id {
                let _ = slint::quit_event_loop();
            }
        }
        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = event
            {
                if let Some(ui) = ui_weak_tray.upgrade() {
                    let _ = ui.show();
                }
            }
        }
    });

    let _ = ui.run();
}
