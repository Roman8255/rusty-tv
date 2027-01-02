//! Web remote server: the phone page, a WebSocket for control and wallpaper upload.
//!
//! It is a deliberately tiny HTTP/1.1 server on `std::net` so that every connection
//! has a hard deadline and the number of connections is bounded.
//!
//! Security model: anyone who holds the install token (from the QR code, or by
//! typing the PIN shown on the TV) may control the computer. Traffic is plain HTTP,
//! so it is only as private as the local network.

use crate::model::{self, Button, Key, Remote, ServerInfo, Stop};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{self, Cursor, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc::Sender, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Message, WebSocket};

pub type Waker = Arc<dyn Fn() + Send + Sync>;

const PAGE: &str = include_str!("../web/remote.html");
const PLAY_PAGE: &str = include_str!("../web/games/play.html");
const BOARD_PAGE: &str = concat!(
    include_str!("../web/games/tv.html"),
    "<script>\n",
    include_str!("../web/games/core.js"),
    include_str!("../web/games/board.js"),
    include_str!("../web/games/party.js"),
    include_str!("../web/games/action.js"),
    "</script>\n</body></html>\n",
);
/// The board sends whole screens for the phones.
const MAX_BOARD_MESSAGE: usize = 64 * 1024;
/// A phone or board that says nothing for this long is gone.
const GAME_SILENCE: Duration = Duration::from_secs(25);

const MAX_HEAD: usize = 8 * 1024;
const MAX_WS_MESSAGE: usize = 4 * 1024;
const MAX_UPLOAD: usize = 15 * 1024 * 1024;
const MAX_FILE: u64 = 4 * 1024 * 1024 * 1024;
const MAX_SIDE: u32 = 10_000;
const MAX_PIXELS: u64 = 40_000_000;
const MAX_TEXT_CHARS: usize = 1000;
const MAX_DELTA: f32 = 2000.0;
const MAX_CONNECTIONS: usize = 32;
const MAX_PER_IP: usize = 16;
/// Each viewer costs a screen grab and a JPEG several times a second.
const MAX_VIEWERS: usize = 3;
const PORT_TRIES: u16 = 10;
const PIN_ATTEMPTS: u32 = 5;

#[derive(Clone, Copy)]
struct Timeouts {
    /// Total time for the request head, a small body and WebSocket authentication.
    handshake: Duration,
    /// Total time for a wallpaper body.
    upload: Duration,
    /// An authenticated WebSocket that stays silent this long is dropped.
    idle: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            handshake: Duration::from_secs(5),
            upload: Duration::from_secs(60),
            idle: Duration::from_secs(40),
        }
    }
}

pub fn start(
    port: u16,
    tx: Sender<Remote>,
    wake: Waker,
    fields: Arc<model::Fields>,
) -> io::Result<ServerInfo> {
    start_with(
        Ipv4Addr::UNSPECIFIED,
        port,
        &model::data_dir(),
        tx,
        wake,
        Timeouts::default(),
        fields,
    )
}

fn start_with(
    bind: Ipv4Addr,
    port: u16,
    dir: &Path,
    tx: Sender<Remote>,
    wake: Waker,
    timeouts: Timeouts,
    fields: Arc<model::Fields>,
) -> io::Result<ServerInfo> {
    let listener = listen(bind, port)?;
    let port = listener.local_addr()?.port();
    let token = load_or_create(dir, "token", is_token, random_token)?;
    let pin = load_or_create(dir, "pin", is_pin, random_pin)?;
    let stop = Arc::new(Stop::default());
    let ip = if bind.is_loopback() { bind } else { lan_ip() };
    let info = ServerInfo {
        ip: ip.to_string(),
        port,
        stop: stop.clone(),
        pair_url: format!("http://{ip}:{port}/#{token}"),
        pin: pin.clone(),
        games_url: String::new(),
        room: Arc::default(),
        live_off: Arc::default(),
        fields,
    };
    let room_code = random_pin()?;
    let board_key = random_token()?;
    let info = ServerInfo {
        games_url: format!("http://127.0.0.1:{port}/tv#{board_key}"),
        ..info
    };
    let shared = Arc::new(Shared {
        token,
        pin,
        port,
        dir: dir.to_path_buf(),
        tx: Mutex::new(tx),
        wake,
        gate: Mutex::new(PinGate::default()),
        clients: Mutex::new(HashMap::new()),
        uploading: AtomicBool::new(false),
        live_off: info.live_off.clone(),
        fields: info.fields.clone(),
        viewers: AtomicUsize::new(0),
        ip: ip.to_string(),
        room_code,
        board_key,
        room: info.room.clone(),
        room_gate: Mutex::default(),
        timeouts,
        stop: stop.clone(),
    });
    std::thread::Builder::new()
        .name("rusty-tv-remote".into())
        .spawn(move || accept_loop(listener, shared))?;
    Ok(info)
}

fn listen(bind: Ipv4Addr, port: u16) -> io::Result<TcpListener> {
    let mut last = None;
    for offset in 0..PORT_TRIES {
        let Some(candidate) = port.checked_add(offset) else {
            break;
        };
        match TcpListener::bind((bind, candidate)) {
            Ok(l) => return Ok(l),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("no free port")))
}

/// The LAN address. Connecting a UDP socket only picks a route; nothing is sent.
fn lan_ip() -> Ipv4Addr {
    let route_to = |target: &str| -> Option<Ipv4Addr> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        socket.connect((target, 9)).ok()?;
        match socket.local_addr().ok()?.ip() {
            IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
            _ => None,
        }
    };
    let targets = ["192.0.2.1", "192.168.1.1", "10.0.0.1", "172.16.0.1"];
    let found: Vec<Ipv4Addr> = targets.iter().filter_map(|t| route_to(t)).collect();
    found
        .iter()
        .find(|ip| ip.is_private())
        .or(found.first())
        .copied()
        .unwrap_or(Ipv4Addr::LOCALHOST)
}

/// Only peers from local networks (including CGNAT ranges used by VPN meshes).
fn is_local_peer(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || (a == 100 && (64..128).contains(&b))
        }
        IpAddr::V6(v6) => v6.is_loopback(),
    }
}

// ---------------------------------------------------------------- secrets

fn random_bytes<const N: usize>() -> io::Result<[u8; N]> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(buf)
}

fn random_pin() -> io::Result<String> {
    // Rejection sampling keeps all million codes equally likely.
    let limit = u32::MAX - u32::MAX % 1_000_000;
    loop {
        let n = u32::from_le_bytes(random_bytes()?);
        if n < limit {
            return Ok(format!("{:06}", n % 1_000_000));
        }
    }
}

