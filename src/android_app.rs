use crate::config::Config;
use slint::ComponentHandle;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

slint::include_modules!();

fn send_sleep_request(ip: &str, port: u16, token: &str) -> (&'static str, i32) {
    let addr_str = format!("{}:{}", ip.trim(), port);
    let sock_addr: SocketAddr = match addr_str.to_socket_addrs().ok().and_then(|mut it| it.next()) {
        Some(a) => a,
        None => return ("ПК недоступен", 2),
    };

    let mut stream = match TcpStream::connect_timeout(&sock_addr, Duration::from_secs(3)) {
        Ok(s) => s,
        Err(_) => return ("ПК недоступен", 2),
    };

    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));

    let request = format!(
        "POST /sleep HTTP/1.1
Host: {}:{}
X-Token: {}
Content-Length: 0
Connection: close

",
        ip.trim(),
        port,
        token.trim()
    );

    if stream.write_all(request.as_bytes()).is_err() {
        return ("ПК недоступен", 2);
    }
    let _ = stream.flush();

    let mut buf = [0u8; 512];
    match stream.read(&mut buf) {
        Ok(n) if n > 0 => {
            let resp = String::from_utf8_lossy(&buf[..n]);
            let status_line = resp.lines().next().unwrap_or("");
            if status_line.contains("200") {
                ("Ноутбук уходит в сон", 1)
            } else if status_line.contains("403") {
                ("Неверный токен", 2)
            } else {
                ("ПК недоступен", 2)
            }
        }
        _ => ("ПК недоступен", 2),
    }
}

#[no_mangle]
pub fn android_main(app: slint::android::AndroidApp) {
    let data_dir = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("."));
    let cfg_path = data_dir.join("config.json");

    slint::android::init(app).expect("Failed to initialize Slint Android backend");

    let initial_cfg = Config::load_or_create(&cfg_path);

    let ui = AppWindow::new().expect("Failed to create Slint Android UI");
    ui.set_is_android(true);
    ui.set_target_ip(initial_cfg.ip.into());
    ui.set_port(initial_cfg.port.to_string().into());
    ui.set_token(initial_cfg.token.into());

    let ui_weak_cfg = ui.as_weak();
    let cfg_path_save = cfg_path.clone();
    ui.on_config_changed(move || {
        if let Some(ui) = ui_weak_cfg.upgrade() {
            let mut cfg = Config::load_or_create(&cfg_path_save);
            cfg.ip = ui.get_target_ip().trim().to_string();
            cfg.port = ui.get_port().trim().parse::<u16>().unwrap_or(8765);
            cfg.token = ui.get_token().trim().to_string();
            let _ = cfg.save(&cfg_path_save);
        }
    });

    let ui_weak_sleep = ui.as_weak();
    let cfg_path_sleep = cfg_path.clone();
    ui.on_sleep_clicked(move || {
        if let Some(ui) = ui_weak_sleep.upgrade() {
            let ip = ui.get_target_ip().trim().to_string();
            let port = ui.get_port().trim().parse::<u16>().unwrap_or(8765);
            let token = ui.get_token().trim().to_string();

            let mut cfg = Config::load_or_create(&cfg_path_sleep);
            cfg.ip = ip.clone();
            cfg.port = port;
            cfg.token = token.clone();
            let _ = cfg.save(&cfg_path_sleep);

            ui.set_status_kind(0);
            ui.set_status_text("Отправка команды...".into());

            let ui_handle = ui.as_weak();
            thread::spawn(move || {
                let (status, kind) = send_sleep_request(&ip, port, &token);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_handle.upgrade() {
                        ui.set_status_kind(kind);
                        ui.set_status_text(status.into());
                    }
                });
            });
        }
    });

    let _ = ui.run();
}
