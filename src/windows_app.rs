/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 */

use crate::config::{generate_token, Config, DEFAULT_PORT};
use chrono::{Local, Timelike};
use slint::ComponentHandle;
use std::cell::RefCell;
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

#[repr(C)]
#[allow(non_snake_case)]
struct LASTINPUTINFO {
    cbSize: u32,
    dwTime: u32,
}

#[link(name = "User32")]
unsafe extern "system" {
    fn MessageBeep(uType: u32) -> i32;
    fn LockWorkStation() -> i32;
    fn GetLastInputInfo(plii: *mut LASTINPUTINFO) -> i32;
}

#[link(name = "Kernel32")]
unsafe extern "system" {
    fn GetTickCount() -> u32;
}

/// Строго режим сна (не гибернация) с гарантированной блокировкой рабочего стола.
fn trigger_sleep() {
    unsafe {
        LockWorkStation();
        SetSuspendState(0, 0, 0);
    }
}

/// Мгновенная блокировка экрана (вызов экрана входа/PIN-кода).
fn trigger_lock() {
    unsafe {
        LockWorkStation();
    }
}

/// Получение времени бездействия пользователя (мышь и клавиатура) в секундах.
/// Если пользователь пошевелил мышкой или нажал клавишу, значение сбрасывается в 0.
fn get_idle_seconds() -> u32 {
    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii) != 0 {
            let tick = GetTickCount();
            tick.wrapping_sub(lii.dwTime) / 1000
        } else {
            0
        }
    }
}

/// Системный предупреждающий звуковой сигнал Windows (chime/beep)
fn play_warning_beep() {
    unsafe {
        MessageBeep(0x00000030); // MB_ICONEXCLAMATION
    }
}

pub struct AppState {
    pub config: Config,
    pub sleep_pending: bool,
    pub pending_seconds_left: i32,
    pub snooze_until: Option<chrono::DateTime<Local>>,
    pub cancelled_today_date: String,
}

fn lock(state: &Mutex<AppState>) -> MutexGuard<'_, AppState> {
    state.lock().unwrap_or_else(|e| e.into_inner())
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

fn format_tray_tooltip(st: &AppState) -> String {
    if st.sleep_pending {
        let mins = st.pending_seconds_left / 60;
        let secs = st.pending_seconds_left % 60;
        if mins > 0 {
            format!("AsrSleep (Сон через {} мин)", mins)
        } else {
            format!("AsrSleep (Сон через {} сек)", secs)
        }
    } else if st.config.lock_enabled && st.config.lock_idle_minutes > 0 {
        let idle_sec = get_idle_seconds();
        let threshold = st.config.lock_idle_minutes * 60;
        let left_mins = if idle_sec < threshold {
            (threshold - idle_sec + 59) / 60
        } else {
            0
        };
        format!("AsrSleep (Блокировка через {} мин бездействия)", left_mins)
    } else if !st.config.enabled {
        "AsrSleep (Расписание выключено)".to_string()
    } else {
        let now = Local::now();
        let target_h = st.config.hour;
        let target_m = st.config.minute;
        let mut diff_mins = (target_h as i32 * 60 + target_m as i32) - (now.hour() as i32 * 60 + now.minute() as i32);
        if diff_mins <= 0 {
            diff_mins += 24 * 60;
        }
        let h = diff_mins / 60;
        let m = diff_mins % 60;
        if h > 0 {
            format!("AsrSleep (Сон в {:02}:{:02}, через {} ч {} мин)", target_h, target_m, h, m)
        } else {
            format!("AsrSleep (Сон в {:02}:{:02}, через {} мин)", target_h, target_m, m)
        }
    }
}

// ---------------------------------------------------------------- планировщик (сон и блокировка)

