//! Google Drive: signing in, and the few calls that a backup needs.
//!
//! JobView asks only for `drive.file`: it can see the files it made, and nothing else in the user's Drive. The user
//! signs in in their own browser, which hands over a code on this computer (RFC 8252, with PKCE). What lets JobView
//! back in later is in the system's keychain, never in a file.
//!
//! All files are directly in one Drive folder, `JobView`. Their path in the backup is their name, and in
//! `appProperties`, so that renaming or moving them in Drive does no harm.

use crate::place::{Place, Res, io};
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD as BASE64;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ureq::http::{Request, Response};
use ureq::{Agent, Body};

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";
const PATIENCE: Duration = Duration::from_secs(300);
const AWAY: &str = "Google Drive can't be reached. What you record is saved there once you are online.";
const SIGN_IN: &str = "JobView isn't signed in to Google Drive. Sign in again.";

struct Servers {
    consent: String,
    tokens: String,
    revoke: String,
    api: String,
}

/// Where what lets JobView back in is kept.
enum Safe {
    Keychain(String),
    #[cfg(test)]
    Memory(Mutex<Option<String>>),
}

impl Safe {
    fn entry(name: &str) -> Res<keyring::Entry> {
        keyring::Entry::new("io.github.danielfoord.jobview", name).map_err(|e| format!("The keychain can't be used: {e}"))
    }

    fn get(&self) -> Res<Option<String>> {
        match self {
            Self::Keychain(name) => match Self::entry(name)?.get_password() {
                Ok(token) => Ok(Some(token)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(format!("The keychain didn't let JobView in: {e}")),
            },
            #[cfg(test)]
            Self::Memory(token) => Ok(token.lock().unwrap().clone()),
        }
    }

    fn set(&self, token: Option<&str>) -> Res<()> {
        match self {
            Self::Keychain(name) => {
                let entry = Self::entry(name)?;
                match token.map_or_else(|| entry.delete_credential(), |t| entry.set_password(t)) {
                    Ok(()) => Ok(()),
                    Err(keyring::Error::NoEntry) if token.is_none() => Ok(()),
                    Err(e) => Err(format!("The keychain didn't take the sign-in: {e}")),
                }
            }
            #[cfg(test)]
            Self::Memory(kept) => {
                *kept.lock().unwrap() = token.map(Into::into);
                Ok(())
            }
        }
    }
}

/// How Google knows the app: a client of the type "Desktop app". Its secret isn't one, says Google: every copy has it.
struct Client {
    id: String,
    secret: String,
}

struct Remote {
    id: String,
    size: u64,
    sum: String,
}

#[derive(Default)]
struct Kept {
    /// Lets JobView in for an hour.
    access: Option<(String, Instant)>,
    folder: Option<String>,
    files: HashMap<String, Remote>,
    /// The newest copy as last read, with its checksum: it is looked at often.
    latest: Option<(String, Vec<u8>)>,
}

pub struct Google {
    servers: Servers,
    safe: Safe,
    client_file: PathBuf,
    agent: Agent,
    kept: Mutex<Kept>,
}

fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn decode(text: &str) -> String {
    let (mut out, mut rest) = (Vec::new(), text.as_bytes());
    while let [first, more @ ..] = rest {
        let hex = (*first == b'%').then(|| more.get(..2)).flatten().and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        out.push(hex.unwrap_or(if *first == b'+' { b' ' } else { *first }));
        rest = if hex.is_some() { &more[2..] } else { more };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn form(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(k, v)| format!("{k}={}", encode(v))).collect::<Vec<_>>().join("&")
}

fn random() -> Res<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(BASE64.encode(bytes))
}

fn read_client(text: &str) -> Res<Client> {
    #[derive(Deserialize)]
    struct Installed {
        client_id: String,
        #[serde(default)]
        client_secret: String,
    }
    #[derive(Deserialize)]
    struct Download {
        installed: Option<Installed>,
    }
    let installed = serde_json::from_str::<Download>(text).ok().and_then(|d| d.installed);
    let c = installed.ok_or("That isn't the file of a Google client of the type \"Desktop app\".")?;
    Ok(Client { id: c.client_id, secret: c.client_secret })
}

impl Google {
    /// `db`: the database. The client's file is next to it, and each database has a sign-in of its own.
    pub fn new(db: &Path) -> Self {
        let servers = Servers {
            consent: "https://accounts.google.com/o/oauth2/v2/auth".into(),
            tokens: "https://oauth2.googleapis.com/token".into(),
            revoke: "https://oauth2.googleapis.com/revoke".into(),
            api: "https://www.googleapis.com".into(),
        };
        Self::with(db, servers, Safe::Keychain(format!("google-drive:{}", db.display())))
    }