fn is_token(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(unix)]
fn restrict(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

// On Windows the per-user APPDATA ACL already keeps other users out.
#[cfg(not(unix))]
fn restrict(_path: &Path, _mode: u32) {}

/// A secret kept between starts, readable by this user only.
fn load_or_create(
    dir: &Path,
    name: &str,
    valid: fn(&str) -> bool,
    create: fn() -> io::Result<String>,
) -> io::Result<String> {
    let path = dir.join(name);
    if std::fs::create_dir_all(dir).is_ok() {
        restrict(dir, 0o700);
    }
    if let Ok(saved) = std::fs::read_to_string(&path) {
        let saved = saved.trim();
        if valid(saved) {
            restrict(&path, 0o600);
            return Ok(saved.to_string());
        }
    }
    let secret = create()?;

    let _ = std::fs::remove_file(&path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    // If it cannot be saved it still works until the app closes.
    if let Ok(mut file) = options.open(&path) {
        let _ = file.write_all(secret.as_bytes());
    }
    Ok(secret)
}

fn is_pin(s: &str) -> bool {
    s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())
}

fn random_token() -> io::Result<String> {
    Ok(random_bytes::<32>()?
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Throws the PIN and the pairing token away; the next start makes new ones, so
/// every phone paired so far has to pair again.
pub fn forget_pairing(dir: &Path) -> io::Result<()> {
    for name in ["token", "pin"] {
        match std::fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && std::hint::black_box(
            a.bytes()
                .zip(b.bytes())
                .fold(0u8, |acc, (x, y)| acc | (x ^ y)),
        ) == 0
}

/// Global brute-force protection for the PIN. Shared by all clients on purpose.
#[derive(Default)]
struct PinGate {
    failures: u32,
    lockouts: u32,
    locked_until: Option<Instant>,
}

#[derive(Debug, PartialEq, Eq)]
enum PinResult {
    Accepted,
    Wrong,
    /// Seconds left; the PIN was not even looked at.
    Locked(u64),
}

impl PinGate {
    fn check(&mut self, now: Instant, expected: &str, given: &str) -> PinResult {
        if let Some(until) = self.locked_until {
            if now < until {
                return PinResult::Locked((until - now).as_secs() + 1);
            }
            self.locked_until = None;
        }
        if constant_time_eq(expected, given) {
            self.failures = 0;
            return PinResult::Accepted;
        }
        self.failures += 1;
        if self.failures >= PIN_ATTEMPTS {
            let secs = (30u64 << self.lockouts.min(7)).min(3600);
            self.lockouts = self.lockouts.saturating_add(1);
            self.failures = 0;
            self.locked_until = Some(now + Duration::from_secs(secs));
            return PinResult::Locked(secs);
        }
        PinResult::Wrong
    }
}

// ---------------------------------------------------------------- connections

struct Shared {
    token: String,
    pin: String,
    port: u16,
    dir: PathBuf,
    tx: Mutex<Sender<Remote>>,
    wake: Waker,
    gate: Mutex<PinGate>,
    clients: Mutex<HashMap<IpAddr, usize>>,
    uploading: AtomicBool,
    live_off: Arc<AtomicBool>,
    fields: Arc<model::Fields>,
    /// Sockets watching the screen.
    viewers: AtomicUsize,
    timeouts: Timeouts,
    stop: Arc<Stop>,
    ip: String,
    /// Six digits players use to join; guests never learn the PIN or token.
    room_code: String,
    /// Proves that a socket is the board Rusty TV opened itself.
    board_key: String,
    room: Arc<Mutex<crate::games::Room>>,
    room_gate: Mutex<PinGate>,
}

impl Shared {
    fn send(&self, event: Remote) -> bool {
        let sent = lock(&self.tx).send(event).is_ok();
        if sent {
            (self.wake)();
        }
        sent
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Frees the connection slot when the handler ends.
struct Slot {
    shared: Arc<Shared>,
    ip: IpAddr,
}

impl Slot {
    fn take(shared: &Arc<Shared>, ip: IpAddr) -> Option<Self> {
        let mut clients = lock(&shared.clients);
        let total: usize = clients.values().sum();
        let mine = clients.get(&ip).copied().unwrap_or(0);
        if total >= MAX_CONNECTIONS || mine >= MAX_PER_IP {
            return None;
        }
        clients.insert(ip, mine + 1);
        Some(Self {
            shared: shared.clone(),
            ip,
        })
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut clients = lock(&self.shared.clients);
        if let Some(n) = clients.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                clients.remove(&self.ip);
            }
        }
    }
}

/// Ends the server: frees the port, and connected phones are dropped before
/// anything more they send is acted on. Waits briefly for the port.
pub fn stop(info: &ServerInfo) {
    info.stop.asked.store(true, Ordering::SeqCst);
    let wake = SocketAddr::from((Ipv4Addr::LOCALHOST, info.port));
    let _ = TcpStream::connect_timeout(&wake, Duration::from_millis(500));
    for _ in 0..50 {
        if info.stop.done.load(Ordering::SeqCst) {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>) {
    loop {
        let (stream, addr): (TcpStream, SocketAddr) = match listener.accept() {
            Ok(pair) => pair,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
        };
        if shared.stop.asked.load(Ordering::SeqCst) {
            drop(listener);
            shared.stop.done.store(true, Ordering::SeqCst);
            return;
        }
        if !is_local_peer(addr.ip()) {
            continue;
        }
        let Some(slot) = Slot::take(&shared, addr.ip()) else {
            continue;
        };
        let shared = shared.clone();
        // A failed spawn just drops the connection.
        let _ = std::thread::Builder::new()
            .name("rusty-tv-client".into())
            .stack_size(512 * 1024)
            .spawn(move || {
                let _slot = slot;
                handle(stream, &shared);
            });
    }
}

/// A socket whose reads respect an absolute deadline, or an idle timeout without one.
struct Timed {
    stream: TcpStream,
    deadline: Option<Instant>,
    idle: Duration,
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let wait = match self.deadline {
            Some(d) => d.saturating_duration_since(Instant::now()),
            None => self.idle,
        };
        if wait.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(wait))?;
        self.stream.read(buf)
    }
}

impl Write for Timed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

// ---------------------------------------------------------------- HTTP

struct Request {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    /// Bytes already read past the head.
    rest: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

fn read_request(conn: &mut Timed) -> Option<Request> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEAD {
            return None;
        }
        let n = conn.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(chunk.get(..n)?);
    };
    let rest = buf.split_off(end + 4);
    buf.truncate(end);
    parse_head(std::str::from_utf8(&buf).ok()?, rest)
}

fn parse_head(head: &str, rest: Vec<u8>) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target, version) = (first.next()?, first.next()?, first.next()?);
    if !version.starts_with("HTTP/1.") {
        return None;
    }
    let mut headers = HashMap::new();
    for line in lines {
        let (name, value) = line.split_once(':')?;
        let name = name.to_ascii_lowercase();
        let value = value.trim().to_string();
        // Repeats of the headers we trust are an attack or a bug.
        if headers.insert(name.clone(), value).is_some()
            && matches!(
                name.as_str(),
                "host" | "origin" | "content-length" | "x-rusty-token" | "sec-websocket-key"
            )
        {
            return None;
        }
    }
    Some(Request {
        method: method.to_string(),
        path: target.split(['?', '#']).next()?.to_string(),
        headers,
        rest,
    })
}

/// `Host` must be an IPv4 literal or `localhost` with our port. A domain name that
/// resolves to this machine (DNS rebinding) is refused.
fn host_allowed(host: &str, port: u16) -> bool {
    let Some((name, p)) = host.rsplit_once(':') else {
        return false;
    };
    p.parse() == Ok(port) && (name == "localhost" || name.parse::<Ipv4Addr>().is_ok())
}

fn origin_matches(req: &Request) -> bool {
    match (req.header("origin"), req.header("host")) {
        (Some(origin), Some(host)) => origin.strip_prefix("http://") == Some(host),
        _ => false,
    }
}

fn respond(conn: &mut Timed, status: &str, content_type: &str, extra: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\n{extra}\r\n",
        body.len()
    );
    if conn.write_all(head.as_bytes()).is_ok() {
        let _ = conn.write_all(body);
        let _ = conn.flush();
    }
    // Closing with unread input resets the connection and the browser loses the
    // reply, so swallow what is left for a moment.
    let _ = conn.stream.shutdown(Shutdown::Write);
    conn.deadline = Some(Instant::now() + Duration::from_secs(1));
    let mut sink = [0u8; 8192];
    let mut total = 0;
    while total <= MAX_UPLOAD {
        match conn.read(&mut sink) {
            Ok(n) if n > 0 => total += n,
            _ => break,
        }
    }
}

fn reply_json(conn: &mut Timed, status: &str, value: Value) {
    respond(
        conn,
        status,
        "application/json",
        "",
        value.to_string().as_bytes(),
    );
}

fn refuse(conn: &mut Timed, status: &str, error: &str) {
    reply_json(conn, status, json!({ "error": error }));
}

