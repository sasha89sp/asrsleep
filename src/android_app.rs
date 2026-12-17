use crate::config::{Config, DEFAULT_PORT};
use slint::ComponentHandle;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

slint::include_modules!();

const TIMEOUT: Duration = Duration::from_secs(3);

/// POST /sleep с заголовком X-Token через std::net::TcpStream (без reqwest/OpenSSL).
/// Возвращает (текст статуса, успех).
fn send_sleep_request(ip: &str, port: u16, token: &str) -> (&'static str, bool) {
    const UNREACHABLE: (&str, bool) = ("ПК недоступен", false);

    let ip = ip.trim();
    if ip.is_empty() {
        return ("Укажите IP-адрес ПК", false);
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return UNREACHABLE,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, TIMEOUT) {
        Ok(s) => s,
        Err(_) => return UNREACHABLE,
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));

    let request = format!(
        "POST /sleep HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        token = token.trim()
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return UNREACHABLE;
    }

    let mut status_line = String::new();
    if BufReader::new(&stream).read_line(&mut status_line).is_err() {
        return UNREACHABLE;
    }
    if status_line.contains(" 200") {
        ("Ноутбук уходит в сон", true)
    } else if status_line.contains(" 403") {
        ("Неверный токен", false)
    } else {
        UNREACHABLE
    }
}

fn parse_port(text: &str) -> u16 {
    text.trim().parse::<u16>().ok().filter(|p| *p != 0).unwrap_or(DEFAULT_PORT)
}

fn send_test_request(ip: &str, port: u16, token: &str) -> (&'static str, bool) {
    const UNREACHABLE: (&str, bool) = ("ПК недоступен", false);

    let ip = ip.trim();
    if ip.is_empty() {
        return ("Укажите IP-адрес ПК", false);
    }
    let addr: SocketAddr = match (ip, port).to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return UNREACHABLE,
    };
    let mut stream = match TcpStream::connect_timeout(&addr, TIMEOUT) {
        Ok(s) => s,
        Err(_) => return UNREACHABLE,
    };
    let _ = stream.set_read_timeout(Some(TIMEOUT));
    let _ = stream.set_write_timeout(Some(TIMEOUT));

    let request = format!(
        "GET /test HTTP/1.1\r\nHost: {ip}:{port}\r\nX-Token: {token}\r\nConnection: close\r\n\r\n",
        token = token.trim()
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return UNREACHABLE;
    }

    let mut status_line = String::new();
    if BufReader::new(&stream).read_line(&mut status_line).is_err() {
        return UNREACHABLE;
    }
    if status_line.contains(" 200") {
        ("Связь и токен верны", true)
    } else if status_line.contains(" 403") {
        ("Неверный токен", false)
    } else {
        UNREACHABLE
    }
}

#[unsafe(no_mangle)]
pub fn android_main(app: slint::android::AndroidApp) {
    // Тот же каталог, что context.filesDir в Kotlin: приложение и виджет делят config.json.
    let cfg_path = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("config.json");

    slint::android::init(app).expect("Failed to initialize Slint Android backend");

    let initial = Config::load_or_create(&cfg_path);

    let ui = AppWindow::new().expect("Failed to create Slint Android UI");
    ui.set_is_android(true);
    ui.set_target_ip(initial.ip.into());
    ui.set_port(initial.port.to_string().into());
    ui.set_token(initial.token.into());
    ui.set_status_text("Готово".into());

    // Автосохранение при каждом изменении полей.
    {
        let ui_weak = ui.as_weak();
        let path = cfg_path.clone();
        ui.on_config_changed(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut cfg = Config::load_or_create(&path);
                cfg.ip = ui.get_target_ip().trim().to_string();
                cfg.port = parse_port(&ui.get_port());
                cfg.token = ui.get_token().trim().to_string();
                let _ = cfg.save(&path);
            }
        });
    }

    // «Усыпить ПК»: запрос в фоновом потоке, результат — в строку статуса.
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
                let (text, ok) = send_sleep_request(&ip, port, &token);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        ui.set_status_kind(if ok { 1 } else { 2 });
                        ui.set_status_text(text.into());
                    }
                });
            });
        });
    }

    // «Проверить связь»: тестовый запрос без усыпления ПК.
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

    let _ = ui.run();
}