    fn with(db: &Path, servers: Servers, safe: Safe) -> Self {
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_per_read(Some(Duration::from_secs(60)))
            .timeout_per_write(Some(Duration::from_secs(60)))
            .user_agent("jobview")
            .build();
        Self { servers, safe, client_file: db.with_file_name("google-client.json"), agent: config.into(), kept: Mutex::default() }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The user's own if there is one, else the one this program was built with.
    fn client(&self) -> Res<Client> {
        if let Ok(text) = fs::read_to_string(&self.client_file) {
            return read_client(&text);
        }
        let built_in = option_env!("JOBVIEW_GOOGLE_CLIENT_ID").filter(|id| !id.is_empty());
        let id = built_in.ok_or("This JobView has no Google client yet. The README says how to make one.")?;
        Ok(Client { id: id.into(), secret: option_env!("JOBVIEW_GOOGLE_CLIENT_SECRET").unwrap_or_default().into() })
    }

    pub fn has_client(&self) -> bool {
        self.client().is_ok()
    }

    /// Takes on the file that Google gives when a client is made.
    pub fn set_client(&self, file: &Path) -> Res<()> {
        let text = fs::read_to_string(file).map_err(io(file))?;
        read_client(&text)?;
        fs::write(&self.client_file, text).map_err(io(&self.client_file))
    }

    /// Waits until the user has signed in, in the browser that `open` shows a page in.
    pub fn sign_in(&self, open: impl FnOnce(&str) -> Res<()>) -> Res<()> {
        let client = self.client()?;
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
        let back = format!("http://127.0.0.1:{}", listener.local_addr().map_err(|e| e.to_string())?.port());
        let (state, verifier) = (random()?, random()?);
        let challenge = BASE64.encode(Sha256::digest(verifier.as_bytes()));
        let asked = form(&[
            ("client_id", &client.id),
            ("redirect_uri", &back),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ]);
        open(&format!("{}?{asked}", self.servers.consent))?;
        let code = wait_for_code(&listener, &state)?;
        let mut fields = vec![("client_id", client.id.as_str()), ("code", &code), ("code_verifier", &verifier), ("grant_type", "authorization_code"), ("redirect_uri", &back)];
        if !client.secret.is_empty() {
            fields.push(("client_secret", &client.secret));
        }
        let answer = self.token(&fields)?;
        // The user can leave the box for Drive unticked.
        if !answer["scope"].as_str().unwrap_or_default().split(' ').any(|s| s == SCOPE) {
            return Err("Google Drive wasn't ticked. Sign in again and allow JobView its own files there.".into());
        }
        self.safe.set(Some(answer["refresh_token"].as_str().ok_or("Google didn't let JobView stay signed in.")?))?;
        *self.kept() = Kept::default();
        self.keep_access(&answer);
        Ok(())
    }

    /// Google forgets the sign-in too, if it can be reached.
    pub fn sign_out(&self) -> Res<()> {
        if let Some(token) = self.safe.get()? {
            let _ = self.agent.post(&self.servers.revoke).content_type("application/x-www-form-urlencoded").send(form(&[("token", &token)]));
        }
        *self.kept() = Kept::default();
        self.safe.set(None)
    }

    fn token(&self, fields: &[(&str, &str)]) -> Res<Value> {
        let mut answer = self.agent.post(&self.servers.tokens).content_type("application/x-www-form-urlencoded").send(form(fields)).map_err(|_| AWAY)?;
        let body: Value = serde_json::from_str(&answer.body_mut().read_to_string().map_err(|_| AWAY)?).unwrap_or_default();
        match body["error"].as_str() {
            None if answer.status().is_success() => Ok(body),
            Some("invalid_grant") => Err(SIGN_IN.into()),
            error => Err(format!("Google refused the sign-in: {} {}", error.unwrap_or(answer.status().as_str()), body["error_description"].as_str().unwrap_or_default())),
        }
    }

    fn keep_access(&self, answer: &Value) -> String {
        let access = answer["access_token"].as_str().unwrap_or_default().to_string();
        let life = Duration::from_secs(answer["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60));
        self.kept().access = Some((access.clone(), Instant::now() + life));
        access
    }

    fn access(&self) -> Res<String> {
        if let Some((access, _)) = self.kept().access.as_ref().filter(|(_, until)| *until > Instant::now()) {
            return Ok(access.clone());
        }
        let refresh = self.safe.get()?.ok_or(SIGN_IN)?;
        let client = self.client()?;
        let mut fields = vec![("client_id", client.id.as_str()), ("grant_type", "refresh_token"), ("refresh_token", &refresh)];
        if !client.secret.is_empty() {
            fields.push(("client_secret", &client.secret));
        }
        let answer = self.token(&fields)?;
        Ok(self.keep_access(&answer))
    }

    /// `body`: its type and content.
    fn call(&self, method: &str, url: &str, body: Option<(&str, &[u8])>) -> Res<Response<Body>> {
        for last in [false, true] {
            let ask = Request::builder().method(method).uri(url).header("Authorization", format!("Bearer {}", self.access()?));
            let answer = match body {
                Some((kind, bytes)) => self.agent.run(ask.header("Content-Type", kind).body(bytes).map_err(|e| e.to_string())?),
                None => self.agent.run(ask.body(()).map_err(|e| e.to_string())?),
            };
            let mut answer = answer.map_err(|_| AWAY)?;
            if answer.status().is_success() {
                return Ok(answer);
            }
            if answer.status() == 401 && !last {
                self.kept().access = None;
                continue;
            }
            let told: Value = answer.body_mut().read_to_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            return Err(match told["error"]["errors"][0]["reason"].as_str() {
                Some("storageQuotaExceeded") => "Your Google Drive is full, so the backup can't be saved. Make space there.".into(),
                _ => format!("Google Drive refused: {} {}", answer.status().as_u16(), told["error"]["message"].as_str().unwrap_or_default()),
            });
        }
        Err(SIGN_IN.into())
    }

    fn ask(&self, method: &str, url: &str, body: Option<Value>) -> Res<Value> {
        let body = body.map(|b| b.to_string());
        let mut answer = self.call(method, url, body.as_ref().map(|b| ("application/json; charset=UTF-8", b.as_bytes())))?;
        let text = answer.body_mut().read_to_string().map_err(|_| AWAY)?;
        if text.is_empty() { Ok(Value::Null) } else { serde_json::from_str(&text).map_err(|e| format!("Google Drive answered something odd: {e}")) }
    }

    /// Everything JobView made there that isn't in the bin, newest first.
    fn list(&self, what: &str) -> Res<Vec<Value>> {
        let (mut all, mut page) = (Vec::new(), String::new());
        loop {
            let q = encode(&format!("appProperties has {{ key='jobview' and value='{what}' }} and trashed = false"));
            let fields = encode("nextPageToken,files(id,size,md5Checksum,appProperties)");
            let mut answer =
                self.ask("GET", &format!("{}/drive/v3/files?q={q}&fields={fields}&orderBy=modifiedTime%20desc&pageSize=1000&pageToken={page}", self.servers.api), None)?;
            if let Value::Array(files) = answer["files"].take() {
                all.extend(files);
            }
            match answer["nextPageToken"].as_str() {
                Some(next) => page = encode(next),
                None => return Ok(all),
            }
        }
    }

    fn folder(&self) -> Res<String> {
        if let Some(folder) = self.kept().folder.clone() {
            return Ok(folder);
        }
        let known = self.list("folder")?.first().and_then(|f| f["id"].as_str().map(str::to_string));
        let id = match known {
            Some(id) => id,
            None => {
                let new = json!({ "name": "JobView", "mimeType": "application/vnd.google-apps.folder", "appProperties": { "jobview": "folder" } });
                let made = self.ask("POST", &format!("{}/drive/v3/files?fields=id", self.servers.api), Some(new))?;
                made["id"].as_str().ok_or("Google Drive made no folder.")?.to_string()
            }
        };
        self.kept().folder = Some(id.clone());
        Ok(id)
    }

    fn id(&self, name: &str) -> Res<String> {
        self.kept().files.get(name).map(|f| f.id.clone()).ok_or(format!("{name} isn't in Google Drive any more."))
    }
}

impl Place for Google {
    fn files(&self) -> Res<HashMap<String, u64>> {
        let mut files = HashMap::new();
        for f in self.list("file")? {
            let (Some(name), Some(id)) = (f["appProperties"]["path"].as_str(), f["id"].as_str()) else { continue };
            let size = f["size"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
            // Two computers can have made the same one at once. The newest counts.
            files.entry(name.to_string()).or_insert(Remote { id: id.into(), size, sum: f["md5Checksum"].as_str().unwrap_or_default().into() });
        }
        let sizes = files.iter().map(|(name, f)| (name.clone(), f.size)).collect();
        let mut kept = self.kept();
        kept.files = files;
        // The user may have put it in the bin since.
        kept.folder = None;
        Ok(sizes)
    }

    fn fetch(&self, name: &str, to: &Path) -> Res<()> {
        let id = self.id(name)?;
        let latest = name == "jobview.db";
        let sum = self.kept().files.get(name).map(|f| f.sum.clone()).unwrap_or_default();
        if let Some((_, bytes)) = self.kept().latest.as_ref().filter(|(known, _)| latest && !sum.is_empty() && *known == sum) {
            return fs::write(to, bytes).map_err(io(to));
        }
        let mut from = self.call("GET", &format!("{}/drive/v3/files/{id}?alt=media", self.servers.api), None)?.into_body().into_reader();
        let mut file = fs::File::create(to).map_err(io(to))?;
        std::io::copy(&mut from, &mut file).map_err(|_| AWAY)?;
        if latest {
            self.kept().latest = Some((sum, fs::read(to).map_err(io(to))?));
        }
        Ok(())
    }

    fn store(&self, from: &Path, name: &str) -> Res<()> {
        let bytes = fs::read(from).map_err(io(from))?;
        let known = self.id(name).ok();
        let fields = "uploadType=resumable&fields=id,size,md5Checksum";
        let begun = match &known {
            Some(id) => self.call("PATCH", &format!("{}/upload/drive/v3/files/{id}?{fields}", self.servers.api), Some(("application/json; charset=UTF-8", b"{}")))?,
            None => {
                let about = json!({ "name": name, "parents": [self.folder()?], "appProperties": { "jobview": "file", "path": name } }).to_string();
                self.call("POST", &format!("{}/upload/drive/v3/files?{fields}", self.servers.api), Some(("application/json; charset=UTF-8", about.as_bytes())))?
            }
        };
        let session = begun.headers().get("location").and_then(|l| l.to_str().ok()).ok_or("Google Drive didn't say where to upload to.")?.to_string();
        // Nothing changes there until all of it has arrived.
        let mut done = self.call("PUT", &session, Some(("application/octet-stream", &bytes)))?;
        let done: Value = serde_json::from_str(&done.body_mut().read_to_string().map_err(|_| AWAY)?).unwrap_or_default();
        let size = done["size"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
        let id = done["id"].as_str().filter(|_| size == bytes.len() as u64).ok_or("Google Drive didn't take the whole file.")?;
        self.kept().files.insert(name.into(), Remote { id: id.into(), size, sum: done["md5Checksum"].as_str().unwrap_or_default().into() });
        Ok(())
    }

    fn rename(&self, from: &str, to: &str) -> Res<()> {
        let id = self.id(from)?;
        self.ask("PATCH", &format!("{}/drive/v3/files/{id}?fields=id", self.servers.api), Some(json!({ "name": to, "appProperties": { "path": to } })))?;
        let mut kept = self.kept();
        if let Some(file) = kept.files.remove(from) {
            kept.files.insert(to.into(), file);
        }
        Ok(())
    }

    fn remove(&self, name: &str) -> Res<()> {
        let id = self.id(name)?;
        self.ask("DELETE", &format!("{}/drive/v3/files/{id}", self.servers.api), None)?;
        self.kept().files.remove(name);
        Ok(())
    }
}

/// The browser comes back with a code, or with a refusal. Anything else that calls is sent away.
fn wait_for_code(listener: &TcpListener, state: &str) -> Res<String> {
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let end = Instant::now() + PATIENCE;
    while Instant::now() < end {
        let Ok((stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if let Some(outcome) = greet(stream, state) {
            return outcome;
        }
    }
    Err("You didn't finish signing in to Google. Try again.".into())
}

fn greet(mut stream: TcpStream, state: &str) -> Option<Res<String>> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut line = String::new();
    BufReader::new(std::io::Read::take(&stream, 8192)).read_line(&mut line).ok()?;
    let query = line.split(' ').nth(1).and_then(|path| path.strip_prefix("/?")).unwrap_or_default();
    let given: HashMap<_, _> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k, decode(v))).collect();
    // Only the page that we opened knows this.
    let ours = given.get("state").is_some_and(|s| s == state);
    let outcome = match (ours, given.get("code"), given.get("error")) {
        (true, Some(code), _) => Some(Ok(code.clone())),
        (true, None, Some(error)) if error == "access_denied" => Some(Err("You didn't let JobView in, so nothing has changed.".into())),
        (true, None, Some(error)) => Some(Err(format!("Google refused the sign-in: {error}"))),
        _ => None,
    };
    let (code, text) = match &outcome {
        Some(Ok(_)) => ("200 OK", "Signed in. You can close this page and go back to JobView."),
        Some(Err(_)) => ("200 OK", "Not signed in. You can close this page and go back to JobView."),
        None => ("404 Not Found", "Nothing here."),
    };
    let _ = write!(stream, "HTTP/1.1 {code}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
    outcome
}

/// Stands in for Google in tests.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::io::Read;
    use std::sync::Arc;

    #[derive(Default)]
    pub struct Drive {
        /// id: about, content.
        pub files: std::collections::BTreeMap<u32, (Value, Vec<u8>)>,
        pub uploads: usize,
        pub full: bool,
        pub signed_out: bool,
        tokens: usize,
    }

    #[derive(Clone)]
    pub struct Server {
        url: String,
        pub drive: Arc<Mutex<Drive>>,
    }

    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server { url: format!("http://{}", listener.local_addr().unwrap()), drive: Arc::default() };
        let own = server.clone();
        std::thread::spawn(move || listener.incoming().flatten().for_each(|s| own.answer(s)));
        server
    }

    impl Server {
        /// A computer that hasn't signed in.
        pub fn google(&self, db: &Path) -> Google {
            let at = |path: &str| format!("{}{path}", self.url);
            let google = Google::with(db, Servers { consent: at("/consent"), tokens: at("/token"), revoke: at("/revoke"), api: self.url.clone() }, Safe::Memory(Mutex::default()));
            fs::write(&google.client_file, r#"{"installed":{"client_id":"me","client_secret":"not one"}}"#).unwrap();
            google
        }

        fn answer(&self, mut stream: TcpStream) {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = Vec::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) <= 2 {
                    break;
                }
                head.push(line.trim().to_string());
            }
            if head.is_empty() {
                return;
            }
            let header = |name: &str| head.iter().find_map(|h| h.split_once(": ").filter(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string()));
            let mut body = vec![0; header("content-length").and_then(|l| l.parse().ok()).unwrap_or(0)];
            reader.read_exact(&mut body).unwrap();
            let (method, target) = head[0].split_once(' ').unwrap();
            let target = target.split(' ').next().unwrap();
            let (code, more, bytes) = self.act(method, target, &header("authorization").unwrap_or_default(), body);
            write!(stream, "HTTP/1.1 {code} X\r\n{more}Content-Length: {}\r\nConnection: close\r\n\r\n", bytes.len()).unwrap();
            stream.write_all(&bytes).unwrap();
        }

        fn act(&self, method: &str, target: &str, access: &str, body: Vec<u8>) -> (u16, String, Vec<u8>) {
            let mut drive = self.drive.lock().unwrap();
            let (path, query) = target.split_once('?').unwrap_or((target, ""));
            let ok = |v: Value| (200, String::new(), v.to_string().into_bytes());
            if path == "/token" {
                let sent = decode(&String::from_utf8(body).unwrap());
                assert!(sent.contains("client_id=me") && sent.contains("client_secret=not one"), "{sent}");
                if drive.signed_out {
                    return (400, String::new(), br#"{"error":"invalid_grant"}"#.into());
                }
                drive.tokens += 1;
                return ok(json!({ "access_token": format!("a{}", drive.tokens), "expires_in": 3600, "scope": SCOPE, "refresh_token": "r" }));
            }
            if path == "/revoke" {
                drive.signed_out = true;
                return ok(json!({}));
            }
            if access != format!("Bearer a{}", drive.tokens) {
                return (401, String::new(), b"{}".into());
            }
            let id: Option<u32> = path.rsplit('/').next().and_then(|n| n.parse().ok());
            let about = |id: u32, (about, bytes): &(Value, Vec<u8>)| {
                let mut hash = std::hash::DefaultHasher::new();
                std::hash::Hash::hash(bytes, &mut hash);
                json!({ "id": id.to_string(), "size": bytes.len().to_string(), "md5Checksum": format!("{:x}", std::hash::Hasher::finish(&hash)), "appProperties": about["appProperties"] })
            };
            let next = drive.files.keys().last().map_or(1, |n| n + 1);
            match (method, id) {
                ("GET", None) => {
                    let query = decode(query);
                    let what = query.split("value='").nth(1).unwrap().split('\'').next().unwrap();
                    ok(json!({ "files": drive.files.iter().rev().filter(|(_, f)| f.0["appProperties"]["jobview"] == what).map(|(id, f)| about(*id, f)).collect::<Vec<_>>() }))
                }
                ("GET", Some(id)) => (200, String::new(), drive.files[&id].1.clone()),
                ("POST" | "PATCH", _) if path.starts_with("/upload/") => {
                    if drive.full {
                        return (403, String::new(), br#"{"error":{"errors":[{"reason":"storageQuotaExceeded"}],"message":"full"}}"#.into());
                    }
                    let to = id.unwrap_or(next);
                    drive.files.entry(to).or_insert_with(|| (serde_json::from_slice(&body).unwrap(), vec![]));
                    (200, format!("Location: {}/session/{to}\r\n", self.url), vec![])
                }
                ("PUT", Some(id)) => {
                    drive.uploads += 1;
                    drive.files.get_mut(&id).unwrap().1 = body;
                    ok(about(id, &drive.files[&id]))
                }
                ("POST", None) => {
                    drive.files.insert(next, (serde_json::from_slice(&body).unwrap(), vec![]));
                    ok(json!({ "id": next.to_string() }))
                }
                ("PATCH", Some(id)) => {
                    let new: Value = serde_json::from_slice(&body).unwrap();
                    let file = &mut drive.files.get_mut(&id).unwrap().0;
                    file["name"] = new["name"].clone();
                    file["appProperties"]["path"] = new["appProperties"]["path"].clone();
                    ok(json!({}))
                }
                ("DELETE", Some(id)) => {
                    drive.files.remove(&id);
                    (204, String::new(), vec![])
                }
                other => panic!("{other:?} {target}"),
            }
        }
    }

    /// What a browser does once the user has said yes, or no.
    pub fn browser(answer: &'static str) -> impl FnOnce(&str) -> Res<()> {
        move |url| {
            let query: HashMap<_, _> = url.split_once('?').unwrap().1.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), decode(v))).collect();
            assert_eq!((query["scope"].as_str(), query["code_challenge_method"].as_str(), query["code_challenge"].len()), (SCOPE, "S256", 43));
            std::thread::spawn(move || {
                let call = |path: String| {
                    Agent::config_builder().http_status_as_error(false).build().new_agent().get(format!("{}{path}", query["redirect_uri"])).call().unwrap().status().as_u16()
                };
                assert_eq!(call("/favicon.ico".into()), 404);
                assert_eq!(call("/?code=stolen&state=guess".into()), 404);
                assert_eq!(call(format!("/?{answer}&state={}", query["state"])), 200);
            });
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jobview-google-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn signing_in_and_out() {
        let (dir, server) = (dir("sign"), fake::start());
        let google = server.google(&dir.join("jobview.db"));
        assert_eq!(google.files().unwrap_err(), SIGN_IN);
        assert!(google.sign_in(fake::browser("error=access_denied")).unwrap_err().contains("didn't let JobView in"));
        google.sign_in(fake::browser("code=4%2Fabc")).unwrap();
        assert!(google.files().unwrap().is_empty());
        // The hour is over.
        google.kept().access.as_mut().unwrap().0 = "old".into();
        assert!(google.files().is_ok());
        google.sign_out().unwrap();
        assert_eq!(google.files().unwrap_err(), SIGN_IN);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_a_desktop_client_will_do() {
        let dir = dir("client");
        let google = Google::with(&dir.join("jobview.db"), Google::new(&dir).servers, Safe::Memory(Mutex::default()));
        let file = dir.join("download.json");
        fs::write(&file, r#"{"web":{"client_id":"a","client_secret":"b"}}"#).unwrap();
        assert!(google.set_client(&file).unwrap_err().contains("Desktop app"));
        fs::write(&file, r#"{"installed":{"client_id":"a","client_secret":"b","redirect_uris":["http://localhost"]}}"#).unwrap();
        google.set_client(&file).unwrap();
        assert_eq!(google.client().unwrap().id, "a");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn addresses_are_written_and_read_the_same() {
        let text = "a b+c/ü'=&%";
        assert_eq!(decode(&encode(text)), text);
        assert_eq!(decode("50%"), "50%");
    }
}