fn handle(stream: TcpStream, shared: &Shared) {
    // Some platforms hand accepted sockets the listener's blocking mode; be explicit.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_nodelay(true);
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));
    let mut conn = Timed {
        stream,
        deadline: Some(Instant::now() + shared.timeouts.handshake),
        idle: shared.timeouts.idle,
    };
    let Some(req) = read_request(&mut conn) else {
        return;
    };
    let host = req.header("host").unwrap_or_default().to_string();
    if !host_allowed(&host, shared.port) {
        return refuse(&mut conn, "421 Misdirected Request", "use the IP address");
    }
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/" | "/index.html") => serve_page(&mut conn, &host, PAGE),
        ("GET", "/play") => serve_page(&mut conn, &host, PLAY_PAGE),
        ("GET", "/tv") => serve_page(&mut conn, &host, BOARD_PAGE),
        ("GET", "/game") => game_socket(conn, req, shared),
        ("GET", "/ws") => websocket(conn, req, shared),
        ("GET", "/live") => live(conn, req, shared),
        ("POST", "/pair" | "/wallpaper" | "/file") if !origin_matches(&req) => {
            refuse(&mut conn, "403 Forbidden", "bad origin")
        }
        ("POST", "/pair") => pair(&mut conn, req, shared),
        ("POST", "/wallpaper") => wallpaper(&mut conn, req, shared),
        ("POST", "/file") => file(&mut conn, req, shared),
        _ => refuse(&mut conn, "404 Not Found", "not found"),
    }
}

fn serve_page(conn: &mut Timed, host: &str, page: &str) {
    // `host` passed `host_allowed`, so it is safe to put into a header. Older
    // Safari does not count ws:// as 'self'.
    let headers = format!(
        "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; \
         style-src 'unsafe-inline'; img-src blob: data:; connect-src 'self' ws://{host}; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
         X-Frame-Options: DENY\r\n"
    );
    respond(
        conn,
        "200 OK",
        "text/html; charset=utf-8",
        &headers,
        page.as_bytes(),
    );
}

fn read_body(conn: &mut Timed, req: Request, max: usize) -> Result<Vec<u8>, &'static str> {
    if req.header("transfer-encoding").is_some() {
        return Err("411 Length Required");
    }
    let len: usize = req
        .header("content-length")
        .and_then(|v| v.parse().ok())
        .ok_or("411 Length Required")?;
    if len == 0 {
        return Err("400 Bad Request");
    }
    if len > max {
        return Err("413 Content Too Large");
    }
    if req
        .header("expect")
        .is_some_and(|e| e.eq_ignore_ascii_case("100-continue"))
    {
        conn.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .map_err(|_| "400 Bad Request")?;
    }
    let mut body = req.rest;
    body.truncate(len);
    let missing = (len - body.len()) as u64;
    Read::take(&mut *conn, missing)
        .read_to_end(&mut body)
        .map_err(|_| "408 Request Timeout")?;
    if body.len() != len {
        return Err("400 Bad Request");
    }
    Ok(body)
}

fn pair(conn: &mut Timed, req: Request, shared: &Shared) {
    let body = match read_body(conn, req, 128) {
        Ok(b) => b,
        Err(status) => return refuse(conn, status, "bad request"),
    };
    let pin = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| v.get("pin")?.as_str().map(str::to_string));
    let Some(pin) = pin else {
        return refuse(conn, "400 Bad Request", "bad request");
    };
    let result = lock(&shared.gate).check(Instant::now(), &shared.pin, &pin);
    match result {
        PinResult::Accepted => reply_json(conn, "200 OK", json!({ "token": shared.token })),
        PinResult::Wrong => refuse(conn, "401 Unauthorized", "wrong PIN"),
        PinResult::Locked(secs) => reply_json(
            conn,
            "429 Too Many Requests",
            json!({ "error": "locked", "retry_after": secs }),
        ),
    }
}

// ---------------------------------------------------------------- wallpaper

/// One upload at a time bounds the memory spent on decoding.
struct UploadGuard<'a>(&'a AtomicBool);

impl Drop for UploadGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn wallpaper(conn: &mut Timed, req: Request, shared: &Shared) {
    let authorised = req
        .header("x-rusty-token")
        .is_some_and(|t| constant_time_eq(&shared.token, t));
    if !authorised {
        return refuse(conn, "401 Unauthorized", "not paired");
    }
    if shared.uploading.swap(true, Ordering::AcqRel) {
        return refuse(conn, "503 Service Unavailable", "another upload is running");
    }
    let _guard = UploadGuard(&shared.uploading);
    conn.deadline = Some(Instant::now() + shared.timeouts.upload);
    let body = match read_body(conn, req, MAX_UPLOAD) {
        Ok(b) => b,
        Err(status) => return refuse(conn, status, "upload a PNG or JPEG up to 15 MB"),
    };
    match save_wallpaper(&shared.dir, &body) {
        Ok(path) => {
            shared.send(Remote::Wallpaper(path));
            reply_json(conn, "200 OK", json!({ "ok": true }));
        }
        Err(SaveError::NotAnImage) => refuse(
            conn,
            "415 Unsupported Media Type",
            "not a valid PNG or JPEG",
        ),
        Err(SaveError::TooManyPixels) => {
            refuse(conn, "413 Content Too Large", "image dimensions too large")
        }
        Err(SaveError::Disk) => refuse(conn, "500 Internal Server Error", "could not save"),
    }
}

// ---------------------------------------------------------------- files

/// `%XX` escapes, as `encodeURIComponent` writes them.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .filter(|_| bytes[i] == b'%')
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Saves a file of any size straight to disk.
fn file(conn: &mut Timed, req: Request, shared: &Shared) {
    let authorised = req
        .header("x-rusty-token")
        .is_some_and(|t| constant_time_eq(&shared.token, t));
    if !authorised {
        return refuse(conn, "401 Unauthorized", "not paired");
    }
    let Some(len) = req
        .header("content-length")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|_| req.header("transfer-encoding").is_none())
    else {
        return refuse(conn, "411 Length Required", "no length");
    };
    if len > MAX_FILE {
        return refuse(conn, "413 Content Too Large", "files up to 4 GB");
    }
    if shared.uploading.swap(true, Ordering::AcqRel) {
        return refuse(conn, "503 Service Unavailable", "another upload is running");
    }
    let _guard = UploadGuard(&shared.uploading);
    let name = percent_decode(req.header("x-rusty-name").unwrap_or_default());
    let name = crate::files::safe_name(&name);
    // No total deadline for a film; a phone that goes quiet is still dropped.
    conn.deadline = None;
    let dir = if cfg!(test) {
        shared.dir.join("inbox")
    } else {
        crate::files::inbox()
    };
    let Ok((path, mut out)) = crate::files::create_new(&dir, &name) else {
        return refuse(conn, "500 Internal Server Error", "could not save");
    };
    let mut body = Cursor::new(req.rest).chain(&mut *conn).take(len);
    let written = io::copy(&mut body, &mut out);
    if written.ok() != Some(len) {
        drop(out);
        let _ = std::fs::remove_file(&path);
        return refuse(conn, "400 Bad Request", "the upload broke off");
    }
    shared.send(Remote::File(path));
    reply_json(conn, "200 OK", json!({ "ok": true }));
}

#[derive(Debug, PartialEq, Eq)]
enum SaveError {
    NotAnImage,
    TooManyPixels,
    Disk,
}