fn start_scheduler(state: Arc<Mutex<AppState>>, ui_handle: slint::Weak<AppWindow>) {
    thread::spawn(move || {
        let mut last_checked_min = -1;
        let mut locked_due_to_idle = false;
        let mut warned_idle = false;

        loop {
            thread::sleep(Duration::from_secs(1));
            let now = Local::now();

            let mut st = lock(&state);

            // --- Проверка блокировки по бездействию (движение мыши / ввод сбрасывают отсчет) ---
            if st.config.lock_enabled && st.config.lock_idle_minutes > 0 {
                let idle_sec = get_idle_seconds();
                let threshold = st.config.lock_idle_minutes * 60;

                if idle_sec < threshold {
                    // Мышка пошевелилась или нажата клавиша — сбрасываем статус
                    locked_due_to_idle = false;
                    warned_idle = false;
                } else if !locked_due_to_idle {
                    // Время бездействия истекло — блокируем рабочий стол
                    locked_due_to_idle = true;
                    warned_idle = true;
                    trigger_lock();
                }

                // Предупреждающий короткий сигнал за 15 секунд до блокировки
                if threshold > 20 && idle_sec >= threshold.saturating_sub(15) && idle_sec < threshold && !warned_idle {
                    warned_idle = true;
                    play_warning_beep();
                }
            } else {
                locked_due_to_idle = false;
                warned_idle = false;
            }

            // --- Расписание сна ---
            if !st.config.enabled {
                continue;
            }

            let today = now.format("%Y-%m-%d").to_string();
            if st.cancelled_today_date == today {
                continue;
            }

            if let Some(snooze) = st.snooze_until {
                if now < snooze {
                    continue;
                } else {
                    st.snooze_until = None;
                }
            }

            if st.sleep_pending {
                st.pending_seconds_left -= 1;
                let secs = st.pending_seconds_left;
                let ui_w = ui_handle.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_w.upgrade() {
                        let text = if secs >= 60 {
                            format!("Компьютер уснет через {} мин...", (secs + 59) / 60)
                        } else {
                            format!("Компьютер уснет через {} сек...", secs)
                        };
                        ui.set_pending_text(text.into());
                    }
                });

                if st.pending_seconds_left <= 0 {
                    st.sleep_pending = false;
                    st.cancelled_today_date = today;
                    let ui_w = ui_handle.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_w.upgrade() {
                            ui.set_sleep_pending(false);
                        }
                    });
                    drop(st);
                    trigger_sleep();
                }
                continue;
            }

            if now.hour() == st.config.hour && now.minute() == st.config.minute {
                if last_checked_min != now.minute() as i32 {
                    last_checked_min = now.minute() as i32;
                    st.sleep_pending = true;
                    st.pending_seconds_left = 60;
                    play_warning_beep();

                    let ui_w = ui_handle.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_w.upgrade() {
                            ui.set_sleep_pending(true);
                            ui.set_pending_text("Компьютер уснет через 60 сек...".into());
                            let _ = ui.show();
                        }
                    });
                }
            } else {
                last_checked_min = -1;
            }
        }
    });
}

// ---------------------------------------------------------------- HTTP-сервер

fn handle_client(
    mut stream: TcpStream,
    state: Arc<Mutex<AppState>>,
    ui_handle: slint::Weak<AppWindow>,
) {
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

    if first_line.starts_with("GET /status") {
        let (pending, secs, lock_en, lock_mins) = {
            let st = lock(&state);
            (
                st.sleep_pending,
                st.pending_seconds_left,
                st.config.lock_enabled,
                st.config.lock_idle_minutes,
            )
        };
        let body = if pending {
            format!("PENDING:{}", secs)
        } else if lock_en && lock_mins > 0 {
            let idle_sec = get_idle_seconds();
            let threshold = lock_mins * 60;
            let left_sec = if idle_sec < threshold {
                threshold - idle_sec
            } else {
                0
            };
            format!("LOCK_IDLE:{}:{}", left_sec, lock_mins)
        } else {
            "IDLE".to_string()
        };
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(resp.as_bytes());
        return;
    }

    let expected_token = {
        let st = lock(&state);
        st.config.token.clone()
    };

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

    // Мгновенная блокировка экрана (POST /lock)
    if first_line.starts_with("POST /lock") {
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
            trigger_lock();
        } else {
            let _ = stream.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden",
            );
        }
        return;
    }

    // Настройка блокировки при бездействии (POST /lock-config)
    if first_line.starts_with("POST /lock-config") {
        let provided = req
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-token"))
            .map(|(_, v)| v.trim())
            .unwrap_or("");

        if !expected_token.is_empty() && provided == expected_token {
            let lock_enabled = req
                .lines()
                .skip(1)
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-lock-enabled"))
                .map(|(_, v)| v.trim() == "true")
                .unwrap_or(false);

            let lock_minutes = req
                .lines()
                .skip(1)
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-lock-minutes"))
                .and_then(|(_, v)| v.trim().parse::<u32>().ok())
                .unwrap_or(50);

            let cfg_p = config_path();
            {
                let mut st = lock(&state);
                st.config.lock_enabled = lock_enabled;
                st.config.lock_idle_minutes = lock_minutes;
                let _ = st.config.save(&cfg_p);
            }

            let ui_w = ui_handle.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_w.upgrade() {
                    ui.set_lock_enabled(lock_enabled);
                    ui.set_lock_idle_minutes(lock_minutes.to_string().into());
                }
            });

            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
        } else {
            let _ = stream.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nForbidden",
            );
        }
        return;
    }

    // Усыпление (POST /sleep)
    if first_line.starts_with("POST /sleep") {
        let provided = req
            .lines()
            .skip(1)
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-token"))
            .map(|(_, v)| v.trim())
            .unwrap_or("");

        if !expected_token.is_empty() && provided == expected_token {
            let delay_minutes = req
                .lines()
                .skip(1)
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("x-delay"))
                .and_then(|(_, v)| v.trim().parse::<i32>().ok())
                .unwrap_or(0);

            if delay_minutes > 0 {
                let mut st = lock(&state);
                st.sleep_pending = true;
                st.pending_seconds_left = delay_minutes * 60;
                let secs = st.pending_seconds_left;
                play_warning_beep();
                let ui_w = ui_handle.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_w.upgrade() {
                        ui.set_sleep_pending(true);
                        ui.set_pending_text(format!("Компьютер уснет через {} мин...", secs / 60).into());
                        let _ = ui.show();
                    }
                });
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
                return;
            }

            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK");
            let _ = stream.flush();
            drop(stream);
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

