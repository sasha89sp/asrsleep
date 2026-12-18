use crate::config::{Config, DEFAULT_PORT};
use slint::ComponentHandle;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

slint::include_modules!();

const TIMEOUT: Duration = Duration::from_secs(3);

/// POST /sleep с заголовком X-Token через std::net::TcpStream.
fn send_sleep_request(ip: &str, port: u16, token: &str, delay_minutes: i32) -> (String, bool) {
    let unreachable = ("ПК недоступен".to_string(), false);

    let ip = ip.trim();
    if ip.is_empty() {
        return ("Укажите IP-адрес ПК".to_string(), false);
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return unreachable,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, TIMEOUT) {
        Ok(s) => s,
        Err(_) => return unreachable,
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));

    let request = if delay_minutes > 0 {
        format!(
            "POST /sleep HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nX-Delay: {delay_minutes}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            token = token.trim()
        )
    } else {
        format!(
            "POST /sleep HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            token = token.trim()
        )
    };
    if stream.write_all(request.as_bytes()).is_err() {
        return unreachable;
    }

    let mut status_line = String::new();
    if BufReader::new(&stream).read_line(&mut status_line).is_err() {
        return unreachable;
    }
    if status_line.contains(" 200") {
        if delay_minutes > 0 {
            (format!("Таймер сна запущен на {} мин", delay_minutes), true)
        } else {
            ("Ноутбук уходит в сон".to_string(), true)
        }
    } else if status_line.contains(" 403") {
        ("Неверный токен".to_string(), false)
    } else {
        unreachable
    }
}

/// POST /lock с заголовком X-Token: мгновенная блокировка экрана ПК.
fn send_lock_request(ip: &str, port: u16, token: &str) -> (String, bool) {
    let unreachable = ("ПК недоступен".to_string(), false);

    let ip = ip.trim();
    if ip.is_empty() {
        return ("Укажите IP-адрес ПК".to_string(), false);
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return unreachable,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, TIMEOUT) {
        Ok(s) => s,
        Err(_) => return unreachable,
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));

    let request = format!(
        "POST /lock HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        token = token.trim()
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return unreachable;
    }

    let mut status_line = String::new();
    if BufReader::new(&stream).read_line(&mut status_line).is_err() {
        return unreachable;
    }
    if status_line.contains(" 200") {
        ("Экран ПК заблокирован 🔒".to_string(), true)
    } else if status_line.contains(" 403") {
        ("Неверный токен".to_string(), false)
    } else {
        unreachable
    }
}

/// POST /lock-config: отправка новых параметров автоблокировки на ПК.
fn send_lock_config_request(ip: &str, port: u16, token: &str, enabled: bool, minutes: u32) {
    let ip = ip.trim();
    if ip.is_empty() {
        return;
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) {
        Ok(s) => s,
        Err(_) => return,
    };
    let req = format!(
        "POST /lock-config HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nX-Lock-Enabled: {enabled}\r\nX-Lock-Minutes: {minutes}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        token = token.trim()
    );
    let _ = stream.write_all(req.as_bytes());
}

fn parse_port(text: &str) -> u16 {
    text.trim().parse::<u16>().ok().filter(|p| *p != 0).unwrap_or(DEFAULT_PORT)
}

fn send_test_request(ip: &str, port: u16, token: &str) -> (String, bool) {
    let unreachable = ("ПК недоступен".to_string(), false);

    let ip = ip.trim();
    if ip.is_empty() {
        return ("Укажите IP-адрес ПК".to_string(), false);
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return unreachable,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, TIMEOUT) {
        Ok(s) => s,
        Err(_) => return unreachable,
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));

    let request = format!(
        "GET /test HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nConnection: close\r\n\r\n",
        token = token.trim()
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return unreachable;
    }

    let mut status_line = String::new();
    let mut reader = BufReader::new(&stream);
    if reader.read_line(&mut status_line).is_err() {
        return unreachable;
    }
    if status_line.contains(" 403") {
        return ("Неверный токен".to_string(), false);
    }
    if !status_line.contains(" 200") {
        return unreachable;
    }

    // Также запросим /status, чтобы увидеть текущий таймер сна или блокировки на ПК
    let mut stream2 = match TcpStream::connect_timeout(&addr, TIMEOUT) {
        Ok(s) => s,
        Err(_) => return ("Связь и токен верны".to_string(), true),
    };
    let _ = stream2.set_read_timeout(Some(TIMEOUT));
    let _ = stream2.set_write_timeout(Some(TIMEOUT));
    let req_status = format!(
        "GET /status HTTP/1.1\r\nHost: {ip}:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream2.write_all(req_status.as_bytes()).is_ok() {
        let mut r2 = BufReader::new(&stream2);
        let mut s_line = String::new();
        if r2.read_line(&mut s_line).is_ok() && s_line.contains(" 200") {
            let mut body = String::new();
            let _ = r2.read_to_string(&mut body);
            if body.contains("PENDING:") {
                if let Some(secs_str) = body.strip_prefix("PENDING:") {
                    if let Ok(secs) = secs_str.trim().parse::<i32>() {
                        let m = secs / 60;
                        let s = secs % 60;
                        if m > 0 {
                            return (format!("Связь в норме. До сна: {} мин {} сек", m, s), true);
                        } else {
                            return (format!("Связь в норме. До сна: {} сек", s), true);
                        }
                    }
                }
            } else if body.contains("LOCK_IDLE:") {
                if let Some(rest) = body.strip_prefix("LOCK_IDLE:") {
                    let mut parts = rest.split(':');
                    if let Some(left_sec_str) = parts.next() {
                        if let Ok(left_sec) = left_sec_str.trim().parse::<u32>() {
                            let m = left_sec / 60;
                            let s = left_sec % 60;
                            return (
                                format!("Связь в норме. До блокировки: {} мин {} сек", m, s),
                                true,
                            );
                        }
                    }
                }
            }
        }
    }

    ("Связь и токен верны".to_string(), true)
}