fn save_wallpaper(dir: &Path, data: &[u8]) -> Result<PathBuf, SaveError> {
    use image::{ImageFormat, ImageReader};

    let (format, ext, other) = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        (ImageFormat::Png, "png", "jpg")
    } else if data.starts_with(&[0xff, 0xd8, 0xff]) {
        (ImageFormat::Jpeg, "jpg", "png")
    } else {
        return Err(SaveError::NotAnImage);
    };
    let (w, h) = ImageReader::with_format(Cursor::new(data), format)
        .into_dimensions()
        .map_err(|_| SaveError::NotAnImage)?;
    if w == 0 || h == 0 {
        return Err(SaveError::NotAnImage);
    }
    if w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(SaveError::TooManyPixels);
    }
    // Decode fully so a damaged file never reaches the UI.
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(data), format);
    reader.limits(limits);
    reader.decode().map_err(|_| SaveError::NotAnImage)?;

    std::fs::create_dir_all(dir).map_err(|_| SaveError::Disk)?;
    let tmp = dir.join("wallpaper.tmp");
    let path = dir.join(format!("wallpaper.{ext}"));
    std::fs::write(&tmp, data)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|_| {
            let _ = std::fs::remove_file(&tmp);
            SaveError::Disk
        })?;
    let _ = std::fs::remove_file(dir.join(format!("wallpaper.{other}")));
    Ok(path)
}

// ---------------------------------------------------------------- WebSocket

#[derive(Debug, PartialEq)]
enum Command {
    Ping,
    Event(Remote),
}

fn parse_auth(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text).ok()?;
    (v.get("t")?.as_str()? == "auth").then_some(())?;
    Some(v.get("token")?.as_str()?.to_string())
}

fn parse_command(text: &str) -> Option<Command> {
    let v: Value = serde_json::from_str(text).ok()?;
    let delta = |k: &str| -> Option<f32> {
        let n = v.get(k)?.as_f64()? as f32;
        n.is_finite().then(|| n.clamp(-MAX_DELTA, MAX_DELTA))
    };
    let event = match v.get("t")?.as_str()? {
        "ping" => return Some(Command::Ping),
        "key" => Remote::Key(match v.get("k")?.as_str()? {
            "up" => Key::Up,
            "down" => Key::Down,
            "left" => Key::Left,
            "right" => Key::Right,
            "ok" | "enter" => Key::Ok,
            "back" => Key::Back,
            "home" => Key::Home,
            "backspace" => Key::Backspace,
            "tab" => Key::Tab,
            "space" => Key::Space,
            "search" => Key::Search,
            "apps" => Key::Apps,
            "menu" => Key::Menu,
            "volup" => Key::VolumeUp,
            "voldown" => Key::VolumeDown,
            "mute" => Key::Mute,
            "playpause" => Key::PlayPause,
            "next" => Key::NextTrack,
            "prev" => Key::PrevTrack,
            _ => return None,
        }),
        "text" => {
            let s: String = v
                .get("s")?
                .as_str()?
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_TEXT_CHARS)
                .collect();
            if s.is_empty() {
                return None;
            }
            Remote::Text(s)
        }
        "move" => Remote::Move {
            dx: delta("dx")?,
            dy: delta("dy")?,
        },
        "scroll" => Remote::Scroll {
            dx: delta("dx")?,
            dy: delta("dy")?,
        },
        "click" => Remote::Click(match v.get("b")?.as_str()? {
            "left" => Button::Left,
            "right" => Button::Right,
            _ => return None,
        }),
        "tap" => {
            let at = |k: &str| -> Option<f32> {
                let n = v.get(k)?.as_f64()? as f32;
                (0.0..=1.0).contains(&n).then_some(n)
            };
            Remote::Tap {
                x: at("x")?,
                y: at("y")?,
                button: match v.get("b").map(Value::as_str) {
                    None => None,
                    Some(Some("left")) => Some(Button::Left),
                    Some(Some("right")) => Some(Button::Right),
                    Some(_) => return None,
                },
            }
        }
        "full" => Remote::ToggleFullscreen,
        "addapp" => {
            let name: String = v
                .get("name")?
                .as_str()?
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(40)
                .collect();
            if name.is_empty() {
                return None;
            }
            Remote::AddApp {
                name,
                url: web_address(v.get("url")?.as_str()?)?,
            }
        }
        "open" => Remote::OpenLink(web_address(v.get("url")?.as_str()?)?),
        "clip" | "note" => {
            let s = v.get("s")?.as_str()?;
            let s: String = s
                .chars()
                .filter(|&c| !c.is_control() || c == '\n')
                .take(MAX_TEXT_CHARS)
                .collect();
            if s.trim().is_empty() {
                return None;
            }
            if v.get("t")? == "clip" {
                Remote::Clipboard(s)
            } else {
                Remote::Message(s)
            }
        }
        _ => return None,
    };
    Some(Command::Event(event))
}

/// Only ordinary web pages: nothing that reads files or runs scripts.
fn web_address(text: &str) -> Option<String> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    let rest = if lower.starts_with("https://") {
        &text[8..]
    } else if lower.starts_with("http://") {
        &text[7..]
    } else if !text.contains("://") && !text.contains(':') && text.contains('.') {
        return web_address(&format!("https://{text}"));
    } else {
        return None;
    };
    let plain = !rest.is_empty()
        && !rest.starts_with('/')
        && text.len() <= 1000
        && !text.chars().any(|c| c.is_control() || c.is_whitespace());
    plain.then(|| text.to_string())
}

