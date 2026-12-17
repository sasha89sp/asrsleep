use crate::config::{generate_token, Config, DEFAULT_PORT};
use chrono::{Local, Timelike};
use slint::ComponentHandle;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

slint::include_modules!();

#[link(name = "PowrProf")]
unsafe extern "system" {
    fn SetSuspendState(hibernate: u8, force_critical: u8, disable_wake_event: u8) -> u8;
}

/// Строго режим сна (не гибернация).
fn trigger_sleep() {
    unsafe {
        SetSuspendState(0, 0, 0);
    }
}

fn lock(cfg: &Mutex<Config>) -> MutexGuard<'_, Config> {
    cfg.lock().unwrap_or_else(|e| e.into_inner())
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
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("Failed to decode assets/icon.png")
        .resize(32, 32, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).expect("Failed to create tray icon")
}

// ---------------------------------------------------------------- расписание

fn start_scheduler(cfg: Arc<Mutex<Config>>) {
    thread::spawn(move || {
        let mut last_triggered_date = String::new();
        loop {
            thread::sleep(Duration::from_secs(15));
            let (enabled, hour, minute) = {
                let c = lock(&cfg);
                (c.enabled, c.hour, c.minute)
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

// ---------------------------------------------------------------- HTTP-сервер

fn handle_client(mut stream: TcpStream, expected_token: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 2048];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let first_line = req.lines().next().unwrap_or("");

    if first_line.starts_with("GET /ping") {
        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
        return;
    }

    if first_line.starts_with("GET /test") || first_line.starts_with("POST /test") {
        let provided = req
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-token"))
            .map(|(_, v)| v.trim())
            .unwrap_or("");

        if !expected_token.is_empty() && provided == expected_token {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
        } else {
            let _ = stream.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden",
            );
        }
        return;
    }

    if first_line.starts_with("POST /sleep") {
        let provided = req
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-token"))
            .map(|(_, v)| v.trim())
            .unwrap_or("");

        if !expected_token.is_empty() && provided == expected_token {
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
            let _ = stream.flush();
            drop(stream);
            // Дать телефону время получить ответ до обрыва Wi-Fi.
            thread::sleep(Duration::from_millis(400));
            trigger_sleep();
        } else {
            let _ = stream.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden",
            );
        }
        return;
    }

    let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
}

/// Блокирующий accept (0% CPU в простое). При смене порта Save «будит» старый
/// сокет локальным подключением, и сервер перепривязывается к новому порту.
fn start_http_server(cfg: Arc<Mutex<Config>>) {
    thread::spawn(move || loop {
        let port = lock(&cfg).port;
        let listener = match TcpListener::bind(("0.0.0.0", port)) {
            Ok(l) => l,
            Err(_) => {
                // Порт занят — повторить попытку (порт могут сменить кнопкой «Сохранить»).
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        for incoming in listener.incoming() {
            let (current_port, token) = {
                let c = lock(&cfg);
                (c.port, c.token.clone())
            };
            if current_port != port {
                break;
            }
            match incoming {
                Ok(stream) => {
                    thread::spawn(move || handle_client(stream, &token));
                }
                Err(_) => thread::sleep(Duration::from_millis(200)),
            }
        }
    });
}

fn wake_listener(port: u16) {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let _ = TcpStream::connect_timeout(&addr, Duration::from_millis(300));
}

fn update_common_startup(enable: bool) {
    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let program_data = std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".to_string());
    let startup_dir = std::path::Path::new(&program_data)
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join("Startup");
    
    let shortcut_path = startup_dir.join("AsrSleep.lnk");

    if enable {
        let _ = std::fs::create_dir_all(&startup_dir);
        let ps_script = format!(
            "$ws = New-Object -ComObject WScript.Shell; $sc = $ws.CreateShortcut('{}'); $sc.TargetPath = '{}'; $sc.Arguments = '--tray'; $sc.Save()",
            shortcut_path.display(),
            exe_path.display()
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_script])
            .output();
    } else {
        if shortcut_path.exists() {
            let _ = std::fs::remove_file(&shortcut_path);
        }
    }
}

fn start_discovery_server(cfg: Arc<Mutex<Config>>) {
    thread::spawn(move || {
        let socket = match UdpSocket::bind(("0.0.0.0", 8766)) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut buf = [0u8; 1024];
        loop {
            if let Ok((n, src)) = socket.recv_from(&mut buf) {
                let msg = String::from_utf8_lossy(&buf[..n]);
                if msg.trim() == "ASRSLEEP_DISCOVER" {
                    let port = lock(&cfg).port;
                    let response = format!("ASRSLEEP_HERE:{}", port);
                    let _ = socket.send_to(response.as_bytes(), src);
                }
            }
        }
    });
}

// ---------------------------------------------------------------- приложение

pub fn run() {
    // Защита от запуска второй копии (удержание локального TCP-порта)
    let _single_instance = match TcpListener::bind(("127.0.0.1", 48291)) {
        Ok(l) => l,
        Err(_) => return,
    };

    let cfg_path = config_path();
    let mut initial = Config::load_or_create(&cfg_path);
    if initial.token.trim().is_empty() {
        initial.token = generate_token();
        let _ = initial.save(&cfg_path);
    }
    if initial.port < 1024 {
        initial.port = DEFAULT_PORT;
    }
    let shared = Arc::new(Mutex::new(initial.clone()));

    start_scheduler(shared.clone());
    start_http_server(shared.clone());
    start_discovery_server(shared.clone());

    let ui = AppWindow::new().expect("Failed to create Slint window");
    ui.set_is_android(false);
    ui.set_schedule_enabled(initial.enabled);
    ui.set_autostart_enabled(initial.autostart);
    ui.set_schedule_hour(format!("{:02}", initial.hour).into());
    ui.set_schedule_minute(format!("{:02}", initial.minute).into());
    ui.set_local_ip(detect_local_ip().into());
    ui.set_port(initial.port.to_string().into());
    ui.set_token(initial.token.clone().into());

    // Крестик — сворачивание в трей (таймер и сервер продолжают работать).
    ui.window()
        .on_close_requested(|| slint::CloseRequestResponse::HideWindow);

    // Кнопка «Сохранить»: пишет config.json и сразу применяет настройки.
    let status_timer = Rc::new(slint::Timer::default());
    {
        let ui_weak = ui.as_weak();
        let shared = shared.clone();
        let path = cfg_path.clone();
        let status_timer = status_timer.clone();
        ui.on_save_clicked(move || {
            let Some(ui) = ui_weak.upgrade() else { return };

            let hour = ui.get_schedule_hour().trim().parse::<u32>().unwrap_or(2).min(23);
            let minute = ui.get_schedule_minute().trim().parse::<u32>().unwrap_or(0).min(59);
            let mut port = ui.get_port().trim().parse::<u16>().unwrap_or(DEFAULT_PORT);
            if port < 1024 {
                port = DEFAULT_PORT;
            }
            let mut token = ui.get_token().trim().to_string();
            if token.is_empty() {
                token = generate_token();
            }

            ui.set_schedule_hour(format!("{:02}", hour).into());
            ui.set_schedule_minute(format!("{:02}", minute).into());
            ui.set_port(port.to_string().into());
            ui.set_token(token.clone().into());

            let (old_port, autostart, save_result) = {
                let mut c = lock(&shared);
                let old_port = c.port;
                c.enabled = ui.get_schedule_enabled();
                let autostart = ui.get_autostart_enabled();
                c.autostart = autostart;
                c.hour = hour;
                c.minute = minute;
                c.port = port;
                c.token = token;
                (old_port, autostart, c.save(&path))
            };
            update_common_startup(autostart);
            if old_port != port {
                wake_listener(old_port);
            }

            match save_result {
                Ok(_) => {
                    ui.set_status_kind(1);
                    ui.set_status_text("Сохранено в config.json".into());
                }
                Err(_) => {
                    ui.set_status_kind(2);
                    ui.set_status_text("Не удалось записать config.json".into());
                }
            }
            let ui_weak2 = ui.as_weak();
            status_timer.start(
                slint::TimerMode::SingleShot,
                Duration::from_secs(3),
                move || {
                    if let Some(ui) = ui_weak2.upgrade() {
                        ui.set_status_text("".into());
                    }
                },
            );
        });
    }

    // Системный трей: «Открыть» / «Выход». События приходят без опроса.
    let tray_menu = Menu::new();
    let open_item = MenuItem::new("Открыть", true, None);
    let quit_item = MenuItem::new("Выход", true, None);
    let open_id = open_item.id().clone();
    let quit_id = quit_item.id().clone();
    let _ = tray_menu.append(&open_item);
    let _ = tray_menu.append(&quit_item);

    let _tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_menu_on_left_click(false)
        .with_tooltip("AsrSleep")
        .with_icon(load_tray_icon())
        .build()
        .expect("Failed to create system tray icon");

    let weak_menu = Mutex::new(ui.as_weak());
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id == open_id {
            let weak = weak_menu.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                }
            });
        } else if event.id == quit_id {
            let _ = slint::invoke_from_event_loop(|| {
                let _ = slint::quit_event_loop();
            });
        }
    }));

    let weak_click = Mutex::new(ui.as_weak());
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let weak = weak_click.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                }
            });
        }
    }));

    // Запуск с ключом --tray (например, из автозагрузки) стартует сразу в трее.
    if !std::env::args().any(|a| a == "--tray") {
        let _ = ui.show();
    }
    // Не завершается при скрытии окна — только по «Выход».
    let _ = slint::run_event_loop_until_quit();
}
