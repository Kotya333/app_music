//! Thin client for the unofficial Yandex Music API (api.music.yandex.net).
//!
//! Auth: `Authorization: OAuth <token>`. The token is an OAuth access token of
//! your Yandex account; see README for how to obtain it.
//!
//! Playback: GET /tracks/{id}/download-info?can_use_download_info=1 ->
//! variant's downloadInfoUrl -> XML (host/path/ts/s) ->
//! https://{host}/get-mp3/{md5(salt+path[1..]+s)}/{ts}{path}
//! The signed link is short-lived, so we resolve it right before playback
//! and let mpv stream it (Range/seek works).

use serde::{Deserialize, Deserializer};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BASE: &str = "https://api.music.yandex.net";
const CLIENT_HEADER: &str = "YandexMusicAndroid/24023621";
const SALT: &str = "XGRlBW9FXlekgbPrRHuSiA";

// ---------- flexible scalar helpers (API sometimes returns id as int, sometimes str) ----------

fn de_id<'de, D>(d: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(d)?;
    Ok(match &v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Null => String::new(),
        _ => v.to_string(),
    })
}

fn de_i64<'de, D>(d: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    let v = Value::deserialize(d)?;
    Ok(match &v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f as i64)).unwrap_or(0),
        Value::String(s) => s.parse().unwrap_or(0),
        _ => 0,
    })
}

fn value_u64(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Number(n)) => n.as_u64().or_else(|| n.as_i64().map(|i| i as u64)),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    }
}

