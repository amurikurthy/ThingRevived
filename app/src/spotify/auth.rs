//! The optional Spotify link: Authorization Code with PKCE, the flow Spotify documents for apps
//! that cannot keep a secret. No secret exists here and no client ID ships with the image.
//!
//! Scan -> this device's own page -> Spotify's page in the phone browser -> the static page in
//! `docs/` -> back to this device over the tether.
use crate::net;
use crate::settings::{load, save};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SCOPES: &str = "user-read-playback-state user-modify-playback-state user-read-currently-playing user-read-recently-played user-library-read user-library-modify user-follow-read user-follow-modify playlist-read-private playlist-read-collaborative playlist-modify-public user-top-read";
pub const DEFAULT_RETURN: &str = "https://amurikurthy.github.io/ThingRevived/";
/// Spotify ends a sign-in six months after approval, whatever we do.
pub const LIFETIME_DAYS: u64 = 180;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Link { pub client_id: String, pub refresh: String, pub approved_at: u64 }

#[derive(Clone, Debug)]
pub struct Access { pub token: String, pub until: SystemTime }

pub fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
pub fn valid_id(s: &str) -> bool { s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

/// `client_id=` and `return_page=` lines from the small config partition, if a personal build set them.
fn boot_config(key: &str) -> Option<String> {
    let p = std::env::var("THINGREVIVED_CONFIG").unwrap_or_else(|_| "/run/thingrevived/config.txt".into());
    let t = std::fs::read_to_string(p).ok()?;
    t.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == key).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty())
}
pub fn return_page() -> String { boot_config("return_page").filter(|u| u.starts_with("https://")).unwrap_or_else(|| DEFAULT_RETURN.into()) }

impl Link {
    pub fn read() -> Self {
        let mut l: Link = load("spotify.json");
        if l.client_id.is_empty() { l.client_id = boot_config("client_id").filter(|i| valid_id(i)).unwrap_or_default(); }
        l
    }
    pub fn write(&self) { save("spotify.json", self) }
    pub fn linked(&self) -> bool { !self.refresh.is_empty() && !self.client_id.is_empty() }
    pub fn days_left(&self) -> i64 { LIFETIME_DAYS as i64 - (now().saturating_sub(self.approved_at) / 86400) as i64 }
}

fn random(n: usize) -> String {
    let mut b = vec![0u8; n];
    let mut got = 0;
    while got < n {
        let r = unsafe { libc::getrandom(b[got..].as_mut_ptr().cast(), n - got, 0) };
        if r > 0 { got += r as usize; }
    }
    URL_SAFE_NO_PAD.encode(b)
}
pub fn challenge(verifier: &str) -> String { URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())) }

pub enum TokenError { Expired, Other(String) }

fn token(form: &[(&str, &str)]) -> Result<(Access, Option<String>), TokenError> {
    let url = format!("{}/api/token", net::base("THINGREVIVED_ACCOUNTS", "https://accounts.spotify.com"));
    let mut r = net::agent().post(&url).send_form(form.iter().copied()).map_err(|e| TokenError::Other(e.to_string()))?;
    let status = r.status().as_u16();
    let body = r.body_mut().read_to_string().map_err(|e| TokenError::Other(e.to_string()))?;
    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    if status == 400 && v["error"] == "invalid_grant" { return Err(TokenError::Expired); }
    let t = v["access_token"].as_str().ok_or_else(|| TokenError::Other(format!("token status {status}: {}", v["error"].as_str().unwrap_or(""))))?;
    let life = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(90);
    Ok((Access { token: t.into(), until: SystemTime::now() + Duration::from_secs(life) }, v["refresh_token"].as_str().map(String::from)))
}

pub fn refresh(l: &mut Link) -> Result<Access, TokenError> {
    let (a, new) = token(&[("grant_type", "refresh_token"), ("refresh_token", &l.refresh), ("client_id", &l.client_id)])?;
    if let Some(r) = new { if r != l.refresh { l.refresh = r; l.write(); } }
    Ok(a)
}

#[derive(Debug, Clone, PartialEq)]
pub enum LinkEvent { Working, Done(Link, String), Failed(String), Zone(String) }

struct Attempt { nonce: String, verifier: String }

/// The pages the phone sees. Runs only while a link is being made.
pub struct Server { stop: Arc<AtomicBool> }
impl Drop for Server { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }

impl Server {
    pub fn start(port: u16, link: Link, on: impl Fn(LinkEvent) + Send + Sync + 'static) -> std::io::Result<Self> {
        let l = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
        l.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let (s, on, link, attempt) = (stop.clone(), Arc::new(on), Arc::new(Mutex::new(link)), Arc::new(Mutex::new(None::<Attempt>)));
        std::thread::Builder::new().name("link-page".into()).spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((c, peer)) if private(peer.ip()) => {
                        let (on, link, attempt) = (on.clone(), link.clone(), attempt.clone());
                        std::thread::spawn(move || { let _ = serve(c, port, &link, &attempt, &*on); });
                    }
                    Ok(_) => {}
                    Err(_) => std::thread::sleep(Duration::from_millis(60)),
                }
            }
        })?;
        Ok(Self { stop })
    }
}