fn start_http_server(state: Arc<Mutex<AppState>>, ui_handle: slint::Weak<AppWindow>) {
    thread::spawn(move || loop {
        let port = {
            let st = lock(&state);
            st.config.port
        };
        let listener = match TcpListener::bind(("0.0.0.0", port)) {
            Ok(l) => l,
            Err(_) => {
                thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        configure_firewall(port);

        for stream in listener.incoming() {
            let st = lock(&state);
            if st.config.port != port {
                break;
            }
            drop(st);

            if let Ok(stream) = stream {
                let s = state.clone();
                let u = ui_handle.clone();
                thread::spawn(move || handle_client(stream, s, u));
            }
        }
    });
}

fn wake_listener(port: u16) {
    let _ = TcpStream::connect_timeout(
        &SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_millis(150),
    );
}

fn update_startup_shortcut(enable: bool) {
    let startup_dir = match std::env::var("APPDATA") {
        Ok(appdata) => PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup"),
        Err(_) => return,
    };
    let shortcut_path = startup_dir.join("AsrSleep.lnk");

    if !enable {
        let _ = std::fs::remove_file(&shortcut_path);
        return;
    }

    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let exe_str = exe_path.to_string_lossy();
    let lnk_str = shortcut_path.to_string_lossy();

    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{}'); \
         $s.TargetPath = '{}'; \
         $s.Arguments = '--tray'; \
         $s.WorkingDirectory = '{}'; \
         $s.WindowStyle = 7; \
         $s.Save()",
        lnk_str.replace('\'', "''"),
        exe_str.replace('\'', "''"),
        exe_path.parent().map(|p| p.to_string_lossy().replace('\'', "''")).unwrap_or_default()
    );

    let mut cmd = std::process::Command::new("powershell");
    cmd.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let _ = cmd.output();
}

fn configure_firewall(port: u16) {
    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(_) => return,
    };
    let exe_str = exe_path.to_string_lossy();
    let cmd_str = format!(
        "netsh advfirewall firewall show rule name=\"AsrSleep\" >nul 2>&1 || \
         (netsh advfirewall firewall add rule name=\"AsrSleep\" dir=in action=allow program=\"{}\" enable=yes profile=private,domain >nul 2>&1 & \
          netsh advfirewall firewall add rule name=\"AsrSleep Port\" dir=in action=allow protocol=TCP localport={} enable=yes profile=private,domain >nul 2>&1 & \
          netsh advfirewall firewall add rule name=\"AsrSleep UDP\" dir=in action=allow protocol=UDP localport=8766 enable=yes profile=private,domain >nul 2>&1)",
        exe_str, port
    );
    let mut cmd = std::process::Command::new("cmd");
    cmd.args(["/C", &cmd_str]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let _ = cmd.output();
}

fn start_discovery_server(state: Arc<Mutex<AppState>>) {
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
                    let port = {
                        let st = lock(&state);
                        st.config.port
                    };
                    let response = format!("ASRSLEEP_HERE:{}", port);
                    let _ = socket.send_to(response.as_bytes(), src);
                }
            }
        }
    });
}

// ---------------------------------------------------------------- приложение

