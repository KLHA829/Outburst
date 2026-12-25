//! Sends a clip to a Discord channel through the user's own webhook. Only ever
//! on a key press or click, and straight to Discord: no server in between.
//!
//! Whoever has the webhook's address can post to that channel, so it's kept
//! encrypted for this Windows account, apart from the settings (which can be
//! copied into one), and never logged.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Discord takes 20 MiB from everyone, webhooks included.
pub const MAX_MB: f64 = 20.0;
const GONE: &str = "Discord doesn't know that webhook or message anymore";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Hook {
    id: String,
    token: String,
    /// For a webhook that posts to a thread.
    thread: Option<String>,
    /// What the webhook is called in Discord.
    name: String,
}

fn path() -> PathBuf {
    outburst_recorder::data_dir().join("discord.bin")
}

/// The webhook in an address copied from Discord.
fn parse(address: &str) -> Option<Hook> {
    let rest = address.trim().strip_prefix("https://")?;
    let (host, rest) = rest.split_once("/api/")?;
    if !["discord.com", "canary.discord.com", "ptb.discord.com", "discordapp.com"].contains(&host) {
        return None;
    }
    let (_, rest) = rest.split_once("webhooks/").filter(|(v, _)| v.is_empty() || v.starts_with('v'))?;
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (id, token) = rest.trim_end_matches('/').split_once('/')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(id) || token.len() < 20 || !token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    let thread = query.split('&').find_map(|q| q.strip_prefix("thread_id=")).filter(|t| digits(t)).map(String::from);
    Some(Hook { id: id.into(), token: token.into(), thread, name: String::new() })
}

impl Hook {
    /// `more` goes after the webhook's own address.
    fn url(&self, more: &str) -> String {
        // Lets the whole thing be tried against a stand-in on this PC.
        let test = std::env::var("OUTBURST_DISCORD_TEST_API").ok().filter(|t| t.starts_with("http://127.0.0.1:"));
        let api = test.unwrap_or_else(|| "https://discord.com/api/v10".into());
        let mut url = format!("{api}/webhooks/{}/{}{more}", self.id, self.token);
        if let Some(t) = &self.thread {
            url += if more.contains('?') { "&" } else { "?" };
            url += &format!("thread_id={t}");
        }
        url
    }
}

/// Windows ties the result to the signed-in user.
fn crypt(data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB};
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(&input, None, None, None, None, 0, &mut out)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, 0, &mut out)?;
        }
        let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Ok(bytes)
    }
}

fn load() -> Option<Hook> {
    let data = std::fs::read(path()).ok()?;
    serde_json::from_slice(&crypt(&data, false).ok()?).ok()
}

/// The name of the connected webhook.
pub fn connected() -> Option<String> {
    load().map(|h| h.name)
}

pub fn forget() -> Result<()> {
    match std::fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn client() -> Result<reqwest::Client> {
    let agent = concat!("DiscordBot (https://github.com/KLHA829/Outburst, ", env!("CARGO_PKG_VERSION"), ")");
    Ok(reqwest::Client::builder().user_agent(agent).timeout(Duration::from_secs(300)).build()?)
}

/// Sends a request without letting the address into an error message, and waits
/// once if Discord asks to slow down.
async fn send(make: impl Fn() -> reqwest::RequestBuilder) -> Result<Value> {
    let mut waited = false;
    loop {
        let resp = make().send().await.map_err(|e| anyhow!(e.without_url())).context("couldn't reach Discord")?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if status.is_success() {
            return Ok(body);
        }
        match status.as_u16() {
            429 if !waited => {
                waited = true;
                let secs = body["retry_after"].as_f64().unwrap_or(2.0).clamp(0.5, 30.0);
                tokio_sleep(secs).await;
            }
            401 | 404 => bail!(GONE),
            413 => bail!("the clip is too big for Discord"),
            code => bail!("{}", body["message"].as_str().map_or_else(|| format!("Discord answered {code}"), String::from)),
        }
    }
}

async fn tokio_sleep(secs: f64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(Duration::from_secs_f64(secs))).await;
}

