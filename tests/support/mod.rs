// tests/support/mod.rs: Shared harness for the integration tests.
//
// Description:
// Creates a disposable PostgreSQL database and private directories for each
// test, runs the compiled application binary in its process roles, and
// provides a cookie-aware HTTP/1.1 client that can choose its source address.
// The tests read the PostgreSQL server from TEST_DATABASE_URL and fail when it
// is not configured.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

#![allow(dead_code)]

pub mod smtp;

use std::collections::BTreeMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpSocket;
use tokio::process::{Child, Command};
use tokio_postgres::{Client, NoTls, Row};

/// The password of every account that the tests provision.
pub const PASSWORD: &str = "integration password 1";
/// The session cookie name, which the framework derives from APP_NAME.
pub const SESSION_COOKIE: &str = "request_approval_reference_session";
/// The password of the fixed demo accounts.
pub const DEMO_PASSWORD: &str = "ReferenceDemo123!";

const BINARY: &str = env!("CARGO_BIN_EXE_laravel-rust-spa-reference");

static SEQUENCE: AtomicU32 = AtomicU32::new(0);

fn admin_url() -> String {
    std::env::var("TEST_DATABASE_URL").expect(
        "TEST_DATABASE_URL must identify a PostgreSQL 17 database using an account that has permission to create databases",
    )
}

fn unique(prefix: &str) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis();
    format!(
        "{prefix}_{}_{}_{}",
        std::process::id(),
        millis % 1_000_000_000,
        SEQUENCE.fetch_add(1, Ordering::SeqCst)
    )
}

async fn connect(url: &str) -> Client {
    let (client, connection) = tokio_postgres::connect(url, NoTls)
        .await
        .expect("connect to the test PostgreSQL server");
    tokio::spawn(async move {
        let _ = connection.await;
    });
    client
}

fn with_database(url: &str, database: &str) -> String {
    let (base, query) = match url.split_once('?') {
        Some((base, query)) => (base, format!("?{query}")),
        None => (url, String::new()),
    };
    let slash = base.rfind('/').expect("a database URL path");
    format!("{}/{database}{query}", &base[..slash])
}

/// Run SQL on the test server's administrative database.
pub async fn admin_execute(sql: &str) {
    connect(&admin_url())
        .await
        .batch_execute(sql)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error:?}"));
}

/// A disposable database on the test PostgreSQL server.
pub struct Database {
    pub name: String,
    pub url: String,
    client: Client,
}

impl Database {
    pub async fn create() -> Self {
        let admin = admin_url();
        let name = unique("reference_test");
        let client = connect(&admin).await;
        client
            .batch_execute(&format!("CREATE DATABASE {name}"))
            .await
            .expect("create a test database");
        let url = with_database(&admin, &name);
        let client = connect(&url).await;
        Self { name, url, client }
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// A separate connection, for example to hold locks in a transaction.
    pub async fn connection(&self) -> Client {
        connect(&self.url).await
    }

    pub async fn execute(&self, sql: &str) {
        self.client
            .batch_execute(sql)
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error:?}"));
    }

    pub async fn rows(&self, sql: &str) -> Vec<Row> {
        self.client
            .query(sql, &[])
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
    }

    pub async fn count(&self, sql: &str) -> i64 {
        self.client
            .query_one(sql, &[])
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
            .get(0)
    }

    pub async fn text(&self, sql: &str) -> Option<String> {
        self.client
            .query_one(sql, &[])
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
            .get(0)
    }

    pub async fn id(&self, sql: &str) -> i64 {
        self.client
            .query_one(sql, &[])
            .await
            .unwrap_or_else(|error| panic!("{sql}: {error}"))
            .get(0)
    }
}

/// A private directory removed when the test ends.
pub struct Directory {
    pub path: PathBuf,
}

