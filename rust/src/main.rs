#![windows_subsystem = "windows"]
// Wake-on-LAN (Rust) — будим компьютеры по сети, список устройств, проверка доступности.
// Веб-интерфейс: http://localhost:5019
// Закрыли вкладку — процесс сам завершается через ~15 секунд (heartbeat).
// Только стандартная библиотека.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

const PORT: u16 = 5019;
static LAST_BEAT: AtomicU64 = AtomicU64::new(0);

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
fn touch() { LAST_BEAT.store(now_secs(), Ordering::SeqCst); }

#[derive(Clone)]
struct Device { name: String, mac: String }

fn wol_file() -> std::path::PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    exe_dir.join("wol_devices.json")
}

fn load_devices() -> Vec<Device> {
    let data = match std::fs::read_to_string(wol_file()) { Ok(d) => d, Err(_) => return Vec::new() };
    // простейший парсер массива {"name":"...","mac":"..."}
    let mut out = Vec::new();
    let mut rest = data.as_str();
    while let Some(p) = rest.find("\"name\":\"") {
        rest = &rest[p + 8..];
        let name = match rest.find('"') { Some(e) => &rest[..e], None => break };
        let mp = match rest.find("\"mac\":\"") { Some(p) => p, None => break };
        rest = &rest[mp + 7..];
        let mac = match rest.find('"') { Some(e) => &rest[..e], None => break };
        out.push(Device { name: name.to_string(), mac: mac.to_string() });
        rest = &rest[mac.len()..];
    }
    out
}

fn save_devices(devs: &[Device]) {
    let items: Vec<String> = devs.iter()
        .map(|d| format!("  {{\"name\": \"{}\", \"mac\": \"{}\"}}", esc(&d.name), esc(&d.mac)))
        .collect();
    let _ = std::fs::write(wol_file(), format!("[\n{}\n]\n", items.join(",\n")));
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn valid_mac(mac: &str) -> bool {
    let clean: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    clean.len() == 12
}

fn normalize_mac(mac: &str) -> String {
    let clean: String = mac.to_uppercase().chars().filter(|c| c.is_ascii_hexdigit()).collect();
    clean.as_bytes().chunks(2)
        .map(|c| std::str::from_utf8(c).unwrap_or(""))
        .collect::<Vec<_>>().join(":")
}

fn wake(mac: &str) -> usize {
    let clean: String = mac.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut packet = vec![0xFFu8; 6];
    for i in 0..16 {
        for j in 0..6 {
            let byte = u8::from_str_radix(&clean[j * 2..j * 2 + 2], 16).unwrap_or(0);
            let _ = i;
            packet.push(byte);
        }
    }
    let sock = match UdpSocket::bind("0.0.0.0:0") { Ok(s) => s, Err(_) => return 0 };
    let _ = sock.set_broadcast(true);
    sock.send_to(&packet, "255.255.255.255:9").unwrap_or(0)
}

fn decode_cp866(bytes: &[u8]) -> String {
    let mut out = String::new();
    for &b in bytes {
        let c = match b {
            0x00..=0x7F => b as char,
            0x80..=0xAF => char::from_u32(0x0410 + (b as u32 - 0x80)).unwrap_or('?'),
            0xE0..=0xEF => char::from_u32(0x0440 + (b as u32 - 0xE0)).unwrap_or('?'),
            0xF0 => 'Ё', 0xF1 => 'ё',
            0xB0..=0xDF => '░',
            _ => '?',
        };
        out.push(c);
    }
    out
}

fn run_hidden(program: &str, args: &[&str]) -> String {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    match cmd.output() {
        Ok(o) => decode_cp866(&[o.stdout, o.stderr].concat()),
        Err(_) => String::new(),
    }
}

fn ip_for_mac(mac: &str) -> Option<String> {
    let clean = normalize_mac(mac).replace(':', "");
    let out = run_hidden("arp", &["-a"]);
    for line in out.lines() {
        let lmac = {
            let b = line.as_bytes();
            let mut found = None;
            for i in 0..b.len().saturating_sub(16) {
                let seg = &line[i..i + 17];
                let parts: Vec<&str> = seg.split('-').collect();
                if parts.len() == 6 && parts.iter().all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit())) {
                    found = Some(seg.to_uppercase().replace('-', ""));
                    break;
                }
            }
            found
        };
        if let Some(lm) = lmac {
            if lm == clean {
                // IP — первый токен строки
                if let Some(tok) = line.split_whitespace().next() {
                    if tok.parse::<std::net::Ipv4Addr>().is_ok() {
                        return Some(tok.to_string());
                    }
                }
            }
        }
    }
    None
}

fn ping_ms(ip: &str) -> Option<u32> {
    let out = run_hidden("ping", &["-n", "1", "-w", "400", ip]);
    let lower = out.to_lowercase();
    for marker in ["время", "time"] {
        if let Some(pos) = lower.find(marker) {
            let rest = &lower[pos..];
            let digits: String = rest.chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                return digits.parse().ok().map(|v: u32| v.max(1));
            }
        }
    }
    None
}

fn devices_json() -> String {
    let devs: Vec<String> = load_devices().iter()
        .map(|d| format!("{{\"name\":\"{}\",\"mac\":\"{}\"}}", esc(&d.name), esc(&d.mac)))
        .collect();
    format!("{{\"devices\":[{}]}}", devs.join(","))
}