fn discover_pc() -> Option<(String, u16)> {
    use std::net::UdpSocket;
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.set_broadcast(true).ok()?;
    socket.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    
    let broadcast_addr = SocketAddr::from(([255, 255, 255, 255], 8766));
    socket.send_to(b"ASRSLEEP_DISCOVER", &broadcast_addr).ok()?;

    let mut buf = [0u8; 1024];
    if let Ok((n, src)) = socket.recv_from(&mut buf) {
        let msg = String::from_utf8_lossy(&buf[..n]);
        if let Some(port_str) = msg.strip_prefix("ASRSLEEP_HERE:") {
            if let Ok(port) = port_str.trim().parse::<u16>() {
                return Some((src.ip().to_string(), port));
            }
        }
        return Some((src.ip().to_string(), DEFAULT_PORT));
    }
    None
}

fn check_pc_online(ip: &str, port: u16) -> bool {
    let ip = ip.trim();
    if ip.is_empty() {
        return false;
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return false,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(1500)) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(1500)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1500)));

    let request = format!(
        "GET /ping HTTP/1.1\r\nHost: {ip}:{port}\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }

    let mut status_line = String::new();
    if BufReader::new(&stream).read_line(&mut status_line).is_err() {
        return false;
    }
    status_line.contains(" 200")
}