impl Directory {
    pub fn create(prefix: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
        let path = base.join(unique(prefix));
        std::fs::create_dir_all(&path).expect("create a test directory");
        Self { path }
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// The runtime mode of an application instance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Demo,
    Deployment,
}

/// One configured application with its own database and private storage.
pub struct Instance {
    pub db: Database,
    pub env: BTreeMap<String, String>,
    pub storage: Directory,
    pub capture: Directory,
    pub port: u16,
    pub mode: Mode,
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind a port");
    listener.local_addr().unwrap().port()
}

/// A generated application key, formatted as the framework expects.
fn app_key() -> String {
    let mut bytes = [0_u8; 32];
    let mut state = Sha256::new();
    state.update(unique("key").as_bytes());
    state.update(std::process::id().to_le_bytes());
    bytes.copy_from_slice(&state.finalize()[..32]);
    format!("base64:{}", base64(&bytes))
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

impl Instance {
    /// A demo instance with a migrated database and the demo accounts.
    pub async fn demo() -> Self {
        let instance = Self::configure(Mode::Demo, &[]).await;
        instance.migrate().await;
        instance.run_ok(&["reference:seed-demo"]).await;
        instance
    }

    /// A deployment instance with a migrated database and one account for
    /// each role, trusting the given ingress peers.
    pub async fn deployment(trusted_proxies: &str) -> Self {
        let instance = Self::configure(
            Mode::Deployment,
            &[("REFERENCE_TRUSTED_PROXIES", trusted_proxies)],
        )
        .await;
        instance.migrate().await;
        instance.provision_deployment_accounts().await;
        instance
    }

    /// An instance with configuration only, before migrations.
    pub async fn configure(mode: Mode, overrides: &[(&str, &str)]) -> Self {
        let db = Database::create().await;
        let storage = Directory::create("private");
        let capture = Directory::create("capture");
        let port = free_port();

        let mut env = BTreeMap::new();
        let mut set = |key: &str, value: &str| {
            env.insert(key.to_owned(), value.to_owned());
        };
        set("APP_NAME", "Request Approval Reference");
        set("APP_ENV", "production");
        set("APP_DEBUG", "false");
        set("APP_KEY", &app_key());
        set("DB_CONNECTION", "postgres");
        set("DATABASE_URL", &db.url);
        set("SESSION_DRIVER", "database");
        set("SESSION_LIFETIME", "120");
        set("SESSION_ENCRYPT", "true");
        set("SESSION_SAME_SITE", "lax");
        set("CACHE_STORE", "database");
        set("QUEUE_CONNECTION", "database");
        set("MAIL_FROM_ADDRESS", "reference@example.test");
        set("MAIL_FROM_NAME", "Reference Application");
        set("LOG_LEVEL", "info");
        set(
            "REFERENCE_PRIVATE_STORAGE_ROOT",
            storage.path.to_str().unwrap(),
        );
        match mode {
            Mode::Demo => {
                set("APP_MODE", "demo");
                set("APP_URL", &format!("http://127.0.0.1:{port}"));
                set("SESSION_SECURE_COOKIE", "false");
                set("MAIL_MAILER", "capture");
                set(
                    "REFERENCE_MAIL_CAPTURE_ROOT",
                    capture.path.to_str().unwrap(),
                );
            }
            Mode::Deployment => {
                set("APP_MODE", "deployment");
                set("APP_URL", "https://reference.example.test");
                set("SESSION_SECURE_COOKIE", "true");
                set("MAIL_MAILER", "smtp");
                set("REFERENCE_SMTP_HOST", "localhost");
                set("REFERENCE_SMTP_PORT", "2525");
                set("REFERENCE_SMTP_TLS", "starttls");
            }
        }
        for (key, value) in overrides {
            set(key, value);
        }

        Self {
            db,
            env,
            storage,
            capture,
            port,
            mode,
        }
    }

    /// Reconnect the test's own database client, for example after the
    /// test terminated the database's connections.
    pub async fn reconnect(mut self) -> Self {
        self.db.client = connect(&self.db.url).await;
        self
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.env.insert(key.to_owned(), value.to_owned());
    }

    pub fn unset(&mut self, key: &str) {
        self.env.remove(key);
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(BINARY);
        command
            .args(args)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .envs(&self.env)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .stdin(Stdio::null())
            .kill_on_drop(true);
        command
    }

    /// Run the binary with the arguments and wait for it to finish.
    pub async fn run(&self, args: &[&str]) -> Output {
        tokio::time::timeout(Duration::from_secs(120), self.command(args).output())
            .await
            .unwrap_or_else(|_| panic!("{args:?} did not finish"))
            .expect("run the application binary")
    }

    /// Run the binary, require exit status 0, and return its output.
    pub async fn run_ok(&self, args: &[&str]) -> String {
        let output = self.run(args).await;
        assert!(
            output.status.success(),
            "{args:?} failed with {:?}: {}{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    }

    /// Run the binary with the given standard input.
    pub async fn run_with_input(&self, args: &[&str], input: &str) -> Output {
        let mut command = self.command(args);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("spawn the application binary");
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).await.unwrap();
        drop(stdin);
        tokio::time::timeout(Duration::from_secs(60), child.wait_with_output())
            .await
            .expect("the command finished")
            .expect("wait for the application binary")
    }

    pub async fn migrate(&self) {
        self.run_ok(&["migrate", "--force"]).await;
    }

    pub async fn provision_deployment_accounts(&self) {
        for (email, name, role) in [
            ("requester@reference.test", "Rita Requester", "REQUESTER"),
            ("approver@reference.test", "Alan Approver", "APPROVER"),
            (
                "administrator@reference.test",
                "Ada Administrator",
                "ADMINISTRATOR",
            ),
        ] {
            let output = self
                .run_with_input(
                    &[
                        "reference:create-user",
                        "--email",
                        email,
                        "--name",
                        name,
                        "--role",
                        role,
                    ],
                    &format!("{PASSWORD}\n"),
                )
                .await;
            assert!(
                output.status.success(),
                "create-user failed: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    /// Start the web process on the instance's port and wait until it accepts
    /// requests.
    pub async fn web(&self) -> Process {
        self.web_on(IpAddr::V4(Ipv4Addr::LOCALHOST)).await
    }

    pub async fn web_on(&self, host: IpAddr) -> Process {
        let host_text = host.to_string();
        let port = self.port.to_string();
        let mut command = self.command(&["serve", "--host", &host_text, "--port", &port]);
        command.stdout(Stdio::null()).stderr(Stdio::piped());
        let child = command.spawn().expect("start the web role");
        Self::listening(child, SocketAddr::new(host, self.port)).await
    }

    /// Start the web process with its standard output and standard error
    /// captured in separate files.
    pub async fn web_separated(&self, stdout: &Path, stderr: &Path) -> Process {
        let port = self.port.to_string();
        let child = self.spawn_separated(
            &["serve", "--host", "127.0.0.1", "--port", &port],
            stdout,
            stderr,
        );
        Self::listening(
            child,
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port),
        )
        .await
    }

    async fn listening(child: Child, address: SocketAddr) -> Process {
        let process = Process { child, address };
        for _ in 0..200 {
            if tokio::net::TcpStream::connect(process.address)
                .await
                .is_ok()
            {
                return process;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the web role did not start listening");
    }

    /// Start a long-lived role, such as `queue:work` or `schedule:work`.
    pub fn spawn(&self, args: &[&str]) -> Child {
        let mut command = self.command(args);
        command.stdout(Stdio::null()).stderr(Stdio::null());
        command.spawn().expect("start a process role")
    }

    /// Capture a long-lived role's logs for test assertions.
    pub fn spawn_logged(&self, args: &[&str], path: &Path) -> Child {
        let log = std::fs::File::create(path).expect("create the process log");
        self.command(args)
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .expect("start a process role with logging")
    }

    /// Start a long-lived role with its standard output and standard error
    /// captured in separate files.
    pub fn spawn_separated(&self, args: &[&str], stdout: &Path, stderr: &Path) -> Child {
        let stdout = std::fs::File::create(stdout).expect("create the standard output log");
        let stderr = std::fs::File::create(stderr).expect("create the standard error log");
        self.command(args)
            .stdout(stdout)
            .stderr(stderr)
            .spawn()
            .expect("start a process role with separate logs")
    }

    /// Process the queued jobs that exist now, then stop.
    pub async fn work_queue(&self) -> String {
        self.run_ok(&["queue:work", "--stop-when-empty"]).await
    }

    /// The host name that HTTP requests use.
    pub fn host(&self) -> String {
        match self.mode {
            Mode::Demo => format!("127.0.0.1:{}", self.port),
            Mode::Deployment => "reference.example.test".to_owned(),
        }
    }

    pub fn client(&self, web: &Process) -> HttpClient {
        HttpClient::new(web.address, self.host())
    }

    pub async fn user_id(&self, email: &str) -> i64 {
        self.db
            .id(&format!("SELECT id FROM users WHERE email = '{email}'"))
            .await
    }
}

/// A running process role.
pub struct Process {
    pub child: Child,
    pub address: SocketAddr,
}

impl Process {
    pub async fn stop(mut self) {
        let _ = self.child.kill().await;
    }
}

/// One HTTP response.
#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    pub fn location(&self) -> &str {
        self.header("location").unwrap_or_default()
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|error| panic!("{error}: {}", self.text()))
    }

    /// The Inertia page of an Inertia response or an initial HTML document.
    pub fn page(&self) -> Value {
        if self.header("x-inertia").is_some() {
            return self.json();
        }
        let text = self.text();
        let start = text
            .find(r#"<script data-page="app" type="application/json">"#)
            .unwrap_or_else(|| panic!("no initial page in {text}"));
        let rest = &text[start..];
        let open = rest.find('>').unwrap() + 1;
        let close = rest.find("</script>").unwrap();
        serde_json::from_str(&rest[open..close]).expect("an initial page")
    }

    pub fn assert_status(&self, status: u16) -> &Self {
        assert_eq!(
            self.status,
            status,
            "unexpected status, body: {}",
            self.text().chars().take(600).collect::<String>()
        );
        self
    }
}

/// A cookie-aware HTTP/1.1 client for one application instance.
pub struct HttpClient {
    pub server: SocketAddr,
    pub host: String,
    pub source: Option<IpAddr>,
    pub cookies: BTreeMap<String, String>,
    pub version: Option<String>,
    pub csrf: bool,
}

/// A request body.
pub enum Body {
    Empty,
    Form(Vec<(String, String)>),
    Json(Value),
    Multipart(Vec<Part>),
    Raw(String, Vec<u8>),
}

/// One multipart part.
pub struct Part {
    pub name: String,
    pub filename: Option<String>,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

impl Part {
    pub fn text(name: &str, value: &str) -> Self {
        Self {
            name: name.to_owned(),
            filename: None,
            content_type: None,
            bytes: value.as_bytes().to_vec(),
        }
    }

    pub fn file(name: &str, filename: &str, content_type: &str, bytes: &[u8]) -> Self {
        Self {
            name: name.to_owned(),
            filename: Some(filename.to_owned()),
            content_type: Some(content_type.to_owned()),
            bytes: bytes.to_vec(),
        }
    }
}

pub fn form(fields: &[(&str, &str)]) -> Body {
    Body::Form(
        fields
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect(),
    )
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Ok(byte) = u8::from_str_radix(&value[index + 1..index + 3], 16)
        {
            out.push(byte);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).unwrap()
}

fn form_encode(fields: &[(String, String)]) -> String {
    fn encode(value: &str) -> String {
        let mut out = String::new();
        for byte in value.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char);
                }
                b' ' => out.push('+'),
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }
    fields
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

impl HttpClient {
    pub fn new(server: SocketAddr, host: String) -> Self {
        Self {
            server,
            host,
            source: None,
            cookies: BTreeMap::new(),
            version: None,
            csrf: true,
        }
    }

    /// Connect from the given local source address.
    pub fn with_source(mut self, source: IpAddr) -> Self {
        self.source = Some(source);
        self
    }

    pub fn has_cookie(&self, name: &str) -> bool {
        self.cookies.contains_key(name)
    }

    pub async fn get(&mut self, path: &str) -> Response {
        self.send("GET", path, &[], Body::Empty).await
    }

    pub async fn post(&mut self, path: &str, body: Body) -> Response {
        self.send("POST", path, &[], body).await
    }

    /// An Inertia visit, as the client adapter sends it.
    pub async fn visit(&mut self, method: &str, path: &str, body: Body) -> Response {
        if self.version.is_none() {
            let probe = self.send("GET", "/login", &[], Body::Empty).await;
            assert!(probe.status == 200 || probe.status == 302);
        }
        let version = self.version.clone().unwrap_or_default();
        let headers = [
            ("X-Inertia", "true".to_owned()),
            ("X-Inertia-Version", version),
            ("X-Requested-With", "XMLHttpRequest".to_owned()),
            ("Accept", "text/html, application/xhtml+xml".to_owned()),
        ];
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        self.send(method, path, &headers, body).await
    }

    pub async fn send(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Body,
    ) -> Response {
        let (content_type, bytes) = match body {
            Body::Empty => (None, Vec::new()),
            Body::Form(fields) => (
                Some("application/x-www-form-urlencoded".to_owned()),
                form_encode(&fields).into_bytes(),
            ),
            Body::Json(value) => (
                Some("application/json".to_owned()),
                serde_json::to_vec(&value).unwrap(),
            ),
            Body::Multipart(parts) => {
                let boundary = "----referenceBoundary7MA4YWxkTrZu0gW";
                let mut bytes = Vec::new();
                for part in parts {
                    bytes.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                    let mut disposition = format!("form-data; name=\"{}\"", part.name);
                    if let Some(filename) = &part.filename {
                        disposition.push_str(&format!("; filename=\"{filename}\""));
                    }
                    bytes.extend_from_slice(
                        format!("Content-Disposition: {disposition}\r\n").as_bytes(),
                    );
                    if let Some(content_type) = &part.content_type {
                        bytes.extend_from_slice(
                            format!("Content-Type: {content_type}\r\n").as_bytes(),
                        );
                    }
                    bytes.extend_from_slice(b"\r\n");
                    bytes.extend_from_slice(&part.bytes);
                    bytes.extend_from_slice(b"\r\n");
                }
                bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
                (
                    Some(format!("multipart/form-data; boundary={boundary}")),
                    bytes,
                )
            }
            Body::Raw(content_type, bytes) => (Some(content_type), bytes),
        };

        let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\n", self.host);
        request.push_str("Connection: close\r\n");
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if !self.cookies.is_empty() {
            let cookies = self
                .cookies
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; ");
            request.push_str(&format!("Cookie: {cookies}\r\n"));
        }
        let mutating = !matches!(method, "GET" | "HEAD" | "OPTIONS");
        if mutating
            && self.csrf
            && let Some(token) = self.cookies.get("XSRF-TOKEN")
        {
            request.push_str(&format!("X-XSRF-TOKEN: {}\r\n", percent_decode(token)));
        }
        if let Some(content_type) = content_type {
            request.push_str(&format!("Content-Type: {content_type}\r\n"));
        }
        if mutating || !bytes.is_empty() {
            request.push_str(&format!("Content-Length: {}\r\n", bytes.len()));
        }
        request.push_str("\r\n");

        let response = self.exchange(request.into_bytes(), bytes).await;
        for (name, value) in &response.headers {
            if name.eq_ignore_ascii_case("set-cookie") {
                self.store_cookie(value);
            }
        }
        if let Some(version) = response.header("x-inertia-version") {
            self.version = Some(version.to_owned());
        } else if response.status == 200
            && response
                .header("content-type")
                .is_some_and(|value| value.starts_with("text/html"))
            && response.text().contains(r#"data-page="app""#)
        {
            self.version = response.page()["version"].as_str().map(str::to_owned);
        }
        response
    }

    fn store_cookie(&mut self, header: &str) {
        let mut parts = header.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.trim().split_once('=')) else {
            return;
        };
        let expired = parts.any(|attribute| {
            let attribute = attribute.trim().to_ascii_lowercase();
            attribute == "max-age=0" || attribute.starts_with("max-age=-")
        });
        if expired || value.is_empty() {
            self.cookies.remove(name);
        } else {
            self.cookies.insert(name.to_owned(), value.to_owned());
        }
    }

    async fn exchange(&self, head: Vec<u8>, body: Vec<u8>) -> Response {
        let socket = TcpSocket::new_v4().expect("create a socket");
        if let Some(source) = self.source {
            socket
                .bind(SocketAddr::new(source, 0))
                .expect("bind the source address");
        }
        let mut stream = socket.connect(self.server).await.expect("connect");
        stream.write_all(&head).await.expect("send the request");
        // A server may answer and close before reading a rejected body.
        let _ = stream.write_all(&body).await;
        let mut raw = Vec::new();
        tokio::time::timeout(Duration::from_secs(60), stream.read_to_end(&mut raw))
            .await
            .expect("the response arrived")
            .expect("read the response");
        parse_response(&raw)
    }
}

fn parse_response(raw: &[u8]) -> Response {
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("incomplete response: {}", String::from_utf8_lossy(raw)));
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .expect("a status line");
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
        .collect();
    let mut body = raw[split + 4..].to_vec();
    let chunked = headers.iter().any(|(name, value)| {
        name.eq_ignore_ascii_case("transfer-encoding") && value.eq_ignore_ascii_case("chunked")
    });
    if chunked {
        body = dechunk(&body);
    }
    Response {
        status,
        headers,
        body,
    }
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(end) = data.windows(2).position(|window| window == b"\r\n") {
        let size_text = String::from_utf8_lossy(&data[..end]);
        let size =
            usize::from_str_radix(size_text.split(';').next().unwrap().trim(), 16).unwrap_or(0);
        data = &data[end + 2..];
        if size == 0 {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
    out
}

/// Sign in through the browser route and return the response.
pub async fn sign_in(client: &mut HttpClient, email: &str, password: &str) -> Response {
    client
        .visit(
            "POST",
            "/login",
            Body::Json(serde_json::json!({ "email": email, "password": password })),
        )
        .await
}

/// The framework cache key of the native sign-in limiter for an email address
/// and client address.
pub fn limiter_cache_key(email: &str, ip: &str) -> String {
    let key = format!("sign-in|{email}|{ip}");
    format!(
        "rate_limit:{}",
        hex::encode(&Sha256::digest(key.as_bytes())[..16])
    )
}

/// Wait until the condition holds or the timeout passes.
pub async fn eventually<F, Fut>(timeout: Duration, mut condition: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let deadline = tokio::time::Instant::now() + timeout;
    loop {
        if condition().await {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The bytes of a minimal valid file of each accepted type.
pub fn pdf() -> Vec<u8> {
    b"%PDF-1.7\n1 0 obj\n<< >>\nendobj\ntrailer\n<< >>\n%%EOF\n".to_vec()
}

pub fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 13]);
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    bytes.extend_from_slice(&[0x90, 0x77, 0x53, 0xde]);
    bytes
}

pub fn jpeg() -> Vec<u8> {
    vec![
        0xff, 0xd8, 0xff, 0xe0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 0xff, 0xd9,
    ]
}

/// The files of the private storage root, relative to it.
pub fn stored_files(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                out.push(path.strip_prefix(base).unwrap().display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// Create a draft through the browser route and return its ID.
pub async fn create_request(client: &mut HttpClient, title: &str, description: &str) -> i64 {
    let response = client
        .visit(
            "POST",
            "/requests",
            Body::Json(serde_json::json!({ "title": title, "description": description })),
        )
        .await;
    response.assert_status(303);
    response
        .location()
        .strip_prefix("/requests/")
        .and_then(|id| id.parse().ok())
        .unwrap_or_else(|| panic!("unexpected location {}", response.location()))
}

/// The Requests/Show page of a request.
pub async fn detail(client: &mut HttpClient, id: i64) -> Value {
    let response = client
        .visit("GET", &format!("/requests/{id}"), Body::Empty)
        .await;
    response.assert_status(200);
    let page = response.page();
    assert_eq!(page["component"], "Requests/Show");
    page
}

/// The current revision of a request, as its detail page shows it.
pub async fn revision(client: &mut HttpClient, id: i64) -> String {
    detail(client, id).await["props"]["request"]["revision"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Send a JSON request that changes application state in the same manner as an
/// Inertia form.
pub async fn mutate(client: &mut HttpClient, method: &str, path: &str, body: Value) -> Response {
    client.visit(method, path, Body::Json(body)).await
}

/// The one-time feedback that the next page shows.
pub async fn feedback(client: &mut HttpClient, path: &str) -> Value {
    let response = client.visit("GET", path, Body::Empty).await;
    response.page()["flash"]["feedback"].clone()
}

/// Provision one more deployment account and return its ID.
pub async fn provision(instance: &Instance, email: &str, name: &str, role: &str) -> i64 {
    let output = instance
        .run_with_input(
            &[
                "reference:create-user",
                "--email",
                email,
                "--name",
                name,
                "--role",
                role,
            ],
            &format!("{PASSWORD}\n"),
        )
        .await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    instance.user_id(email).await
}

/// A signed-in client for a deployment account.
pub async fn signed_in(instance: &Instance, web: &Process, email: &str) -> HttpClient {
    let mut client = instance.client(web);
    let password = match instance.mode {
        Mode::Demo => DEMO_PASSWORD,
        Mode::Deployment => PASSWORD,
    };
    let response = sign_in(&mut client, email, password).await;
    response.assert_status(303);
    assert_eq!(response.location(), "/requests");
    client
}