fn read_request(stream: &mut TcpStream) -> (String, String, Vec<u8>) {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 8192];
    let mut headers_end = None;
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if headers_end.is_none() {
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        headers_end = Some(pos);
                    }
                }
                if let Some(pos) = headers_end {
                    let head = String::from_utf8_lossy(&buf[..pos]).to_string();
                    let clen: usize = head.lines()
                        .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")
                            .and_then(|v| v.trim().parse().ok()))
                        .unwrap_or(0);
                    if buf.len() >= pos + 4 + clen {
                        let line = head.lines().next().unwrap_or("").to_string();
                        let mut parts = line.split_whitespace();
                        return (parts.next().unwrap_or("").to_string(),
                                parts.next().unwrap_or("/").to_string(),
                                buf[pos + 4..pos + 4 + clen].to_vec());
                    }
                }
            }
            Err(_) => break,
        }
    }
    (String::new(), String::new(), Vec::new())
}

fn send(stream: &mut TcpStream, ctype: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\r\n",
                       ctype, body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
}

fn json_get(body: &[u8], key: &str) -> String {
    let s = String::from_utf8_lossy(body);
    let pat = format!("\"{}\":\"", key);
    if let Some(pos) = s.find(&pat) {
        let rest = &s[pos + pat.len()..];
        if let Some(end) = rest.find('"') { return rest[..end].to_string(); }
    }
    String::new()
}

const HTML: &str = include_str!("index.html");

fn main() {
    touch();
    #[cfg(windows)]
    unsafe {
        extern "system" {
            fn GetConsoleWindow() -> *mut core::ffi::c_void;
            fn ShowWindow(hwnd: *mut core::ffi::c_void, cmd: i32) -> i32;
        }
        let w = GetConsoleWindow();
        if !w.is_null() { ShowWindow(w, 0); }
    }
    thread::spawn(|| {
        thread::sleep(Duration::from_millis(400));
        let _ = Command::new("rundll32")
    });
    thread::spawn(|| loop {
        thread::sleep(Duration::from_secs(3));
        if now_secs().saturating_sub(LAST_BEAT.load(Ordering::SeqCst)) > 15 {
            std::process::exit(0);
        }
    });

    let listener = TcpListener::bind(("127.0.0.1", PORT)).expect("bind");
    for stream in listener.incoming() {
        let mut stream = match stream { Ok(s) => s, Err(_) => continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        thread::spawn(move || {
            let (method, path, body) = read_request(&mut stream);
            let path = path.split('?').next().unwrap_or("/").to_string();
            match (method.as_str(), path.as_str()) {
                ("GET", "/") => { touch(); send(&mut stream, "text/html; charset=utf-8", HTML.as_bytes()); }
                ("GET", "/api/heartbeat") => { touch(); send(&mut stream, "application/json", b"{\"ok\":true}"); }
                ("GET", "/api/list") => {
                    send(&mut stream, "application/json; charset=utf-8", devices_json().as_bytes());
                }
                ("POST", "/api/add") => {
                    let name = json_get(&body, "name");
                    let mac = json_get(&body, "mac");
                    if name.trim().is_empty() {
                        send(&mut stream, "application/json; charset=utf-8", "{\"error\":\"Введите имя\"}".as_bytes());
                        return;
                    }
                    if !valid_mac(&mac) {
                        send(&mut stream, "application/json; charset=utf-8", "{\"error\":\"Некорректный MAC-адрес\"}".as_bytes());
                        return;
                    }
                    let norm = normalize_mac(&mac);
                    let mut devs = load_devices();
                    devs.retain(|d| d.mac != norm);
                    devs.push(Device { name, mac: norm });
                    save_devices(&devs);
                    send(&mut stream, "application/json", b"{\"ok\":true}");
                }
                ("POST", "/api/remove") => {
                    let mac = normalize_mac(&json_get(&body, "mac"));
                    let mut devs = load_devices();
                    devs.retain(|d| d.mac != mac);
                    save_devices(&devs);
                    send(&mut stream, "application/json", b"{\"ok\":true}");
                }
                ("POST", "/api/wake") => {
                    let mac = json_get(&body, "mac");
                    if !valid_mac(&mac) {
                        send(&mut stream, "application/json; charset=utf-8", "{\"error\":\"Некорректный MAC\"}".as_bytes());
                        return;
                    }
                    let bytes = wake(&mac);
                    send(&mut stream, "application/json",
                         format!("{{\"ok\":true,\"bytes\":{}}}", bytes).as_bytes());
                }
                ("POST", "/api/check") => {
                    let mac = json_get(&body, "mac");
                    let devs = load_devices();
                    let norm = normalize_mac(&mac);
                    let device = devs.iter().find(|d| d.mac == norm);
                    let ip = device.and_then(|d| ip_for_mac(&d.mac));
                    match ip {
                        None => send(&mut stream, "application/json", b"{\"alive\":false}"),
                        Some(ip) => match ping_ms(&ip) {
                            Some(ms) => send(&mut stream, "application/json",
                                             format!("{{\"alive\":true,\"ms\":{}}}", ms).as_bytes()),
                            None => send(&mut stream, "application/json", b"{\"alive\":false}"),
                        },
                    }
                }
                _ => { let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"); }
            }
        });
    }
}
