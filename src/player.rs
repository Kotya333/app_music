//! External playback with JSON IPC control.
//!
//! Primary backend: mpv (searched via MPV_BIN env var, PATH, and well-known
//! Windows install locations). Control is JSON IPC: a Unix socket on
//! Unix-likes, a named pipe on Windows. If mpv is unavailable we fall back to
//! ffplay (no IPC: pause/seek are no-ops, track switching restarts the process).

use serde_json::json;
#[cfg(any(unix, windows))]
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[cfg(unix)]
type IpcStream = std::os::unix::net::UnixStream;
#[cfg(windows)]
type IpcStream = std::fs::File;
#[cfg(not(any(unix, windows)))]
type IpcStream = ();

#[derive(Debug, Clone)]
pub enum PlayerEvent {
    Ended,
    Position(f32),
    Paused(bool),
}

pub struct MpvPlayer {
    child: Child,
    #[allow(dead_code)]
    writer: Option<IpcStream>,
    #[allow(dead_code)]
    socket_path: String,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn ipc_address() -> String {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    #[cfg(unix)]
    {
        let p = std::env::temp_dir().join(format!(
            "yandex-music-rust-{}-{}.sock",
            std::process::id(),
            n
        ));
        let _ = std::fs::remove_file(&p);
        return p.display().to_string();
    }
    #[cfg(windows)]
    {
        return format!(r"\\.\pipe\yandex-music-rust-{}-{}", std::process::id(), n);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = n;
        String::new()
    }
    #[allow(unreachable_code)]
    String::new()
}

#[cfg(any(unix, windows))]
fn try_connect_ipc(address: &str) -> Option<IpcStream> {
    #[cfg(unix)]
    {
        std::os::unix::net::UnixStream::connect(address).ok()
    }
    #[cfg(windows)]
    {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(address)
            .ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = address;
        None
    }
}

#[cfg(any(unix, windows))]
fn attach_reader(mut stream: IpcStream, events: Sender<PlayerEvent>) -> Option<IpcStream> {
    let mut read_half = stream.try_clone().ok()?;
    let _ = writeln!(stream, "{}", json!({"command": ["observe_property", 1, "time-pos"]}));
    let _ = writeln!(stream, "{}", json!({"command": ["observe_property", 2, "pause"]}));
    let _ = stream.flush();

    std::thread::spawn(move || {
        let reader = BufReader::new(&mut read_half);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            match v.get("event").and_then(|e| e.as_str()) {
                Some("end-file") => {
                    let reason = v.get("reason").and_then(|r| r.as_str()).unwrap_or("");
                    if reason == "eof" {
                        let _ = events.send(PlayerEvent::Ended);
                    }
                }
                Some("property-change") => {
                    let name = v.get("name").and_then(|n| n.as_str()).unwrap_or("");
                    if name == "time-pos" {
                        if let Some(pos) = v.get("data").and_then(|d| d.as_f64()) {
                            let _ = events.send(PlayerEvent::Position(pos as f32));
                        }
                    } else if name == "pause" {
                        if let Some(p) = v.get("data").and_then(|d| d.as_bool()) {
                            let _ = events.send(PlayerEvent::Paused(p));
                        }
                    }
                }
                _ => {}
            }
        }
    });

    Some(stream)
}

#[allow(dead_code)]
fn env_path(var: &str) -> Option<PathBuf> {
    std::env::var(var)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
}

#[allow(dead_code)]
fn push_candidate(list: &mut Vec<PathBuf>, base: Option<PathBuf>, rel: &str) {
    if let Some(base) = base {
        list.push(base.join(rel));
    }
}

fn mpv_candidates() -> Vec<PathBuf> {
    if let Ok(p) = std::env::var("MPV_BIN") {
        if !p.trim().is_empty() {
            return vec![PathBuf::from(p.trim())];
        }
    }
    let mut v = vec![PathBuf::from("mpv")];
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            push_candidate(&mut v, env_path(var), r"mpv\mpv.exe");
            push_candidate(&mut v, env_path(var), r"MPV Player\mpv.exe");
        }
        push_candidate(&mut v, env_path("LOCALAPPDATA"), r"Programs\mpv\mpv.exe");
        push_candidate(&mut v, env_path("LOCALAPPDATA"), r"Programs\MPV Player\mpv.exe");
        push_candidate(
            &mut v,
            env_path("LOCALAPPDATA"),
            r"Microsoft\WinGet\Links\mpv.exe",
        );
        push_candidate(&mut v, env_path("USERPROFILE"), r"scoop\apps\mpv\current\mpv.exe");
        push_candidate(&mut v, env_path("USERPROFILE"), r"scoop\shims\mpv.exe");
        v.push(PathBuf::from(r"C:\msys64\mingw64\bin\mpv.exe"));
    }
    v
}