/// Checks the address with Discord, which posts nothing, and remembers it.
pub async fn connect(address: &str) -> Result<String> {
    let mut hook = parse(address).context("that isn't a Discord webhook address")?;
    let http = client()?;
    let info = send(|| http.get(hook.url(""))).await?;
    hook.name = info["name"].as_str().unwrap_or("Discord").to_string();
    std::fs::create_dir_all(outburst_recorder::data_dir())?;
    std::fs::write(path(), crypt(&serde_json::to_vec(&hook)?, true)?)?;
    Ok(hook.name)
}

/// Window titles and file names, shown as they are instead of as formatting.
fn plain(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().filter(|c| !c.is_control()).take(200) {
        if r"\*_~`|>#[]()<@:-".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn form(boundary: &str, text: &str, video: &[u8]) -> Vec<u8> {
    let payload = json!({ "content": plain(text), "allowed_mentions": { "parse": [] }, "attachments": [{ "id": 0, "filename": "clip.mp4" }] });
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"clip.mp4\"\r\nContent-Type: video/mp4\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(video);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Posts `file` and returns the message's ID, for `take_back`.
pub async fn post(file: &Path, text: &str) -> Result<String> {
    let hook = load().context("no Discord channel is connected")?;
    let video = std::fs::read(file).context("reading the encoded clip")?;
    let boundary = format!("clip-{:x}", SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    let body = form(&boundary, text, &video);
    let http = client()?;
    let sent = send(|| http.post(hook.url("?wait=true")).header("content-type", format!("multipart/form-data; boundary={boundary}")).body(body.clone())).await?;
    Ok(sent["id"].as_str().context("no message in Discord's reply")?.to_string())
}

pub async fn take_back(message: &str) -> Result<()> {
    if message.is_empty() || !message.bytes().all(|b| b.is_ascii_digit()) {
        bail!("not a message");
    }
    let hook = load().context("no Discord channel is connected")?;
    let http = client()?;
    send(|| http.delete(hook.url(&format!("/messages/{message}")))).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abcDEF_123-abcDEF_123-abcDEF";

    #[test]
    fn reads_the_addresses_discord_gives_out() {
        for host in ["discord.com/api", "canary.discord.com/api", "discordapp.com/api", "discord.com/api/v10"] {
            let h = parse(&format!("  https://{host}/webhooks/123/{TOKEN}\n")).unwrap();
            assert_eq!((h.id.as_str(), h.token.as_str(), h.thread), ("123", TOKEN, None));
        }
        let h = parse(&format!("https://discord.com/api/webhooks/123/{TOKEN}?thread_id=456")).unwrap();
        assert!(h.url("?wait=true").ends_with("?wait=true&thread_id=456") && h.url("").ends_with("?thread_id=456"));
    }

    #[test]
    fn sends_clips_nowhere_else() {
        for bad in [
            format!("http://discord.com/api/webhooks/123/{TOKEN}"),
            format!("https://discord.com.evil.example/api/webhooks/123/{TOKEN}"),
            format!("https://evil.example/discord.com/api/webhooks/123/{TOKEN}"),
            format!("https://discord.com@evil.example/api/webhooks/123/{TOKEN}"),
            format!("https://discord.com/api/webhooks/abc/{TOKEN}"),
            "https://discord.com/api/webhooks/123/short".into(),
            format!("https://discord.com/api/webhooks/123/{TOKEN}/../../users"),
            "https://discord.gg/abc".into(),
            String::new(),
        ] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn titles_arent_formatting_or_mentions() {
        assert_eq!(plain("**A** <@1>\n@everyone"), r"\*\*A\*\* \<\@1\>\@everyone");
        let body = String::from_utf8(form("b", "@everyone \"hi\"", b"DATA")).unwrap();
        assert!(body.contains(r#""allowed_mentions":{"parse":[]}"#));
        assert!(body.starts_with("--b\r\n") && body.ends_with("\r\n\r\nDATA\r\n--b--\r\n"));
    }

    #[test]
    fn only_readable_by_this_user() {
        let secret = crypt(b"token", true).unwrap();
        assert!(!secret.windows(5).any(|w| w == b"token"));
        assert_eq!(crypt(&secret, false).unwrap(), b"token");
    }
}