pub fn run() {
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
    update_startup_shortcut(initial.autostart);

    let state = Arc::new(Mutex::new(AppState {
        config: initial.clone(),
        sleep_pending: false,
        pending_seconds_left: 60,
        snooze_until: None,
        cancelled_today_date: String::new(),
    }));

    let ui = AppWindow::new().expect("Failed to create Slint window");
    ui.set_is_android(false);
    ui.set_schedule_enabled(initial.enabled);
    ui.set_autostart_enabled(initial.autostart);
    ui.set_schedule_hour(format!("{:02}", initial.hour).into());
    ui.set_schedule_minute(format!("{:02}", initial.minute).into());
    ui.set_lock_enabled(initial.lock_enabled);
    ui.set_lock_idle_minutes(initial.lock_idle_minutes.to_string().into());
    ui.set_local_ip(detect_local_ip().into());
    ui.set_port(initial.port.to_string().into());
    ui.set_token(initial.token.clone().into());

    // Восстановление позиции и размера окна при перезапуске
    if let (Some(x), Some(y)) = (initial.window_x, initial.window_y) {
        ui.window().set_position(slint::PhysicalPosition::new(x, y));
    }
    if let (Some(w), Some(h)) = (initial.window_width, initial.window_height) {
        ui.window().set_size(slint::PhysicalSize::new(w, h));
    }

    start_scheduler(state.clone(), ui.as_weak());
    start_http_server(state.clone(), ui.as_weak());
    start_discovery_server(state.clone());

    // Сохранение положения окна при сворачивании / закрытии
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        let path = cfg_path.clone();
        ui.window().on_close_requested(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let pos = ui.window().position();
                let size = ui.window().size();
                let mut st = lock(&state);
                st.config.window_x = Some(pos.x);
                st.config.window_y = Some(pos.y);
                st.config.window_width = Some(size.width);
                st.config.window_height = Some(size.height);
                let _ = st.config.save(&path);
            }
            slint::CloseRequestResponse::HideWindow
        });
    }

    // Кнопка мгновенной блокировки экрана
    ui.on_lock_clicked(|| {
        trigger_lock();
    });

    // Кнопка «Отложить на 30 мин»
    {
        let state = state.clone();
        let ui_weak = ui.as_weak();
        ui.on_snooze_clicked(move || {
            let mut st = lock(&state);
            st.sleep_pending = false;
            st.snooze_until = Some(Local::now() + chrono::Duration::minutes(30));
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_sleep_pending(false);
                ui.set_status_kind(1);
                ui.set_status_text("Сон отложен на 30 минут".into());
            }
        });
    }

    // Кнопка «Отменить»
    {
        let state = state.clone();
        let ui_weak = ui.as_weak();
        ui.on_cancel_sleep_clicked(move || {
            let mut st = lock(&state);
            st.sleep_pending = false;
            st.cancelled_today_date = Local::now().format("%Y-%m-%d").to_string();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_sleep_pending(false);
                ui.set_status_kind(1);
                ui.set_status_text("Сон на сегодня отменен".into());
            }
        });
    }

    // Запуск отложенного сна на произвольное число минут
    {
        let state = state.clone();
        let ui_weak = ui.as_weak();
        ui.on_sleep_delay_custom_clicked(move |minutes_str| {
            let minutes = minutes_str.trim().parse::<i32>().unwrap_or(30).max(1);
            let mut st = lock(&state);
            st.sleep_pending = true;
            st.pending_seconds_left = minutes * 60;
            let secs = st.pending_seconds_left;
            play_warning_beep();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_sleep_pending(true);
                ui.set_pending_text(format!("Компьютер уснет через {} мин...", secs / 60).into());
                ui.set_status_kind(1);
                ui.set_status_text(format!("Таймер сна запущен на {} мин", minutes).into());
                let _ = ui.show();
            }
        });
    }

    // Автосохранение при любых изменениях (с debounce, чтобы ввод цифр не тормозил)
    let save_timer = Rc::new(slint::Timer::default());
    let status_timer = Rc::new(slint::Timer::default());
    {
        let ui_weak = ui.as_weak();
        let state = state.clone();
        let path = cfg_path.clone();
        let save_timer = save_timer.clone();
        let status_timer = status_timer.clone();
        ui.on_config_changed(move || {
            let ui_weak = ui_weak.clone();
            let state = state.clone();
            let path = path.clone();
            let status_timer = status_timer.clone();

            save_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(300), move || {
                let Some(ui) = ui_weak.upgrade() else { return };

                let hour = ui.get_schedule_hour().trim().parse::<u32>().unwrap_or(2).min(23);
                let minute = ui.get_schedule_minute().trim().parse::<u32>().unwrap_or(0).min(59);
                let lock_idle_minutes = ui.get_lock_idle_minutes().trim().parse::<u32>().unwrap_or(50).max(1);
                let lock_enabled = ui.get_lock_enabled();
                let mut port = ui.get_port().trim().parse::<u16>().unwrap_or(DEFAULT_PORT);
                if port < 1024 {
                    port = DEFAULT_PORT;
                }
                let mut token = ui.get_token().trim().to_string();
                if token.is_empty() {
                    token = generate_token();
                }
                let autostart = ui.get_autostart_enabled();
                let enabled = ui.get_schedule_enabled();

                let (old_port, old_autostart, save_result) = {
                    let mut st = lock(&state);
                    let old_port = st.config.port;
                    let old_autostart = st.config.autostart;
                    st.config.enabled = enabled;
                    st.config.autostart = autostart;
                    st.config.hour = hour;
                    st.config.minute = minute;
                    st.config.lock_enabled = lock_enabled;
                    st.config.lock_idle_minutes = lock_idle_minutes;
                    st.config.port = port;
                    st.config.token = token;
                    (old_port, old_autostart, st.config.save(&path))
                };

                // Запускаем обновление ярлыка только если реально изменилась галочка автозапуска,
                // и строго в фоновом потоке, чтобы PowerShell не блокировал UI
                if old_autostart != autostart {
                    thread::spawn(move || {
                        update_startup_shortcut(autostart);
                    });
                }

                if old_port != port {
                    wake_listener(old_port);
                }

                match save_result {
                    Ok(_) => {
                        ui.set_status_kind(1);
                        ui.set_status_text("Настройки сохранены".into());
                    }
                    Err(_) => {
                        ui.set_status_kind(2);
                        ui.set_status_text("Не удалось записать config.json".into());
                    }
                }
                let ui_weak2 = ui_weak.clone();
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
        });
    }

    // Трей-меню
    let tray_menu = Menu::new();
    let open_item = MenuItem::new("Открыть", true, None);
    let lock_screen_item = MenuItem::new("Заблокировать экран", true, None);
    let sleep_now_item = MenuItem::new("Усыпить сейчас", true, None);
    let quit_item = MenuItem::new("Выход", true, None);
    let open_id = open_item.id().clone();
    let lock_screen_id = lock_screen_item.id().clone();
    let sleep_now_id = sleep_now_item.id().clone();
    let quit_id = quit_item.id().clone();
    let _ = tray_menu.append(&open_item);
    let _ = tray_menu.append(&lock_screen_item);
    let _ = tray_menu.append(&sleep_now_item);
    let _ = tray_menu.append(&quit_item);

    let tray_icon = Rc::new(RefCell::new(
        TrayIconBuilder::new()
            .with_menu(Box::new(tray_menu))
            .with_menu_on_left_click(false)
            .with_tooltip("AsrSleep")
            .with_icon(load_tray_icon())
            .build()
            .expect("Failed to create system tray icon"),
    ));

    // Обновление тултипа в трее каждую секунду
    let tray_timer = Rc::new(slint::Timer::default());
    {
        let state = state.clone();
        let tray_ref = tray_icon.clone();
        tray_timer.start(slint::TimerMode::Repeated, Duration::from_secs(1), move || {
            let st = lock(&state);
            let tooltip_text = format_tray_tooltip(&st);
            let _ = tray_ref.borrow().set_tooltip(Some(tooltip_text));
        });
    }

    let weak_menu = Mutex::new(ui.as_weak());
    let state_menu = state.clone();
    let path_menu = cfg_path.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id == open_id {
            let weak = weak_menu.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let _ = ui.show();
                }
            });
        } else if event.id == lock_screen_id {
            trigger_lock();
        } else if event.id == sleep_now_id {
            trigger_sleep();
        } else if event.id == quit_id {
            // Сохраняем позицию окна перед выходом
            let weak = weak_menu.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let state = state_menu.clone();
            let path = path_menu.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let pos = ui.window().position();
                    let size = ui.window().size();
                    let mut st = lock(&state);
                    st.config.window_x = Some(pos.x);
                    st.config.window_y = Some(pos.y);
                    st.config.window_width = Some(size.width);
                    st.config.window_height = Some(size.height);
                    let _ = st.config.save(&path);
                }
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

    if !std::env::args().any(|a| a == "--tray") {
        let _ = ui.show();
    }
    let _ = slint::run_event_loop_until_quit();
}