fn private(ip: IpAddr) -> bool { matches!(ip, IpAddr::V4(a) if a.is_private() || a.is_loopback() || a.is_link_local()) }

pub fn authorize_url(id: &str, nonce: &str, ip: &str, verifier: &str) -> String {
    let base = net::base("THINGREVIVED_ACCOUNTS", "https://accounts.spotify.com");
    format!("{base}/authorize?response_type=code&client_id={id}&redirect_uri={}&scope={}&code_challenge_method=S256&code_challenge={}&state={}",
        net::encode(&return_page()), net::encode(SCOPES), challenge(verifier), net::encode(&format!("{nonce}~{ip}")))
}

fn query(q: &str) -> impl Fn(&str) -> Option<String> + '_ {
    move |k| q.split('&').filter_map(|p| p.split_once('=')).find(|(n, _)| *n == k).map(|(_, v)| net::decode(v))
}

fn page(title: &str, body: &str) -> String {
    format!("<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>ThingRevived</title><style>:root{{color-scheme:dark}}body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#0b0d0c;color:#f3f5f4;font:17px/1.5 system-ui}}main{{max-width:25rem;padding:1.5rem}}h1{{font-size:1.5rem;margin:0 0 .6rem}}p,li{{color:#a9b2ae}}code{{color:#ffb454;word-break:break-all}}input,button{{box-sizing:border-box;width:100%;font:inherit;padding:.9rem 1rem;border-radius:.8rem;border:1px solid #38413d;background:#171b19;color:#f3f5f4}}button{{margin-top:.8rem;background:#f3f5f4;color:#0b0d0c;font-weight:600;border:0}}ol{{padding-left:1.2rem}}a{{color:#ffb454}}</style><main><h1>{title}</h1>{body}</main></html>")
}

fn id_form(note: &str) -> String {
    page("Link Spotify", &format!("<p>{note}This is needed once. Spotify asks each person to use their own free app ID.</p><ol><li>Open <a href='https://developer.spotify.com/dashboard' target=_blank>Spotify's dashboard</a> and create an app.</li><li>Set the redirect URI to<br><code>{}</code></li><li>Copy the Client ID and paste it here.</li></ol><form method=post action=/id><input name=id placeholder='Client ID' autocomplete=off autocapitalize=none spellcheck=false required><button>Continue</button></form>", return_page()))
}