/// Upgrades to a WebSocket whose first message carried the pairing token.
fn paired_socket(mut conn: Timed, req: Request, shared: &Shared) -> Option<WebSocket<Timed>> {
    if !origin_matches(&req) {
        refuse(&mut conn, "403 Forbidden", "bad origin");
        return None;
    }
    let has = |name: &str, want: &str| {
        req.header(name).is_some_and(|v| {
            v.split(',')
                .any(|part| part.trim().eq_ignore_ascii_case(want))
        })
    };
    let key = req.header("sec-websocket-key").map(str::to_string);
    let (true, true, true, Some(key)) = (
        has("upgrade", "websocket"),
        has("connection", "upgrade"),
        has("sec-websocket-version", "13"),
        key,
    ) else {
        refuse(&mut conn, "400 Bad Request", "not a WebSocket request");
        return None;
    };
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    conn.write_all(response.as_bytes()).ok()?;
    let config = WebSocketConfig::default()
        .read_buffer_size(MAX_WS_MESSAGE)
        .max_message_size(Some(MAX_WS_MESSAGE))
        .max_frame_size(Some(MAX_WS_MESSAGE));
    let mut ws = WebSocket::from_partially_read(conn, req.rest, Role::Server, Some(config));

    // The first message must authenticate, within the handshake deadline.
    let token = loop {
        match ws.read() {
            Ok(Message::Text(text)) => break parse_auth(text.as_str()),
            Ok(Message::Ping(_) | Message::Pong(_)) => continue,
            _ => return None,
        }
    };
    if !token.is_some_and(|t| constant_time_eq(&shared.token, &t)) {
        let _ = ws.send(Message::text(r#"{"t":"denied"}"#));
        let _ = ws.close(None);
        let _ = ws.flush();
        return None;
    }
    ws.send(Message::text(r#"{"t":"ok"}"#)).ok()?;
    ws.get_mut().deadline = None;
    Some(ws)
}

/// Sends the screen to one viewer, a picture each time it asks for the next, so
/// that a slow network never builds up a queue of old ones.
fn live(conn: Timed, req: Request, shared: &Shared) {
    const EVERY: Duration = Duration::from_millis(120);
    let Some(mut ws) = paired_socket(conn, req, shared) else {
        return;
    };
    let watching = Viewer::new(shared);
    let mut screen = None;
    let mut last = Vec::new();
    let mut failed = 0;
    let mut taken: Option<Instant> = None;
    loop {
        let message = ws.read();
        if shared.stop.asked.load(Ordering::SeqCst) {
            return;
        }
        match message {
            Ok(Message::Text(text)) if text.as_str() == "next" => {}
            Ok(Message::Close(_)) | Err(_) => return,
            Ok(_) => continue,
        }
        let off = shared.live_off.load(Ordering::SeqCst);
        if off || watching.is_none() {
            let why = if off {
                r#"{"t":"off"}"#
            } else {
                r#"{"t":"busy"}"#
            };
            let _ = ws.send(Message::text(why));
            break;
        }
        if let Some(taken) = taken {
            std::thread::sleep(EVERY.saturating_sub(taken.elapsed()));
        }
        taken = Some(Instant::now());
        if screen.is_none() {
            screen = crate::screen::Screen::open();
        }
        let Some(screen) = screen.as_mut() else {
            let _ = ws.send(Message::text(r#"{"t":"none"}"#));
            break;
        };
        let picture = screen.jpeg();
        failed = if picture.is_some() { 0 } else { failed + 1 };
        // Never a picture: this system will not give one, say so.
        if last.is_empty() && failed >= 3 {
            let _ = ws.send(Message::text(r#"{"t":"none"}"#));
            break;
        }
        let reply = match picture {
            Some(picture) if picture != last => {
                last = picture.clone();
                Message::binary(picture)
            }
            // Unchanged, or the screen is off for the moment.
            _ => Message::text(r#"{"t":"same"}"#),
        };
        if ws.send(reply).is_err() {
            return;
        }
    }
    let _ = ws.close(None);
    let _ = ws.flush();
}

/// One of the few places for watching the screen, given back when dropped.
struct Viewer<'a>(&'a AtomicUsize);

impl<'a> Viewer<'a> {
    fn new(shared: &'a Shared) -> Option<Self> {
        let count = &shared.viewers;
        if count.fetch_add(1, Ordering::SeqCst) >= MAX_VIEWERS {
            count.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Self(count))
    }
}

impl Drop for Viewer<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn websocket(conn: Timed, req: Request, shared: &Shared) {
    let Some(mut ws) = paired_socket(conn, req, shared) else {
        return;
    };
    let Ok(out) = ws.get_ref().stream.try_clone().and_then(writer) else {
        return;
    };
    let id = shared.fields.join(out.clone());
    read_remote(&mut ws, shared, &out);
    shared.fields.leave(id);
}

/// Reads one phone until it closes or goes quiet. All answers go through `out`.
fn read_remote(ws: &mut WebSocket<Timed>, shared: &Shared, out: &crate::games::Outbox) {
    // The page pings every few seconds, so a timeout means the phone is gone.
    loop {
        let message = ws.read();
        if shared.stop.asked.load(Ordering::SeqCst) {
            return;
        }
        match message {
            Ok(Message::Text(text)) => match parse_command(text.as_str()) {
                Some(Command::Ping) => {
                    let _ = out.try_send(r#"{"t":"pong"}"#.to_string());
                }
                Some(Command::Event(event)) => {
                    if !shared.send(event) {
                        return;
                    }
                }
                None => {}
            },
            Ok(Message::Close(_)) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

/// Writes everything queued for one socket, so that a slow phone never
/// holds up the others.
fn writer(stream: TcpStream) -> io::Result<crate::games::Outbox> {
    let (tx, rx) = std::sync::mpsc::sync_channel::<String>(64);
    std::thread::Builder::new()
        .name("socket-out".into())
        .spawn(move || {
            let mut ws = WebSocket::from_raw_socket(stream, Role::Server, None);
            for text in rx {
                if ws.send(Message::text(text)).is_err() {
                    let _ = ws.get_ref().shutdown(Shutdown::Both);
                    return;
                }
            }
        })?;
    Ok(tx)
}

fn game_socket(mut conn: Timed, req: Request, shared: &Shared) {
    let local = conn.stream.peer_addr().is_ok_and(|a| a.ip().is_loopback());
    let same_origin = origin_matches(&req);
    let Some(key) = req.header("sec-websocket-key") else {
        return refuse(&mut conn, "400 Bad Request", "not a WebSocket request");
    };
    let accept = tungstenite::handshake::derive_accept_key(key.as_bytes());
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if !same_origin || conn.write_all(response.as_bytes()).is_err() {
        return;
    }
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_BOARD_MESSAGE))
        .max_frame_size(Some(MAX_BOARD_MESSAGE));
    let mut ws = WebSocket::from_partially_read(conn, req.rest, Role::Server, Some(config));
    let hello = loop {
        match ws.read() {
            Ok(Message::Text(text)) => break serde_json::from_str::<Value>(text.as_str()).ok(),
            Ok(Message::Ping(_) | Message::Pong(_)) => continue,
            _ => return,
        }
    };
    let Some(hello) = hello else { return };
    let text = |k: &str| hello[k].as_str().unwrap_or_default();
    let Ok(out) = ws.get_ref().stream.try_clone().and_then(writer) else {
        return;
    };
    let deny = |why: &str| {
        let _ = out.try_send(json!({ "t": why }).to_string());
    };
    ws.get_mut().deadline = None;
    ws.get_mut().idle = GAME_SILENCE;
    match text("t") {
        "board" => {
            if !local || !constant_time_eq(&shared.board_key, text("key")) {
                return deny("denied");
            }
            let link = {
                let mut room = lock(&shared.room);
                let link = room.link();
                let players = room.open_board(link, out.clone());
                let url = format!(
                    "http://{}:{}/play#{}",
                    shared.ip, shared.port, shared.room_code
                );
                let welcome = json!({ "t": "room", "url": url, "code": shared.room_code,
                    "qr": qr_rows(&url), "players": players,
                    "pick": room.take_wanted() });
                let _ = out.try_send(welcome.to_string());
                link
            };
            read_game(&mut ws, shared, &out, |v| lock(&shared.room).board_said(&v));
            lock(&shared.room).close_board(link);
        }
        "join" => {
            let known =
                lock(&shared.room_gate).check(Instant::now(), &shared.room_code, text("code"));
            if known != PinResult::Accepted {
                return deny("denied");
            }
            let Ok(new_key) = random_token() else { return };
            let (link, no) = {
                let mut room = lock(&shared.room);
                let link = room.link();
                let no = room.join(link, out.clone(), text("key"), text("name"), new_key);
                (link, no)
            };
            let Some(no) = no else { return deny("full") };
            read_game(&mut ws, shared, &out, |v| {
                if v["t"] == "in" {
                    lock(&shared.room).player_said(no, v["d"].clone());
                }
            });
            lock(&shared.room).leave(no, link);
        }
        _ => {}
    }
}

/// Reads one game socket until it closes or goes quiet. Pings are answered here.
fn read_game(
    ws: &mut WebSocket<Timed>,
    shared: &Shared,
    out: &crate::games::Outbox,
    mut handle: impl FnMut(Value),
) {
    loop {
        let message = ws.read();
        if shared.stop.asked.load(Ordering::SeqCst) {
            return;
        }
        match message {
            Ok(Message::Text(text)) => match serde_json::from_str::<Value>(text.as_str()) {
                Ok(v) if v["t"] == "ping" => {
                    let _ = out.try_send(r#"{"t":"pong"}"#.to_string());
                }
                Ok(v) => handle(v),
                Err(_) => {}
            },
            Ok(Message::Close(_)) | Err(_) => return,
            Ok(_) => {}
        }
    }
}

fn qr_rows(text: &str) -> Vec<String> {
    let Ok(code) = qrcode::QrCode::new(text.as_bytes()) else {
        return Vec::new();
    };
    code.to_colors()
        .chunks(code.width())
        .map(|row| {
            row.iter()
                .map(|c| if *c == qrcode::Color::Dark { '1' } else { '0' })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game_socket_as(s: &Server, hello: Value) -> tungstenite::WebSocket<TcpStream> {
        let host = s.host();
        let mut request = format!("ws://{host}/game")
            .into_client_request()
            .expect("request");
        let origin = format!("http://{host}").parse().expect("origin");
        request.headers_mut().insert("Origin", origin);
        let stream = TcpStream::connect(&host).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .expect("timeout");
        let (mut ws, _) = tungstenite::client(request, stream).expect("upgrade");
        ws.send(Message::text(hello.to_string())).expect("hello");
        ws
    }

    fn next(ws: &mut tungstenite::WebSocket<TcpStream>) -> Value {
        let text = ws.read().expect("read").into_text().expect("text");
        serde_json::from_str(text.as_str()).expect("json")
    }

    #[test]
    fn players_only_reach_the_board() {
        let s = Server::new();
        let key = s.info.games_url.split('#').nth(1).expect("key").to_string();
        let mut wrong = game_socket_as(&s, json!({"t":"board","key":"nope"}));
        assert_eq!(next(&mut wrong)["t"], "denied");
        let mut board = game_socket_as(&s, json!({"t":"board","key":key}));
        let room = next(&mut board);
        let code = room["code"].as_str().expect("code").to_string();
        assert!(room["qr"].as_array().is_some_and(|r| !r.is_empty()));

        let other = if code == "000000" { "000001" } else { "000000" };
        let mut bad = game_socket_as(&s, json!({"t":"join","code":other}));
        assert_eq!(next(&mut bad)["t"], "denied");

        let mut phones: Vec<_> = (0..crate::games::MAX_PLAYERS)
            .map(|_| game_socket_as(&s, json!({"t":"join","code":code,"name":"A"})))
            .collect();
        let joined: Vec<Value> = phones.iter_mut().map(next).collect();
        for _ in 0..phones.len() {
            assert_eq!(next(&mut board)["t"], "join");
        }
        let mut extra = game_socket_as(&s, json!({"t":"join","code":code}));
        assert_eq!(next(&mut extra)["t"], "full");

        // A player cannot use the remote's commands.
        phones[0]
            .send(Message::text(r#"{"t":"key","k":"home"}"#))
            .expect("send");
        phones[0]
            .send(Message::text(r#"{"t":"in","d":{"a":1}}"#))
            .expect("send");
        let got = next(&mut board);
        assert_eq!(
            (got["t"].as_str(), got["p"].clone()),
            (Some("in"), joined[0]["p"].clone())
        );
        assert!(s.rx.try_recv().is_err());

        // A private screen reaches its owner and nobody else.
        let private = json!({"t":"ui","p":joined[1]["p"],"d":["secret"]});
        board
            .send(Message::text(private.to_string()))
            .expect("send");
        board
            .send(Message::text(r#"{"t":"ui","d":["all"]}"#))
            .expect("send");
        assert_eq!(next(&mut phones[1])["d"][0], "secret");
        assert_eq!(next(&mut phones[0])["d"][0], "all");

        // The same phone gets its seat back.
        drop(phones.remove(0));
        assert_eq!(next(&mut board)["t"], "leave");
        let mut again = game_socket_as(&s, json!({"t":"join","code":code,"key":joined[0]["key"]}));
        assert_eq!(next(&mut again)["p"], joined[0]["p"]);
    }

    #[test]
    fn only_web_addresses_are_accepted() {
        assert_eq!(
            web_address(" example.com/a ").as_deref(),
            Some("https://example.com/a")
        );
        assert_eq!(
            web_address("HTTP://x.test").as_deref(),
            Some("HTTP://x.test")
        );
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "a b.com",
            "-flag",
        ] {
            assert_eq!(web_address(bad), None, "{bad}");
        }
    }
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc::{channel, Receiver};
    use tungstenite::client::IntoClientRequest;

    struct Server {
        info: ServerInfo,
        rx: Receiver<Remote>,
        woken: Arc<AtomicUsize>,
        dir: PathBuf,
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl Server {
        fn new() -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("rusty-tv-test-{}-{n}", std::process::id()));
            let (tx, rx) = channel();
            let woken = Arc::new(AtomicUsize::new(0));
            let w = woken.clone();
            let info = start_with(
                Ipv4Addr::LOCALHOST,
                0,
                &dir,
                tx,
                Arc::new(move || {
                    w.fetch_add(1, Ordering::SeqCst);
                }),
                Timeouts {
                    handshake: Duration::from_millis(800),
                    ..Timeouts::default()
                },
                Arc::default(),
            )
            .expect("start");
            Self {
                info,
                rx,
                woken,
                dir,
            }
        }

        fn host(&self) -> String {
            format!("127.0.0.1:{}", self.info.port)
        }

        fn token(&self) -> &str {
            self.info.pair_url.split('#').nth(1).expect("token")
        }

        fn raw(&self, head: &str, body: &[u8]) -> (u16, String) {
            raw_to(&self.host(), head, body)
        }

        fn post(&self, path: &str, origin: &str, extra: &str, body: &[u8]) -> (u16, String) {
            post_to(&self.host(), path, origin, extra, body)
        }

        fn origin(&self) -> String {
            format!("Origin: http://{}\r\n", self.host())
        }

        fn ws(&self, origin: Option<&str>) -> Option<WebSocket<TcpStream>> {
            self.socket("ws", origin)
        }

        fn socket(&self, path: &str, origin: Option<&str>) -> Option<WebSocket<TcpStream>> {
            let mut req = format!("ws://{}/{path}", self.host())
                .into_client_request()
                .expect("request");
            if let Some(o) = origin {
                req.headers_mut()
                    .insert("Origin", o.parse().expect("origin"));
            }
            let stream = TcpStream::connect(self.host()).expect("connect");
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .expect("timeout");
            tungstenite::client(req, stream).ok().map(|(ws, _)| ws)
        }
    }

    /// Sends raw bytes and returns the status code and whole response.
    fn raw_to(host: &str, head: &str, body: &[u8]) -> (u16, String) {
        let mut s = TcpStream::connect(host).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(10)))
            .expect("timeout");
        s.write_all(head.as_bytes()).expect("head");
        let _ = s.write_all(body);
        let mut out = Vec::new();
        let _ = s.read_to_end(&mut out);
        let text = String::from_utf8_lossy(&out).into_owned();
        let code = text
            .split(' ')
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        (code, text)
    }

    fn post_to(host: &str, path: &str, origin: &str, extra: &str, body: &[u8]) -> (u16, String) {
        let head = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\n{origin}{extra}Content-Length: {}\r\n\r\n",
            body.len()
        );
        raw_to(host, &head, body)
    }

    fn text(ws: &mut WebSocket<TcpStream>) -> String {
        match ws.read() {
            Ok(Message::Text(t)) => t.as_str().to_string(),
            other => format!("{other:?}"),
        }
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbImage::new(w, h)
            .write_to(&mut out, image::ImageFormat::Png)
            .expect("encode");
        out.into_inner()
    }

    #[test]
    fn parses_commands() {
        let event = |s: &str| match parse_command(s) {
            Some(Command::Event(e)) => Some(e),
            _ => None,
        };
        assert_eq!(event(r#"{"t":"key","k":"up"}"#), Some(Remote::Key(Key::Up)));
        assert_eq!(
            event(r#"{"t":"text","s":"ľščťž\u0007"}"#),
            Some(Remote::Text("ľščťž".into()))
        );
        assert_eq!(
            event(r#"{"t":"move","dx":3.5,"dy":-1e9}"#),
            Some(Remote::Move {
                dx: 3.5,
                dy: -MAX_DELTA
            })
        );
        assert_eq!(
            event(r#"{"t":"scroll","dx":0,"dy":12}"#),
            Some(Remote::Scroll { dx: 0.0, dy: 12.0 })
        );
        assert_eq!(
            event(r#"{"t":"click","b":"right"}"#),
            Some(Remote::Click(Button::Right))
        );
        assert_eq!(event(r#"{"t":"full"}"#), Some(Remote::ToggleFullscreen));
        assert_eq!(parse_command(r#"{"t":"ping"}"#), Some(Command::Ping));
        for bad in [
            "",
            "[]",
            "{",
            r#"{"t":"key","k":"rm"}"#,
            r#"{"t":"move","dx":1e40,"dy":0}"#,
            r#"{"t":"move","dx":"1","dy":0}"#,
            r#"{"t":"text","s":""}"#,
            r#"{"t":"wallpaper","path":"/etc/passwd"}"#,
        ] {
            assert_eq!(parse_command(bad), None, "{bad}");
        }
        assert_eq!(
            parse_auth(r#"{"t":"auth","token":"ab"}"#).as_deref(),
            Some("ab")
        );
        assert_eq!(parse_auth(r#"{"t":"key","token":"ab"}"#), None);
    }

    #[test]
    fn hosts_and_peers() {
        assert!(host_allowed("192.168.0.10:8787", 8787));
        assert!(host_allowed("localhost:8787", 8787));
        for bad in [
            "evil.com:8787",
            "192.168.0.10",
            "192.168.0.10:80",
            "",
            "1.2.3.4.evil.com:8787",
        ] {
            assert!(!host_allowed(bad, 8787), "{bad}");
        }
        assert!(is_local_peer("10.1.2.3".parse().unwrap()));
        assert!(is_local_peer("100.100.1.1".parse().unwrap()));
        assert!(!is_local_peer("8.8.8.8".parse().unwrap()));
    }

    #[test]
    fn pin_lockout_escalates() {
        let mut gate = PinGate::default();
        let t = Instant::now();
        for _ in 0..PIN_ATTEMPTS - 1 {
            assert_eq!(gate.check(t, "123456", "000000"), PinResult::Wrong);
        }
        assert_eq!(gate.check(t, "123456", "000000"), PinResult::Locked(30));
        assert!(matches!(
            gate.check(t, "123456", "123456"),
            PinResult::Locked(_)
        ));
        let later = t + Duration::from_secs(31);
        for _ in 0..PIN_ATTEMPTS - 1 {
            assert_eq!(gate.check(later, "123456", "1"), PinResult::Wrong);
        }
        assert_eq!(gate.check(later, "123456", "1"), PinResult::Locked(60));
        assert_eq!(
            gate.check(later + Duration::from_secs(61), "123456", "123456"),
            PinResult::Accepted
        );
    }

    #[test]
    fn token_is_persistent_and_private() {
        let dir = std::env::temp_dir().join(format!("rusty-tv-token-{}", std::process::id()));
        let a = load_or_create(&dir, "token", is_token, random_token).expect("create");
        assert!(is_token(&a));
        assert_eq!(
            load_or_create(&dir, "token", is_token, random_token).expect("load"),
            a
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("token"))
                .expect("meta")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::write(dir.join("token"), "short").expect("corrupt");
        assert!(is_token(
            &load_or_create(&dir, "token", is_token, random_token).expect("replace")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "ab"));
        let pin = random_pin().expect("pin");
        assert!(pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn serves_page_and_refuses_rebinding() {
        let s = Server::new();
        let (code, body) = s.raw(
            &format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", s.host()),
            b"",
        );
        assert_eq!(code, 200);
        assert!(body.contains("Content-Security-Policy"));
        assert!(!body.contains(s.token()) && !body.contains(&s.info.pin));
        let evil = format!("evil.example:{}", s.info.port);
        let (code, _) = s.raw(&format!("GET / HTTP/1.1\r\nHost: {evil}\r\n\r\n"), b"");
        assert_eq!(code, 421);
        let (code, _) = s.raw(
            &format!(
                "POST /pair HTTP/1.1\r\nHost: {evil}\r\nOrigin: http://{evil}\r\n\
                 Content-Length: 2\r\n\r\n"
            ),
            b"{}",
        );
        assert_eq!(code, 421);
    }

    #[test]
    fn pairing_needs_origin_and_locks_out() {
        let s = Server::new();
        let good = format!(r#"{{"pin":"{}"}}"#, s.info.pin);
        assert_eq!(s.post("/pair", "", "", good.as_bytes()).0, 403);
        let bad_origin = "Origin: http://evil.example\r\n";
        assert_eq!(s.post("/pair", bad_origin, "", good.as_bytes()).0, 403);
        let (code, body) = s.post("/pair", &s.origin(), "", good.as_bytes());
        assert_eq!(code, 200);
        assert!(body.contains(s.token()));

        let wrong: &[u8] = br#"{"pin":"x"}"#;
        let (host, origin) = (s.host(), s.origin());
        let codes: Vec<u16> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..7)
                .map(|_| scope.spawn(|| post_to(&host, "/pair", &origin, "", wrong).0))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        assert_eq!(codes.iter().filter(|c| **c == 401).count(), 4, "{codes:?}");
        assert_eq!(codes.iter().filter(|c| **c == 429).count(), 3, "{codes:?}");
        assert_eq!(s.post("/pair", &s.origin(), "", good.as_bytes()).0, 429);
    }

    #[test]
    fn websocket_requires_origin_and_token() {
        let s = Server::new();
        assert!(s.ws(None).is_none());
        assert!(s.ws(Some("http://evil.example")).is_none());
        let origin = format!("http://{}", s.host());

        let mut ws = s.ws(Some(&origin)).expect("upgrade");
        ws.send(Message::text(r#"{"t":"key","k":"up"}"#))
            .expect("send");
        assert!(text(&mut ws).contains("denied"));

        let mut ws = s.ws(Some(&origin)).expect("upgrade");
        let wrong = "0".repeat(64);
        ws.send(Message::text(format!(
            r#"{{"t":"auth","token":"{wrong}"}}"#
        )))
        .expect("send");
        assert!(text(&mut ws).contains("denied"));
        assert!(s.rx.try_recv().is_err());

        let mut ws = s.ws(Some(&origin)).expect("upgrade");
        ws.send(Message::text(format!(
            r#"{{"t":"auth","token":"{}"}}"#,
            s.token()
        )))
        .expect("send");
        assert!(text(&mut ws).contains("ok"));
        assert!(text(&mut ws).contains("field"));
        ws.send(Message::text(r#"{"t":"key","k":"ok"}"#))
            .expect("send");
        ws.send(Message::text(r#"{"t":"ping"}"#)).expect("send");
        assert!(text(&mut ws).contains("pong"));
        assert_eq!(s.rx.try_recv(), Ok(Remote::Key(Key::Ok)));
        assert_eq!(s.woken.load(Ordering::SeqCst), 1);
        // Outlives the handshake deadline once authenticated.
        std::thread::sleep(Duration::from_millis(1000));
        ws.send(Message::text(r#"{"t":"ping"}"#)).expect("send");
        assert!(text(&mut ws).contains("pong"));
        // An oversized message ends the connection.
        let _ = ws.send(Message::text("x".repeat(MAX_WS_MESSAGE * 2)));
        assert!(ws.read().is_err());
    }

    #[test]
    fn phones_learn_of_text_fields_on_the_tv() {
        let s = Server::new();
        let mut ws = s.ws(Some(&format!("http://{}", s.host()))).expect("socket");
        ws.send(Message::text(format!(
            r#"{{"t":"auth","token":"{}"}}"#,
            s.token()
        )))
        .expect("auth");
        assert!(text(&mut ws).contains("ok"));
        let (open, closed) = (
            r#"{"t":"field","open":true}"#,
            r#"{"t":"field","open":false}"#,
        );
        // The first tells a phone that was away that nothing is open.
        assert_eq!(text(&mut ws), closed);
        s.info.fields.app(true);
        assert_eq!(text(&mut ws), open);
        // An app's field keeps the keyboard up, whatever the home screen says.
        s.info.fields.home(false);
        s.info.fields.app(false);
        assert_eq!(text(&mut ws), closed);
        s.info.fields.home(true);
        assert_eq!(text(&mut ws), open);
    }

    #[test]
    fn the_screen_is_only_for_paired_devices_and_can_be_turned_off() {
        let s = Server::new();
        let origin = format!("http://{}", s.host());
        assert!(s.socket("live", None).is_none());
        let mut ws = s.socket("live", Some(&origin)).expect("upgrade");
        ws.send(Message::text("next")).expect("send");
        assert!(text(&mut ws).contains("denied"));

        let auth = format!(r#"{{"t":"auth","token":"{}"}}"#, s.token());
        let mut ws = s.socket("live", Some(&origin)).expect("upgrade");
        ws.send(Message::text(auth.clone())).expect("send");
        assert!(text(&mut ws).contains("ok"));
        ws.send(Message::text("next")).expect("send");
        let picture = ws.read().expect("picture").into_data();
        assert!(picture.starts_with(&[0xFF, 0xD8]));

        s.info.live_off.store(true, Ordering::SeqCst);
        ws.send(Message::text("next")).expect("send");
        assert!(text(&mut ws).contains("off"));
    }

    #[test]
    fn taps_name_a_place_on_the_screen() {
        let event = |text: &str| match parse_command(text) {
            Some(Command::Event(event)) => Some(event),
            _ => None,
        };
        assert_eq!(
            event(r#"{"t":"tap","x":0.5,"y":1,"b":"right"}"#),
            Some(Remote::Tap {
                x: 0.5,
                y: 1.0,
                button: Some(Button::Right)
            })
        );
        assert_eq!(
            event(r#"{"t":"tap","x":0,"y":0}"#),
            Some(Remote::Tap {
                x: 0.0,
                y: 0.0,
                button: None
            })
        );
        for bad in [
            r#"{"t":"tap","x":1.5,"y":0}"#,
            r#"{"t":"tap","x":-0.1,"y":0}"#,
            r#"{"t":"tap","y":0}"#,
            r#"{"t":"tap","x":0,"y":0,"b":"middle"}"#,
            r#"{"t":"tap","x":0,"y":0,"b":1}"#,
        ] {
            assert_eq!(event(bad), None, "{bad}");
        }
    }

    #[test]
    fn upload_checks_token_type_and_size() {
        let s = Server::new();
        let auth = format!("X-Rusty-Token: {}\r\n", s.token());
        let image = png(4, 3);
        assert_eq!(s.post("/wallpaper", &s.origin(), "", &image).0, 401);
        assert_eq!(s.post("/wallpaper", "", &auth, &image).0, 403);
        assert_eq!(s.post("/wallpaper", &s.origin(), &auth, b"<svg/>").0, 415);
        assert_eq!(
            s.post("/wallpaper", &s.origin(), &auth, &image[..20]).0,
            415
        );
        let huge = format!(
            "POST /wallpaper HTTP/1.1\r\nHost: {}\r\n{}{auth}Content-Length: {}\r\n\r\n",
            s.host(),
            s.origin(),
            MAX_UPLOAD + 1
        );
        assert_eq!(s.raw(&huge, b"").0, 413);
        assert!(s.rx.try_recv().is_err());

        assert_eq!(s.post("/wallpaper", &s.origin(), &auth, &image).0, 200);
        let path = s.dir.join("wallpaper.png");
        assert_eq!(s.rx.try_recv(), Ok(Remote::Wallpaper(path.clone())));
        assert_eq!(std::fs::read(path).expect("saved"), image);
        assert_eq!(
            save_wallpaper(&s.dir, &png(MAX_SIDE + 1, 1)),
            Err(SaveError::TooManyPixels)
        );
    }

    #[test]
    fn slow_requests_are_cut_off() {
        let s = Server::new();
        let mut stream = TcpStream::connect(s.host()).expect("connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("timeout");
        let start = Instant::now();
        for _ in 0..8 {
            if stream.write_all(b"G").is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let mut out = Vec::new();
        let _ = stream.read_to_end(&mut out);
        assert!(out.is_empty());
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn connections_per_ip_are_capped() {
        let s = Server::new();
        let get = format!("GET / HTTP/1.1\r\nHost: {}\r\n\r\n", s.host());
        let idle: Vec<TcpStream> = (0..MAX_PER_IP)
            .map(|_| TcpStream::connect(s.host()).expect("connect"))
            .collect();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(s.raw(&get, b"").0, 0, "over the cap: closed unanswered");
        // The silent ones hit the handshake deadline and free their slots.
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(s.raw(&get, b"").0, 200);
        drop(idle);
    }

    #[test]
    fn moves_to_the_next_port_when_busy() {
        let first = listen(Ipv4Addr::LOCALHOST, 0).expect("bind");
        let port = first.local_addr().expect("addr").port();
        let second = listen(Ipv4Addr::LOCALHOST, port).expect("bind");
        assert_ne!(second.local_addr().expect("addr").port(), port);
    }

    /// Manual check of the page: `RUSTY_TV_DEMO_PORT=8799 cargo test demo_server -- --ignored --nocapture`.
    /// Only prints what arrives; nothing is injected into the system.
    #[test]
    #[ignore]
    fn demo_server() {
        let port = std::env::var("RUSTY_TV_DEMO_PORT")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(8799);
        let dir = std::env::temp_dir().join("rusty-tv-demo");
        let (tx, rx) = channel();
        let info = start_with(
            Ipv4Addr::LOCALHOST,
            port,
            &dir,
            tx,
            Arc::new(|| {}),
            Timeouts::default(),
            Arc::default(),
        )
        .expect("start");
        println!("URL {} PIN {}", info.pair_url, info.pin);
        let end = Instant::now() + Duration::from_secs(600);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(event) => println!("GOT {event:?}"),
                Err(_) => break,
            }
        }
    }

    #[test]
    fn pairing_is_kept_until_forgotten_and_the_old_server_lets_go() {
        let mut old = Server::new();
        let again = |dir: &Path| {
            let token = load_or_create(dir, "token", is_token, random_token).expect("token");
            let pin = load_or_create(dir, "pin", is_pin, random_pin).expect("pin");
            (token, pin)
        };
        let first = again(&old.dir);
        assert_eq!(first, again(&old.dir));
        assert_eq!(first.1, old.info.pin);

        // A phone that is connected stops being listened to.
        let origin = format!("http://{}", old.host());
        let mut phone = old.ws(Some(&origin)).expect("connect");
        let auth = format!(r#"{{"t":"auth","token":"{}"}}"#, old.token());
        phone.send(Message::text(auth)).expect("auth");
        assert!(text(&mut phone).contains("ok"));
        stop(&old.info);
        assert!(old.info.stop.done.load(Ordering::SeqCst));
        let _ = phone.send(Message::text(r#"{"t":"key","k":"ok"}"#));
        assert!(old.rx.recv_timeout(Duration::from_millis(300)).is_err());

        forget_pairing(&old.dir).expect("forget");
        assert_ne!(first.0, again(&old.dir).0);
        old.woken = Arc::default();
    }

    #[test]
    fn a_paired_phone_can_send_a_file_and_nobody_else() {
        let server = Server::new();
        let host = server.host();
        let send = |token: &str| {
            let mut stream = TcpStream::connect(&host).expect("connect");
            let body = "hello";
            let request = format!(
                "POST /file HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\n\
                 X-Rusty-Token: {token}\r\nX-Rusty-Name: ..%2Fno%20te.txt\r\n\
                 Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(request.as_bytes()).expect("send");
            let mut reply = String::new();
            let _ = stream.read_to_string(&mut reply);
            reply
        };
        assert!(send(&"0".repeat(64)).starts_with("HTTP/1.1 401"));
        assert!(send(server.token()).starts_with("HTTP/1.1 200"));
        let saved = server.dir.join("inbox").join("no te.txt");
        assert_eq!(std::fs::read_to_string(saved).expect("saved"), "hello");
        let got = server.rx.recv_timeout(Duration::from_secs(2));
        assert!(matches!(got, Ok(Remote::File(_))));
    }
}