#[unsafe(no_mangle)]
pub fn android_main(app: slint::android::AndroidApp) {
    let cfg_path = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("config.json");

    slint::android::init(app).expect("Failed to initialize Slint Android backend");

    let initial = Config::load_or_create(&cfg_path);

    let ui = AppWindow::new().expect("Failed to create Slint Android UI");
    ui.set_is_android(true);
    ui.set_target_ip(initial.ip.clone().into());
    ui.set_port(initial.port.to_string().into());
    ui.set_token(initial.token.into());
    ui.set_lock_enabled(initial.lock_enabled);
    ui.set_lock_idle_minutes(initial.lock_idle_minutes.to_string().into());

    let initial_ip = initial.ip.trim().to_string();
    let initial_port = initial.port;
    if initial_ip.is_empty() {
        ui.set_status_kind(0);
        ui.set_status_text("Укажите IP ПК или нажмите «Найти»".into());
    } else {
        ui.set_status_kind(0);
        ui.set_status_text("Проверка статуса ПК…".into());

        let ui_handle = ui.as_weak();
        thread::spawn(move || {
            let online = check_pc_online(&initial_ip, initial_port);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_handle.upgrade() {
                    if online {
                        ui.set_status_kind(1);
                        ui.set_status_text("Компьютер в сети 🟢".into());
                    } else {
                        ui.set_status_kind(0);
                        ui.set_status_text("Компьютер спит / не в сети ⚪".into());
                    }
                }
            });
        });
    }

    // Автосохранение при каждом изменении полей (с debounce, чтобы ввод не лагал)
    let save_timer = std::rc::Rc::new(slint::Timer::default());
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        let save_timer = save_timer.clone();
        ui.on_config_changed(move || {
            let ui_weak = ui_weak.clone();
            let path = path.clone();
            save_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(300), move || {
                if let Some(ui) = ui_weak.upgrade() {
                    let mut cfg = Config::load_or_create(&path);
                    cfg.ip = ui.get_target_ip().trim().to_string();
                    cfg.port = parse_port(&ui.get_port());
                    cfg.token = ui.get_token().trim().to_string();
                    let lock_enabled = ui.get_lock_enabled();
                    let lock_minutes = ui.get_lock_idle_minutes().trim().parse::<u32>().unwrap_or(50).max(1);
                    cfg.lock_enabled = lock_enabled;
                    cfg.lock_idle_minutes = lock_minutes;
                    let _ = cfg.save(&path);

                    let ip_c = cfg.ip.clone();
                    let port_c = cfg.port;
                    let token_c = cfg.token.clone();
                    thread::spawn(move || {
                        send_lock_config_request(&ip_c, port_c, &token_c, lock_enabled, lock_minutes);
                    });

                    ui.set_status_kind(0);
                    ui.set_status_text("Настройки сохранены".into());
                }
            });
        });
    }

    // «Заблокировать экран ПК»
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        ui.on_lock_clicked(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let ip = ui.get_target_ip().trim().to_string();
            let port = parse_port(&ui.get_port());
            let token = ui.get_token().trim().to_string();

            let mut cfg = Config::load_or_create(&path);
            cfg.ip = ip.clone();
            cfg.port = port;
            cfg.token = token.clone();
            let _ = cfg.save(&path);

            ui.set_status_kind(0);
            ui.set_status_text("Блокировка…".into());

            let ui_handle = ui.as_weak();
            thread::spawn(move || {
                let (text, ok) = send_lock_request(&ip, port, &token);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        ui.set_status_kind(if ok { 1 } else { 2 });
                        ui.set_status_text(text.into());
                    }
                });
            });
        });
    }

    // «Усыпить ПК»
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        ui.on_sleep_clicked(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let ip = ui.get_target_ip().trim().to_string();
            let port = parse_port(&ui.get_port());
            let token = ui.get_token().trim().to_string();

            let mut cfg = Config::load_or_create(&path);
            cfg.ip = ip.clone();
            cfg.port = port;
            cfg.token = token.clone();
            let _ = cfg.save(&path);

            ui.set_status_kind(0);
            ui.set_status_text("Отправка…".into());

            let ui_handle = ui.as_weak();
            thread::spawn(move || {
                let (text, ok) = send_sleep_request(&ip, port, &token, 0);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        ui.set_status_kind(if ok { 1 } else { 2 });
                        ui.set_status_text(text.into());
                    }
                });
            });
        });
    }

    // «Сон через X мин» (произвольное число минут)
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        ui.on_sleep_delay_custom_clicked(move |minutes_str| {
            let Some(ui) = ui_weak.upgrade() else { return };
            let minutes = minutes_str.trim().parse::<i32>().unwrap_or(30).max(1);
            let ip = ui.get_target_ip().trim().to_string();
            let port = parse_port(&ui.get_port());
            let token = ui.get_token().trim().to_string();

            let mut cfg = Config::load_or_create(&path);
            cfg.ip = ip.clone();
            cfg.port = port;
            cfg.token = token.clone();
            let _ = cfg.save(&path);

            ui.set_status_kind(0);
            ui.set_status_text(format!("Запуск таймера на {} мин…", minutes).into());

            let ui_handle = ui.as_weak();
            thread::spawn(move || {
                let (text, ok) = send_sleep_request(&ip, port, &token, minutes);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        ui.set_status_kind(if ok { 1 } else { 2 });
                        ui.set_status_text(text.into());
                    }
                });
            });
        });
    }

    // «Проверить связь»
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        ui.on_test_clicked(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            let ip = ui.get_target_ip().trim().to_string();
            let port = parse_port(&ui.get_port());
            let token = ui.get_token().trim().to_string();

            let mut cfg = Config::load_or_create(&path);
            cfg.ip = ip.clone();
            cfg.port = port;
            cfg.token = token.clone();
            let _ = cfg.save(&path);

            ui.set_status_kind(0);
            ui.set_status_text("Проверка связи…".into());

            let ui_handle = ui.as_weak();
            thread::spawn(move || {
                let (text, ok) = send_test_request(&ip, port, &token);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        ui.set_status_kind(if ok { 1 } else { 2 });
                        ui.set_status_text(text.into());
                    }
                });
            });
        });
    }

    // «Найти»: поиск ПК в локальной сети по UDP Broadcast
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        ui.on_discover_clicked(move || {
            let Some(ui) = ui_weak.upgrade() else { return };
            ui.set_status_kind(0);
            ui.set_status_text("Поиск ПК в сети…".into());

            let ui_handle = ui.as_weak();
            let path_clone = path.clone();
            thread::spawn(move || {
                let result = discover_pc();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        if let Some((ip, port)) = result {
                            ui.set_target_ip(ip.clone().into());
                            ui.set_port(port.to_string().into());
                            ui.set_status_kind(1);
                            ui.set_status_text(format!("ПК найден: {}", ip).into());

                            let mut cfg = Config::load_or_create(&path_clone);
                            cfg.ip = ip;
                            cfg.port = port;
                            let _ = cfg.save(&path_clone);
                        } else {
                            ui.set_status_kind(2);
                            ui.set_status_text("ПК не найден в сети".into());
                        }
                    }
                });
            });
        });
    }

    let _ = ui.run();
}