fn reply(mut c: &TcpStream, status: &str, extra: &str, body: &str) -> std::io::Result<()> {
    write!(c, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n{extra}\r\n{body}", body.len())
}

fn serve(c: TcpStream, port: u16, link: &Mutex<Link>, attempt: &Mutex<Option<Attempt>>, on: &(dyn Fn(LinkEvent) + Send + Sync)) -> std::io::Result<()> {
    c.set_nonblocking(false)?;
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    let ip = c.local_addr()?.ip().to_string();
    let mut r = BufReader::new((&c).take(16 * 1024));
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() { break; }
        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap_or(0); }
    }
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, q) = target.split_once('?').unwrap_or((target, ""));

    let begin = |id: &str| {
        let a = Attempt { nonce: random(18), verifier: random(48) };
        // the state carries only our address; the return page accepts port 80 addresses alone
        let _ = port;
        let u = authorize_url(id, &a.nonce, &ip, &a.verifier);
        *attempt.lock().unwrap() = Some(a);
        reply(&c, "303 See Other", &format!("Location: {u}\r\n"), "")
    };

    match (method, path) {
        ("GET", "/") => {
            let id = link.lock().unwrap().client_id.clone();
            if valid_id(&id) { begin(&id) } else { reply(&c, "200 OK", "", &id_form("")) }
        }
        ("GET", "/id") => reply(&c, "200 OK", "", &id_form("")),
        ("POST", "/id") => {
            let mut b = vec![0; len.min(4096)];
            r.read_exact(&mut b)?;
            let b = String::from_utf8_lossy(&b).to_string();
            let id = query(&b)("id").unwrap_or_default().trim().to_lowercase();
            if !valid_id(&id) { return reply(&c, "200 OK", "", &id_form("That does not look like a Client ID: it has 32 letters and digits. ")); }
            let mut l = link.lock().unwrap();
            l.client_id = id.clone();
            l.write();
            drop(l);
            begin(&id)
        }
        ("GET", "/cb") => {
            let g = query(q);
            let nonce = g("state").and_then(|s| s.split('~').next().map(String::from)).unwrap_or_default();
            let Some(a) = attempt.lock().unwrap().take_if(|a| a.nonce == nonce) else {
                return reply(&c, "400 Bad Request", "", &page("That link has expired", "<p>Scan the code on your Car Thing again.</p>"));
            };
            if let Some(code) = g("code") {
                on(LinkEvent::Working);
                let mut l = link.lock().unwrap().clone();
                match token(&[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &return_page()), ("client_id", &l.client_id), ("code_verifier", &a.verifier)]) {
                    Ok((acc, Some(rt))) => {
                        l.refresh = rt;
                        l.approved_at = now();
                        l.write();
                        // the phone knows its time zone and the Car Thing does not
                        let r = reply(&c, "200 OK", "", &page("You're linked", "<p>Your library is loading on the Car Thing. You can close this page.</p><script>fetch('/tz?z='+encodeURIComponent(Intl.DateTimeFormat().resolvedOptions().timeZone))</script>"));
                        on(LinkEvent::Done(l, acc.token));
                        return r;
                    }
                    Ok(_) => on(LinkEvent::Failed("Spotify sent no lasting sign-in".into())),
                    Err(TokenError::Expired) => on(LinkEvent::Failed("That approval had expired. Scan again.".into())),
                    Err(TokenError::Other(e)) => { eprintln!("link: {e}"); on(LinkEvent::Failed("Spotify didn't accept that. Check the Client ID and redirect URI.".into())) }
                }
                reply(&c, "200 OK", "", &page("That didn't work", "<p>Scan the code again. If it keeps failing, <a href=/id>enter the Client ID again</a> and check that the redirect URI matches exactly.</p>"))
            } else {
                on(LinkEvent::Failed("You didn't approve it. Scan again when you're ready.".into()));
                reply(&c, "200 OK", "", &page("Not linked", "<p>Nothing was changed. Scan the code again when you're ready.</p>"))
            }
        }
        ("GET", "/tz") => {
            if let Some(z) = query(q)("z").filter(|z| z.len() < 64 && z.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b))) { on(LinkEvent::Zone(z)); }
            reply(&c, "204 No Content", "", "")
        }
        _ => reply(&c, "404 Not Found", "", &page("Nothing here", "<p>Scan the code on your Car Thing.</p>")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_matches_the_rfc_example() {
        // RFC 7636, appendix B
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }
    #[test]
    fn ids() {
        assert!(valid_id(&"a1".repeat(16)));
        assert!(!valid_id("short"));
        assert!(!valid_id(&"zz".repeat(16)));
    }
    #[test]
    fn verifier_length_is_legal() { let n = random(48).len(); assert!((43..=128).contains(&n)); }
    #[test]
    fn only_local_phones() {
        assert!(private("192.168.44.1".parse().unwrap()));
        assert!(private("172.20.10.1".parse().unwrap()));
        assert!(!private("8.8.8.8".parse().unwrap()));
    }
    #[test]
    fn pages_for_a_new_id() {
        let dir = std::env::temp_dir().join(format!("tr-link-{}", std::process::id()));
        std::env::set_var("THINGREVIVED_STATE", &dir);
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let events = Arc::new(Mutex::new(Vec::new()));
        let e = events.clone();
        let _s = Server::start(port, Link::default(), move |x| e.lock().unwrap().push(x)).unwrap();
        let a: ureq::Agent = ureq::Agent::config_builder().max_redirects(0).max_redirects_will_error(false).http_status_as_error(false).proxy(None).build().into();
        let url = |p: &str| format!("http://127.0.0.1:{port}{p}");
        let first = a.get(url("/")).call().unwrap().body_mut().read_to_string().unwrap();
        assert!(first.contains("Client ID") && first.contains(DEFAULT_RETURN));
        let wrong = a.post(url("/id")).send_form([("id", "hello")]).unwrap().body_mut().read_to_string().unwrap();
        assert!(wrong.contains("does not look like"));
        let id = "c3".repeat(16);
        let r = a.post(url("/id")).send_form([("id", id.as_str())]).unwrap();
        assert_eq!(r.status(), 303);
        let to = r.headers()["location"].to_str().unwrap().to_string();
        assert!(to.starts_with("https://accounts.spotify.com/authorize?") && to.contains(&id) && to.contains("code_challenge_method=S256") && to.contains("~127.0.0.1") && !to.contains("secret"), "{to}");
        // an answer that did not start here is refused
        assert_eq!(a.get(url("/cb?state=someone~127.0.0.1&code=x")).call().unwrap().status(), 400);
        a.get(url("/tz?z=Europe%2FParis")).call().unwrap();
        a.get(url("/tz?z=%3Cscript%3E")).call().unwrap();
        assert_eq!(*events.lock().unwrap(), vec![LinkEvent::Zone("Europe/Paris".into())]);
        assert_eq!(load::<Link>("spotify.json").client_id, id);
    }
}