fn ffplay_candidates() -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from("ffplay")];
    #[cfg(windows)]
    {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            push_candidate(&mut v, env_path(var), r"ffmpeg\bin\ffplay.exe");
        }
        push_candidate(
            &mut v,
            env_path("LOCALAPPDATA"),
            r"Microsoft\WinGet\Links\ffplay.exe",
        );
        push_candidate(&mut v, env_path("USERPROFILE"), r"scoop\shims\ffplay.exe");
        v.push(PathBuf::from(r"C:\msys64\mingw64\bin\ffplay.exe"));
    }
    v
}

fn missing_player_message(err: Option<std::io::Error>) -> String {
    let detail = err.map(|e| e.to_string()).unwrap_or_default();
    #[cfg(windows)]
    {
        return format!(
            "Не найден плеер для звука (mpv/ffplay): {detail}. Установите mpv одной командой: \
             winget install -e --id shinchiro.mpv — потом переоткройте приложение. \
             Или укажите путь к mpv.exe через переменную MPV_BIN."
        );
    }
    #[cfg(not(windows))]
    format!("Не найден mpv/ffplay: {detail}. Установите mpv (apt install mpv / brew install mpv) или укажите MPV_BIN")
}

fn base_command(bin: &PathBuf) -> Command {
    let mut cmd = Command::new(bin);
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    cmd
}

impl MpvPlayer {
    pub fn start(url: &str, events: Sender<PlayerEvent>) -> Result<Self, String> {
        let ipc = ipc_address();
        let mut last_err: Option<std::io::Error> = None;

        // --- Primary: mpv ---
        for cand in mpv_candidates() {
            let mut cmd = base_command(&cand);
            cmd.arg("--no-video")
                .arg("--no-terminal")
                .arg("--really-quiet")
                .arg("--cache=yes")
                .arg("--network-timeout=15");
            #[cfg(any(unix, windows))]
            if !ipc.is_empty() {
                cmd.arg(format!("--input-ipc-server={ipc}"));
            }
            cmd.arg(url);

            match cmd.spawn() {
                Ok(mut child) => {
                    #[cfg(any(unix, windows))]
                    let writer = {
                        let mut connected = None;
                        for _ in 0..60 {
                            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                                return Err(format!(
                                    "mpv завершился сразу со статусом {status}. Проверьте установку mpv / MPV_BIN"
                                ));
                            }
                            if let Some(stream) = try_connect_ipc(&ipc) {
                                connected = Some(stream);
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(50));
                        }
                        match connected {
                            Some(stream) => attach_reader(stream, events.clone()),
                            None => {
                                #[cfg(unix)]
                                return Err(
                                    "mpv не поднял IPC-сокет за 3 секунды".to_string()
                                );
                                #[cfg(windows)]
                                None // Без IPC: звук играет, пауза/перемотка недоступны.
                            }
                        }
                    };
                    #[cfg(not(any(unix, windows)))]
                    let writer: Option<IpcStream> = None;
                    let _ = &events;

                    return Ok(Self {
                        child,
                        writer,
                        socket_path: ipc.clone(),
                    });
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        // --- Fallback: ffplay (без IPC) ---
        for cand in ffplay_candidates() {
            let mut cmd = base_command(&cand);
            cmd.arg("-nodisp")
                .arg("-loglevel")
                .arg("quiet")
                .arg("-autoexit")
                .arg(url);
            match cmd.spawn() {
                Ok(mut child) => {
                    std::thread::sleep(Duration::from_millis(250));
                    match child.try_wait() {
                        Ok(None) => {
                            return Ok(Self {
                                child,
                                writer: None,
                                socket_path: String::new(),
                            });
                        }
                        Ok(Some(_status)) => {
                            last_err = Some(std::io::Error::new(
                                std::io::ErrorKind::Other,
                                "ffplay завершился сразу",
                            ));
                        }
                        Err(e) => last_err = Some(e),
                    }
                }
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        Err(missing_player_message(last_err))
    }

    fn command(&mut self, value: serde_json::Value) {
        #[cfg(any(unix, windows))]
        if let Some(w) = self.writer.as_mut() {
            let _ = writeln!(w, "{value}");
            let _ = w.flush();
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = value;
        }
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.command(json!({"command": ["set_property", "pause", paused]}));
    }

    pub fn seek(&mut self, seconds: f32) {
        self.command(json!({"command": ["set_property", "time-pos", seconds]}));
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.command(json!({"command": ["set_property", "volume", volume]}));
    }

    pub fn stop(&mut self) {
        self.command(json!({"command": ["quit"]}));
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.socket_path);
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(unix)]
        let _ = std::fs::remove_file(&self.socket_path);
    }
}