fn value_str<'a>(obj: &'a Value, key: &str) -> String {
    match obj.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

// ---------- models ----------

#[derive(Clone, Debug, Default, Deserialize)]
pub struct ArtistRef {
    #[serde(default, deserialize_with = "de_id")]
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct AlbumRef {
    #[serde(default, deserialize_with = "de_id")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(rename = "coverUri", alias = "cover_uri", default)]
    pub cover_uri: String,
    #[serde(default)]
    pub year: Option<i64>,
    #[serde(default)]
    pub genre: String,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Track {
    #[serde(default, deserialize_with = "de_id")]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artists: Vec<ArtistRef>,
    #[serde(default)]
    pub albums: Vec<AlbumRef>,
    #[serde(rename = "durationMs", alias = "duration_ms", default, deserialize_with = "de_i64")]
    pub duration_ms: i64,
    #[serde(default)]
    pub explicit: bool,
    #[serde(default = "default_true")]
    pub available: bool,
}

impl Track {
    /// "id:albumId" reference used by playlists/likes/streaming.
    pub fn ref_id(&self) -> String {
        match self.albums.first() {
            Some(a) if !a.id.is_empty() => format!("{}:{}", self.id, a.id),
            _ => self.id.clone(),
        }
    }

    pub fn artists_name(&self) -> String {
        let names: Vec<&str> = self.artists.iter().map(|a| a.name.as_str()).filter(|s| !s.is_empty()).collect();
        if names.is_empty() {
            "—".to_string()
        } else {
            names.join(", ")
        }
    }

    pub fn album_title(&self) -> String {
        self.albums.first().map(|a| a.title.clone()).unwrap_or_default()
    }

    pub fn cover_uri(&self) -> Option<String> {
        self.albums
            .first()
            .map(|a| a.cover_uri.clone())
            .filter(|s| !s.is_empty())
    }
}

/// Turns an API coverUri ("avatars.yandex.net/.../%%") into a concrete URL.
pub fn cover_url(uri: &str, size: &str) -> Option<String> {
    if uri.is_empty() {
        return None;
    }
    let mut u = uri.replace("%%", size).replace("{size}", size);
    if !u.starts_with("http://") && !u.starts_with("https://") {
        u = format!("https://{u}");
    }
    Some(u)
}

#[derive(Clone, Debug)]
pub struct AccountInfo {
    pub uid: u64,
    pub login: String,
}

#[derive(Clone, Debug)]
pub struct PlaylistSummary {
    pub uid: u64,
    pub kind: u64,
    pub title: String,
    pub track_count: u64,
}

#[derive(Clone, Debug, Default)]
pub struct AlbumSummary {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub year: Option<i64>,
    pub cover_uri: String,
    pub genre: String,
    pub track_count: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ArtistSummary {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct SearchData {
    pub tracks: Vec<Track>,
    pub albums: Vec<AlbumSummary>,
    pub artists: Vec<ArtistSummary>,
}

#[derive(Clone, Debug)]
pub struct AlbumInfo {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub year: Option<i64>,
    pub cover_uri: String,
    pub genre: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    /// Seconds from track start when the lyrics are timed (LRC), else None.
    pub time: Option<f32>,
    pub text: String,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackLyrics {
    pub lines: Vec<LyricLine>,
    pub timed: bool,
    pub writers: Vec<String>,
    pub source: String,
    pub download_url: String,
}

/// Parses plain TEXT or LRC ("[mm:ss.xx]text", possibly several stamps per
/// line, [offset:N] honoured) into lines.
fn parse_lyrics_text(text: &str, is_lrc: bool) -> Vec<LyricLine> {
    let mut offset_ms: i64 = 0;
    let mut out: Vec<LyricLine> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end();
        if !is_lrc {
            out.push(LyricLine { time: None, text: line.to_string() });
            continue;
        }
        let mut rest = line;
        let mut stamps: Vec<f32> = Vec::new();
        while rest.starts_with('[') {
            let Some(close) = rest.find(']') else { break };
            let tag = &rest[1..close];
            if let Some(off) = tag.strip_prefix("offset:") {
                offset_ms = off.trim().parse::<i64>().unwrap_or(0);
                rest = &rest[close + 1..];
                continue;
            }
            if let Some((m, sec)) = tag.split_once(':') {
                if let (Ok(m), Ok(sec)) = (m.trim().parse::<f32>(), sec.trim().parse::<f32>()) {
                    stamps.push(m * 60.0 + sec);
                    rest = &rest[close + 1..];
                    continue;
                }
            }
            break; // metadata tag ([ti:], [ar:], ...) or garbage
        }
        let body = rest.trim().to_string();
        if stamps.is_empty() {
            if !body.is_empty() && !line.starts_with('[') {
                out.push(LyricLine { time: None, text: body });
            }
            continue;
        }
        for st in stamps {
            let t = (st * 1000.0 + offset_ms as f32) / 1000.0;
            out.push(LyricLine {
                time: Some(t.max(0.0)),
                text: body.clone(),
            });
        }
    }
    if is_lrc {
        out.sort_by(|a, b| a.time.partial_cmp(&b.time).unwrap_or(std::cmp::Ordering::Equal));
    }
    // Trim leading/trailing blank lines, keep stanza breaks inside.
    while out.first().map(|l| l.text.is_empty()).unwrap_or(false) { out.remove(0); }
    while out.last().map(|l| l.text.is_empty()).unwrap_or(false) { out.pop(); }
    out
}

// ---------- client ----------

#[derive(Clone)]
pub struct ApiClient {
    http: reqwest::Client,
    token: Option<String>,
}

/// One batch from a Rotor radio session ("My Wave").
#[derive(Clone, Debug, Default)]
pub struct WaveBatch {
    pub session_id: Option<String>,
    pub batch_id: Option<String>,
    pub tracks: Vec<Track>,
    pub unknown_session: bool,
}

fn iso_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if mo <= 2 { y + 1 } else { y };
    format!("{yr:04}-{mo:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

impl ApiClient {
    pub fn new(token: Option<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(CLIENT_HEADER)
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("reqwest client");
        Self { http, token }
    }

    pub fn anonymous() -> Self {
        Self::new(None)
    }

    fn auth_header(&self, req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let req = req.header("X-Yandex-Music-Client", CLIENT_HEADER);
        match &self.token {
            Some(t) => req.header("Authorization", format!("OAuth {t}")),
            None => req,
        }
    }

    /// GET JSON, unwraps {"result": ...}; surfaces API errors as Err(String).
    async fn get_result(&self, path: &str, query: &[(&str, String)]) -> Result<Value, String> {
        let url = format!("{BASE}{path}");
        let resp = self
            .auth_header(self.http.get(&url).query(query))
            .send()
            .await
            .map_err(|e| format!("сеть: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("не прочитался ответ: {e}"))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| format!("HTTP {status}: не-JSON ответ: {}", truncate(&text, 200)))?;
        if let Some(err) = value.get("error") {
            if !err.is_null() {
                let msg = err
                    .get("message")
                    .and_then(|m| m.as_str())
                    .filter(|m| !m.is_empty())
                    .or_else(|| err.get("name").and_then(|m| m.as_str()).filter(|m| !m.is_empty()))
                    .unwrap_or("ошибка API");
                if status.as_u16() == 451 {
                    return Err(format!(
                        "{msg} (HTTP 451). Похоже, с IP этого региона Яндекс Музыка недоступна — попробуйте VPN с IP страны, где сервис работает."
                    ));
                }
                return Err(format!("{msg} (HTTP {status})"));
            }
        }
        if !status.is_success() {
            return Err(format!("HTTP {status}: {}", truncate(&text, 200)));
        }
        Ok(value.get("result").cloned().unwrap_or(value))
    }

    async fn post_form(&self, path: &str, form: &[(&str, String)]) -> Result<Value, String> {
        let url = format!("{BASE}{path}");
        let resp = self
            .auth_header(self.http.post(&url).form(form))
            .send()
            .await
            .map_err(|e| format!("сеть: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("не прочитался ответ: {e}"))?;
        if !status.is_success() {
            return Err(format!("HTTP {status}: {}", truncate(&text, 200)));
        }
        let value: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        if let Some(err) = value.get("error") {
            if !err.is_null() {
                return Err(err.to_string());
            }
        }
        Ok(value.get("result").cloned().unwrap_or(value))
    }

    async fn post_json(&self, path: &str, body: Value) -> Result<Value, String> {
        let url = format!("{BASE}{path}");
        let resp = self
            .auth_header(self.http.post(&url).json(&body))
            .send()
            .await
            .map_err(|e| format!("сеть: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("не прочитался ответ: {e}"))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| format!("HTTP {status}: не-JSON ответ: {}", truncate(&text, 200)))?;
        if let Some(err) = value.get("error") {
            if !err.is_null() {
                let msg = err
                    .get("message")
                    .and_then(|m| m.as_str())
                    .filter(|m| !m.is_empty())
                    .or_else(|| err.get("name").and_then(|m| m.as_str()).filter(|m| !m.is_empty()))
                    .unwrap_or("ошибка API");
                return Err(format!("{msg} (HTTP {status})"));
            }
        }
        if !status.is_success() {
            return Err(format!("HTTP {status}: {}", truncate(&text, 200)));
        }
        Ok(value.get("result").cloned().unwrap_or(value))
    }

    async fn get_text(&self, url: &str) -> Result<String, String> {
        let resp = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|e| format!("сеть: {e}"))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| e.to_string())?;
        if !status.is_success() {
            return Err(format!("HTTP {status} при загрузке файла"));
        }
        Ok(text)
    }

    pub async fn cover_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let resp = self.http.get(url).send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        Ok(resp.bytes().await.map_err(|e| e.to_string())?.to_vec())
    }

    // ---------- account / library ----------

    pub async fn account_status(&self) -> Result<AccountInfo, String> {
        let result = self.get_result("/account/status", &[]).await?;
        let account = result.get("account").cloned().unwrap_or(Value::Null);
        let uid = value_u64(account.get("uid"))
            .or_else(|| value_u64(account.get("id")))
            .or_else(|| value_u64(result.get("uid")))
            .ok_or("в ответе /account/status нет uid — токен не подходит?")?;
        let login = ["login", "displayName", "name", "firstName"]
            .iter()
            .map(|k| value_str(&account, k))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        Ok(AccountInfo { uid, login })
    }

    async fn fetch_track_values(&self, ids: &[String]) -> Vec<Value> {
        if ids.is_empty() {
            return Vec::new();
        }
        // Reference client (MarshalX, _get_list) fetches tracks via
        // POST /tracks with form fields track-ids=<id> (repeated per id)
        // and with-positions=True. A GET ?ids=a,b,c is rejected by the API
        // ("Parameter value is not set") and silently resolved to nothing.
        let mut form: Vec<(&str, String)> =
            ids.iter().map(|id| ("track-ids", id.clone())).collect();
        form.push(("with-positions", "True".to_string()));
        match self.post_form("/tracks", &form).await {
            Ok(v) => v.as_array().cloned().unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// Resolves "id:albumId" refs (or plain ids) into full Track objects, order preserved.
    /// Batches go by plain track id (the /tracks endpoint is picky about the
    /// "id:album" form); only ids missing after the batches are retried one by
    /// one (plain id first, then the original ref form).
    pub async fn resolve_refs(&self, refs: &[String]) -> Result<Vec<Track>, String> {
        let mut refs_dedup: Vec<String> = Vec::new();
        let mut seen_ref: HashSet<String> = HashSet::new();
        for r in refs {
            let r = r.trim().to_string();
            if !r.is_empty() && seen_ref.insert(r.clone()) {
                refs_dedup.push(r);
            }
        }
        let plain_of = |r: &str| r.split(':').next().unwrap_or(r).to_string();
        let mut plain_ids: Vec<String> = Vec::new();
        let mut seen_plain: HashSet<String> = HashSet::new();
        for r in &refs_dedup {
            let pid = plain_of(r);
            if seen_plain.insert(pid.clone()) {
                plain_ids.push(pid);
            }
        }

        let mut by_key: HashMap<String, Track> = HashMap::new();
        let ingest = |items: Vec<Value>, by_key: &mut HashMap<String, Track>| {
            for item in items {
                if let Ok(t) = serde_json::from_value::<Track>(item) {
                    if !t.id.is_empty() {
                        by_key.insert(t.ref_id(), t.clone());
                        by_key.insert(t.id.clone(), t);
                    }
                }
            }
        };

        // Batches of 50 ids, 8 batches in parallel per group.
        for group in plain_ids.chunks(400) {
            let mut joinset = tokio::task::JoinSet::new();
            for chunk in group.chunks(50) {
                if chunk.is_empty() {
                    continue;
                }
                let client = self.clone();
                let chunk: Vec<String> = chunk.to_vec();
                joinset.spawn(async move { client.fetch_track_values(&chunk).await });
            }
            while let Some(joined) = joinset.join_next().await {
                if let Ok(items) = joined {
                    ingest(items, &mut by_key);
                }
            }
        }

        // Singles fallback for whatever the batches did not return.
        let missing: Vec<String> = plain_ids
            .iter()
            .filter(|pid| by_key.get(*pid).is_none())
            .cloned()
            .collect();
        if !missing.is_empty() {
            let mut joinset = tokio::task::JoinSet::new();
            for pid in missing {
                let client = self.clone();
                let orig_refs: Vec<String> = refs_dedup
                    .iter()
                    .filter(|r| plain_of(r) == pid)
                    .cloned()
                    .collect();
                joinset.spawn(async move {
                    let mut vals = client.fetch_track_values(std::slice::from_ref(&pid)).await;
                    if vals.is_empty() {
                        for r in &orig_refs {
                            vals = client.fetch_track_values(std::slice::from_ref(r)).await;
                            if !vals.is_empty() {
                                break;
                            }
                        }
                    }
                    vals
                });
            }
            while let Some(joined) = joinset.join_next().await {
                if let Ok(items) = joined {
                    ingest(items, &mut by_key);
                }
            }
        }

        let mut out = Vec::new();
        for r in &refs_dedup {
            if let Some(t) = by_key.get(r) {
                out.push(t.clone());
            } else if let Some(t) = by_key.get(&plain_of(r)) {
                out.push(t.clone());
            }
        }
        Ok(out)
    }

    /// Returns (liked refs in liked order, full tracks in same order).
    pub async fn liked_tracks(&self, uid: u64) -> Result<(Vec<String>, Vec<Track>), String> {
        let result = self.get_result(&format!("/users/{uid}/likes/tracks"), &[]).await?;
        let refs = extract_refs(&result);
        let tracks = self.resolve_refs(&refs).await?;
        Ok((refs, tracks))
    }

    pub async fn user_playlists(&self, uid: u64) -> Result<Vec<PlaylistSummary>, String> {
        let result = self.get_result(&format!("/users/{uid}/playlists/list"), &[]).await?;
        let arr = match &result {
            Value::Array(a) => a.clone(),
            _ => result
                .get("playlists")
                .and_then(|p| p.as_array())
                .cloned()
                .unwrap_or_default(),
        };
        let mut out = Vec::new();
        for item in &arr {
            let kind = value_u64(item.get("kind")).unwrap_or(0);
            if kind == 0 {
                continue;
            }
            let owner_uid = match item.get("owner") {
                Some(Value::Number(n)) => {
                    n.as_u64().or_else(|| n.as_i64().map(|i| i as u64)).unwrap_or(uid)
                }
                Some(o) => value_u64(o.get("uid"))
                    .or_else(|| value_u64(o.get("id")))
                    .unwrap_or(uid),
                None => value_u64(item.get("uid")).unwrap_or(uid),
            };
            let mut title = value_str(item, "title");
            if title.is_empty() {
                title = value_str(item, "name");
            }
            out.push(PlaylistSummary {
                uid: owner_uid,
                kind,
                title,
                track_count: value_u64(item.get("trackCount"))
                    .or_else(|| value_u64(item.get("track_count")))
                    .unwrap_or(0),
            });
        }
        Ok(out)
    }

    pub async fn playlist_tracks(&self, uid: u64, kind: u64) -> Result<(String, Vec<Track>), String> {
        let result = self
            .get_result(&format!("/users/{uid}/playlists/{kind}"), &[]).await?;
        let title = value_str(&result, "title");
        let entries = result.get("tracks").and_then(|t| t.as_array()).cloned().unwrap_or_default();
        // Keep the original order: embedded tracks stay in place, bare refs are
        // resolved afterwards and slotted back into their positions.
        enum Slot {
            Track(Track),
            Ref(String),
        }
        let mut slots: Vec<Slot> = Vec::new();
        let mut refs: Vec<String> = Vec::new();
        for e in &entries {
            let embedded = e.get("track").filter(|t| t.is_object());
            let mut pushed = false;
            if let Some(t) = embedded {
                if let Ok(track) = serde_json::from_value::<Track>(t.clone()) {
                    if !track.id.is_empty() && !track.title.is_empty() {
                        slots.push(Slot::Track(track));
                        pushed = true;
                    }
                }
            }
            if pushed {
                continue;
            }
            if let Ok(track) = serde_json::from_value::<Track>(e.clone()) {
                if !track.id.is_empty() && !track.title.is_empty() {
                    slots.push(Slot::Track(track));
                    continue;
                }
            }
            if let Some(r) = ref_from_value(e) {
                refs.push(r.clone());
                slots.push(Slot::Ref(r));
            }
        }
        let mut by_key: HashMap<String, Track> = HashMap::new();
        if !refs.is_empty() {
            for t in self.resolve_refs(&refs).await? {
                by_key.insert(t.ref_id(), t.clone());
                by_key.insert(t.id.clone(), t);
            }
        }
        let mut tracks = Vec::new();
        for slot in slots {
            match slot {
                Slot::Track(t) => tracks.push(t),
                Slot::Ref(r) => {
                    if let Some(t) = by_key.get(&r) {
                        tracks.push(t.clone());
                    } else if let Some(t) = by_key.get(r.split(':').next().unwrap_or(&r)) {
                        tracks.push(t.clone());
                    }
                }
            }
        }
        Ok((title, tracks))
    }

    // ---------- My Wave (Rotor sessions) ----------

    async fn parse_wave_batch(&self, result: &Value) -> WaveBatch {
        let get_str = |v: &Value, keys: &[&str]| -> Option<String> {
            for k in keys {
                let s = value_str(v, k);
                if !s.is_empty() {
                    return Some(s);
                }
            }
            None
        };
        let mut session_id = get_str(result, &["radioSessionId", "sessionId", "radio_session_id"]);
        if session_id.is_none() {
            if let Some(sess) = result.get("session") {
                session_id = get_str(sess, &["radioSessionId", "sessionId", "radio_session_id"]);
            }
        }
        let batch_id = get_str(result, &["batchId", "batch_id"]);
        let unknown_session = result
            .get("unknownSession")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
            || value_str(result, "unknownSession") == "true";

        let seq: Vec<Value> = ["sequence", "tracks", "items"]
            .iter()
            .find_map(|k| result.get(*k).and_then(|v| v.as_array()).cloned())
            .unwrap_or_default();
        let mut tracks: Vec<Track> = Vec::new();
        let mut refs: Vec<String> = Vec::new();
        for item in &seq {
            if value_str(item, "type") == "clip" {
                continue;
            }
            let cand = item
                .get("track")
                .filter(|t| t.is_object())
                .cloned()
                .unwrap_or_else(|| item.clone());
            if let Ok(t) = serde_json::from_value::<Track>(cand.clone()) {
                if !t.id.is_empty()
                    && (!t.title.is_empty() || !t.artists.is_empty() || !t.albums.is_empty())
                {
                    tracks.push(t);
                    continue;
                }
                if !t.id.is_empty() {
                    if let Some(r) = ref_from_value(&cand).or_else(|| ref_from_value(item)) {
                        refs.push(r);
                    }
                    continue;
                }
            }
            if let Some(r) = ref_from_value(item) {
                refs.push(r);
            }
        }
        if !refs.is_empty() {
            if let Ok(resolved) = self.resolve_refs(&refs).await {
                tracks.extend(resolved);
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        tracks.retain(|t| seen.insert(t.ref_id()));
        WaveBatch {
            session_id,
            batch_id,
            tracks,
            unknown_session,
        }
    }

    /// Creates a Rotor session for "My Wave" (`user:onyourwave` plus optional
    /// setting seeds) and sends the radioStarted event, best-effort.
    pub async fn wave_session_new(
        &self,
        seeds: &[String],
        queue_refs: &[String],
    ) -> Result<WaveBatch, String> {
        let body = json!({
            "seeds": seeds,
            "queue": queue_refs,
            "includeTracksInResponse": true,
        });
        let result = self.post_json("/rotor/session/new", body).await?;
        let batch = self.parse_wave_batch(&result).await;
        if let Some(sid) = &batch.session_id {
            let _ = self
                .wave_feedback(sid, "radioStarted", None, None, batch.batch_id.as_deref())
                .await;
        }
        Ok(batch)
    }

    /// Next batch of an existing Rotor session. `queue_refs` = already played
    /// track refs; the server must not repeat them.
    pub async fn wave_session_tracks(
        &self,
        session_id: &str,
        queue_refs: &[String],
    ) -> Result<WaveBatch, String> {
        let body = json!({ "queue": queue_refs });
        let result = self
            .post_json(&format!("/rotor/session/{session_id}/tracks"), body)
            .await?;
        Ok(self.parse_wave_batch(&result).await)
    }

    /// Best-effort session feedback: radioStarted / trackStarted /
    /// trackFinished / skip / like / unlike.
    pub async fn wave_feedback(
        &self,
        session_id: &str,
        event_type: &str,
        track_ref: Option<&str>,
        total_played_seconds: Option<f32>,
        batch_id: Option<&str>,
    ) -> Result<(), String> {
        let mut event = json!({
            "type": event_type,
            "timestamp": iso_now(),
        });
        if let Some(r) = track_ref {
            event["trackId"] = json!(r);
        }
        if let Some(t) = total_played_seconds {
            event["totalPlayedSeconds"] = json!(t);
        }
        let mut body = json!({ "event": event });
        if let Some(b) = batch_id {
            body["batchId"] = json!(b);
        }
        self.post_json(&format!("/rotor/session/{session_id}/feedback"), body)
            .await?;
        Ok(())
    }

    // ---------- search / catalog ----------

    pub async fn search(&self, query: &str) -> Result<SearchData, String> {
        let result = self
            .get_result(
                "/search",
                &[
                    ("text", query.to_string()),
                    ("type", "all".to_string()),
                    ("page", "0".to_string()),
                ],
            )
            .await?;
        let section = |name: &str| -> Vec<Value> {
            result
                .get(name)
                .and_then(|s| s.get("results"))
                .and_then(|r| r.as_array())
                .cloned()
                .unwrap_or_default()
        };
        let tracks: Vec<Track> = section("tracks")
            .into_iter()
            .filter_map(|v| serde_json::from_value(v).ok())
            .collect();
        let albums: Vec<AlbumSummary> = section("albums")
            .iter()
            .map(|a| AlbumSummary {
                id: match a.get("id") {
                    Some(Value::Number(n)) => n.to_string(),
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                },
                title: value_str(a, "title"),
                artists: a
                    .get("artists")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default(),
                year: a.get("year").and_then(|y| y.as_i64()),
                cover_uri: value_str(a, "coverUri"),
                genre: value_str(a, "genre"),
                track_count: value_u64(a.get("trackCount")).unwrap_or(0),
            })
            .filter(|a| !a.id.is_empty())
            .collect();
        let artists: Vec<ArtistSummary> = section("artists")
            .iter()
            .map(|a| ArtistSummary {
                id: match a.get("id") {
                    Some(Value::Number(n)) => n.to_string(),
                    Some(Value::String(s)) => s.clone(),
                    _ => String::new(),
                },
                name: value_str(a, "name"),
            })
            .filter(|a| !a.id.is_empty())
            .collect();
        Ok(SearchData { tracks, albums, artists })
    }

    pub async fn album_with_tracks(&self, album_id: &str) -> Result<AlbumInfo, String> {
        let result = self
            .get_result(&format!("/albums/{album_id}/with-tracks"), &[])
            .await?;
        let mut info = AlbumInfo {
            id: album_id.to_string(),
            title: value_str(&result, "title"),
            artists: result
                .get("artists")
                .and_then(|v| serde_json::from_value(v.clone()).ok())
                .unwrap_or_default(),
            year: result.get("year").and_then(|y| y.as_i64()),
            cover_uri: value_str(&result, "coverUri"),
            genre: value_str(&result, "genre"),
            tracks: Vec::new(),
        };
        let mut tracks = Vec::new();
        let mut refs = Vec::new();
        if let Some(volumes) = result.get("volumes").and_then(|v| v.as_array()) {
            for vol in volumes {
                if let Some(items) = vol.as_array() {
                    for item in items {
                        match serde_json::from_value::<Track>(item.clone()) {
                            Ok(t) if !t.title.is_empty() => tracks.push(t),
                            Ok(t) => {
                                let album_part = t
                                    .albums
                                    .first()
                                    .map(|a| a.id.clone())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| album_id.to_string());
                                refs.push(format!("{}:{}", t.id, album_part));
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
        }
        if tracks.is_empty() && !refs.is_empty() {
            tracks = self.resolve_refs(&refs).await?;
        }
        info.tracks = tracks;
        Ok(info)
    }

    pub async fn artist_tracks(
        &self,
        artist_id: &str,
    ) -> Result<(String, Vec<Track>, Option<String>), String> {
        let result = self
            .get_result(
                &format!("/artists/{artist_id}/tracks"),
                &[
                    ("page", "0".to_string()),
                    ("page-size", "40".to_string()),
                    ("page_size", "40".to_string()),
                ],
            )
            .await?;
        let name = result
            .get("artist")
            .map(|a| value_str(a, "name"))
            .unwrap_or_default();
        // Artist photo: artist.cover is {uri} in the API (sometimes a plain string).
        let cover_uri = result
            .get("artist")
            .and_then(|a| a.get("cover"))
            .and_then(|c| match c {
                Value::Object(_) => Some(value_str(c, "uri")),
                Value::String(st) => Some(st.clone()),
                _ => None,
            })
            .filter(|st| !st.is_empty());
        let refs = extract_refs(&result);
        let tracks = self.resolve_refs(&refs).await?;
        Ok((name, tracks, cover_uri))
    }

    // ---------- likes (write) ----------

    pub async fn like_track(&self, uid: u64, track_ref: &str) -> Result<(), String> {
        self.post_form(
            &format!("/users/{uid}/likes/tracks/add-multiple"),
            &[("track-ids", track_ref.to_string())],
        )
        .await?;
        Ok(())
    }

    pub async fn unlike_track(&self, uid: u64, track_ref: &str) -> Result<(), String> {
        self.post_form(
            &format!("/users/{uid}/likes/tracks/remove"),
            &[("track-ids", track_ref.to_string())],
        )
        .await?;
        Ok(())
    }

    // ---------- streaming ----------

    /// Resolves a playable (short-lived) stream URL for mpv.
    /// Best-effort lyrics: signed GET /tracks/{id}/lyrics?format=LRC|TEXT
    /// returns only a downloadUrl; the text itself (plain or LRC with
    /// timestamps) is fetched from that URL. Requires auth.
    pub async fn lyrics_full(&self, track_id: &str) -> Result<TrackLyrics, String> {
        let mut last_err = "текст не найден".to_string();
        for format in ["LRC", "TEXT"] {
            match self.lyrics_one(track_id, format).await {
                Ok(t) if !t.lines.is_empty() => return Ok(t),
                Ok(_) => continue,
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    async fn lyrics_one(&self, track_id: &str, format: &str) -> Result<TrackLyrics, String> {
        let numeric = track_id.split(':').next().unwrap_or(track_id);
        // Sign like the Android client: HMAC-SHA256(key, "{trackId}{ts}"), base64.
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let (ts_s, sign) = {
            use base64::{engine::general_purpose::STANDARD, Engine as _};
            use hmac::{Hmac, Mac};
            use sha2::Sha256;
            type HmacSha256 = Hmac<Sha256>;
            let mut mac = HmacSha256::new_from_slice(b"p93jhgh689SBReK6ghtw62")
                .map_err(|e| e.to_string())?;
            mac.update(format!("{numeric}{ts}").as_bytes());
            (ts.to_string(), STANDARD.encode(mac.finalize().into_bytes()))
        };
        let result = self
            .get_result(
                &format!("/tracks/{numeric}/lyrics"),
                &[
                    ("format", format.to_string()),
                    ("timeStamp", ts_s),
                    ("sign", sign),
                ],
            )
            .await?;
        let download_url = value_str(&result, "downloadUrl");
        let writers: Vec<String> = result
            .get("writers")
            .and_then(|w| w.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|w| match w {
                        Value::String(x) => Some(x.clone()),
                        other => {
                            let n = value_str(other, "name");
                            if n.is_empty() { None } else { Some(n) }
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        let source = match result.get("major") {
            Some(Value::String(x)) => x.clone(),
            Some(v) => {
                let n = value_str(v, "name");
                if n.is_empty() { value_str(v, "id") } else { n }
            }
            None => String::new(),
        };
        if download_url.is_empty() {
            return Err("текст не найден (API не отдал downloadUrl)".to_string());
        }
        // Fetch the text file itself (with the same auth/client headers).
        let resp = self
            .auth_header(self.http.get(&download_url))
            .send()
            .await
            .map_err(|e| format!("сеть: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} при загрузке текста", resp.status()));
        }
        let text = resp
            .text()
            .await
            .map_err(|e| format!("не прочитался текст: {e}"))?;
        let lines = parse_lyrics_text(&text, format == "LRC");
        if lines.is_empty() {
            return Err("текст не найден (пустой файл текста)".to_string());
        }
        let timed = lines.iter().any(|l| l.time.is_some());
        Ok(TrackLyrics {
            lines,
            timed,
            writers,
            source,
            download_url,
        })
    }

    /// Back-compat plain-lines API used by the Iced UI.
    pub async fn lyrics(&self, track_id: &str) -> Result<Vec<String>, String> {
        let full = self.lyrics_full(track_id).await?;
        Ok(full
            .lines
            .into_iter()
            .map(|l| l.text)
            .collect::<Vec<_>>())
    }

    pub async fn stream_url(&self, track_id: &str) -> Result<String, String> {
        let result = self
            .get_result(
                &format!("/tracks/{track_id}/download-info"),
                &[("can_use_download_info", "1".to_string())],
            )
            .await?;
        let variants = result.as_array().cloned().unwrap_or_default();
        if variants.is_empty() {
            return Err("API не отдал варианты загрузки трека".into());
        }

        let mut best: Option<(Value, i64, i32)> = None; // (variant, bitrate, codec_rank)
        let mut has_preview = false;
        for v in &variants {
            let info_url = value_str(v, "downloadInfoUrl");
            if info_url.is_empty() {
                continue;
            }
            let preview = v.get("preview").and_then(|p| p.as_bool()).unwrap_or(false);
            if preview {
                has_preview = true;
                continue;
            }
            let bitrate = value_u64(v.get("bitrateInKbps")).unwrap_or(0) as i64;
            let codec = value_str(v, "codec");
            let rank = match codec.as_str() {
                "mp3" => 3,
                "aac" => 2,
                _ => 1,
            };
            let cand = (rank, bitrate);
            match &best {
                None => best = Some((v.clone(), bitrate, rank)),
                Some((_, bb, br)) => {
                    if cand > (*br, *bb) {
                        best = Some((v.clone(), bitrate, rank));
                    }
                }
            }
        }

        let Some((variant, _, _)) = best else {
            if has_preview {
                return Err(
                    "Доступно только 30-секундное превью. Для полных треков нужна подписка Яндекс Плюс "
                        .into(),
                );
            }
            return Err("Нет доступных вариантов загрузки".into());
        };

        let info_url = value_str(&variant, "downloadInfoUrl");
        // Modern direct HLS variant: mpv can play it as-is.
        if info_url.contains(".m3u8") {
            return Ok(info_url);
        }

        let xml = self.get_text(&info_url).await?;
        let host = xml_tag(&xml, "host").ok_or("в XML нет <host>")?;
        let path = xml_tag(&xml, "path").ok_or("в XML нет <path>")?;
        let ts = xml_tag(&xml, "ts").ok_or("в XML нет <ts>")?;
        let s = xml_tag(&xml, "s").ok_or("в XML нет <s>")?;

        let path_tail = path.strip_prefix('/').unwrap_or(&path);
        let signature_input = format!("{SALT}{path_tail}{s}");
        let sign = format!("{:x}", md5::compute(signature_input.as_bytes()));
        Ok(format!("https://{host}/get-mp3/{sign}/{ts}{path}"))
    }
}

// ---------- misc helpers ----------

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max])
    }
}

fn xml_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim().to_string())
}

/// Extracts "id:albumId" refs from assorted list shapes:
/// library.tracks[], tracks[] (objects or "id:album" strings).
/// Builds an "id[:albumId]" ref from any of the shapes the API uses for
/// library/playlist entries: string, number, {id, albumId}, {trackId, ...},
/// {track: {...}}, {album: {id}} wrappers, etc.
fn ref_from_value(v: &Value) -> Option<String> {
    if let Some(s) = v.as_str() {
        let s = s.trim();
        return (!s.is_empty()).then(|| s.to_string());
    }
    if let Some(n) = v.as_u64() {
        return Some(n.to_string());
    }
    let mut candidates: Vec<&Value> = vec![v];
    if let Some(t) = v.get("track") {
        candidates.push(t);
    }
    for cand in candidates {
        let id = ["id", "trackId", "track_id"]
            .iter()
            .find_map(|k| {
                let s = value_str(cand, k);
                (!s.is_empty()).then_some(s)
            })
            .or_else(|| cand.get("id").and_then(|x| x.as_u64()).map(|n| n.to_string()));
        let Some(id) = id else { continue };
        let mut album_id = ["albumId", "album_id"]
            .iter()
            .find_map(|k| {
                let s = value_str(cand, k);
                (!s.is_empty()).then_some(s)
            })
            .unwrap_or_default();
        if album_id.is_empty() {
            if let Some(a) = cand.get("album").filter(|a| a.is_object()) {
                album_id = value_str(a, "id");
            }
        }
        if album_id.is_empty() {
            if let Some(albums) = cand.get("albums").and_then(|a| a.as_array()) {
                if let Some(a) = albums.first() {
                    album_id = value_str(a, "id");
                }
            }
        }
        return Some(if album_id.is_empty() {
            id
        } else {
            format!("{id}:{album_id}")
        });
    }
    None
}

fn extract_refs(v: &Value) -> Vec<String> {
    let arr: Vec<Value> = if let Some(t) = v.get("library").and_then(|l| l.get("tracks")).and_then(|t| t.as_array()) {
        t.clone()
    } else if let Some(t) = v.get("tracks").and_then(|t| t.as_array()) {
        t.clone()
    } else if let Some(t) = v.get("items").and_then(|t| t.as_array()) {
        t.clone()
    } else if let Some(a) = v.as_array() {
        a.clone()
    } else {
        Vec::new()
    };
    let mut out = Vec::new();
    for item in &arr {
        if let Some(r) = ref_from_value(item) {
            out.push(r);
        }
    }
    out
}

/// Convenience for CLI debugging.
pub fn _json_pretty(v: &Value) -> String {
    serde_json::to_string_pretty(&json!(v)).unwrap_or_default()
}
