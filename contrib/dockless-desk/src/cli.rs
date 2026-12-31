//! Docker CLI access via the Dockless Unix socket.
use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

fn docker_binary() -> Result<&'static str, String> {
    [
        "/Library/Application Support/Dockless/bin/docker",
        "/opt/homebrew/bin/docker",
        "/usr/local/bin/docker",
    ]
    .into_iter()
    .find(|p| std::path::Path::new(p).is_file())
    .ok_or_else(|| crate::i18n::tr("Lokaler Docker-Client fehlt.").into())
}
const PATH_VAL: &str = "/Library/Application Support/Dockless/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin";
const UNSET_ENV: [&str; 7] = [
    "DOCKER_CONTEXT",
    "DOCKER_HOST",
    "DOCKER_CONFIG",
    "DOCKER_TLS_VERIFY",
    "DOCKER_CERT_PATH",
    "DOCKER_API_VERSION",
    "DOCKER_TLS",
];
const STDOUT_CAP: usize = 8 * 1024 * 1024;
const STDERR_CAP: usize = 4 * 1024;
const LOGS_CAP: usize = 256 * 1024;
const CHUNK: usize = 8 * 1024;
const READER_WAIT: Duration = Duration::from_millis(500);

/// Bounded memory sink, keeps the tail on overflow and notes truncation.
struct Sink {
    buf: Mutex<Vec<u8>>,
    trunc: AtomicBool,
    max: usize,
}

impl Sink {
    fn new(max: usize) -> Arc<Self> {
        Arc::new(Self {
            buf: Mutex::new(Vec::new()),
            trunc: AtomicBool::new(false),
            max,
        })
    }
    fn push(&self, chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        let mut buf = self.buf.lock().expect("Sink-Lock");
        buf.extend_from_slice(chunk);
        if buf.len() > self.max {
            let excess = buf.len() - self.max;
            buf.drain(..excess);
            self.trunc.store(true, Ordering::Relaxed);
        }
    }
    fn take(&self) -> (String, bool) {
        let buf = self.buf.lock().expect("Sink-Lock");
        (
            String::from_utf8_lossy(&buf).into_owned(),
            self.trunc.load(Ordering::Relaxed),
        )
    }
}

/// Reads until pipe end and signals completion via the sender.
fn spawn_reader<R: Read + Send + 'static>(
    mut r: R,
    sink: Arc<Sink>,
    done: Sender<()>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut chunk = vec![0u8; CHUNK];
        while let Ok(n) = r.read(&mut chunk) {
            if n == 0 {
                break;
            }
            sink.push(&chunk[..n]);
        }
        let _ = done.send(());
    })
}

/// Waits for reader end with a timeout, never hangs on a blocked pipe.
fn wait_readers(dones: &[Receiver<()>]) {
    let deadline = Instant::now() + READER_WAIT;
    for rx in dones {
        let remain = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remain) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => {}
            Err(RecvTimeoutError::Timeout) => break,
        }
    }
}

fn kill_and_reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn run_cmd(
    program: &str,
    args: &[&str],
    timeout_secs: u64,
    out_max: usize,
    err_max: usize,
    merge: bool,
) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.env("PATH", PATH_VAL);
    for k in UNSET_ENV {
        cmd.env_remove(k);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args(args);
    let mut child: Child = cmd
        .spawn()
        .map_err(|e| crate::localized!("Konnte {program} nicht starten: {e}", program, e))?;
    let out_sink = Sink::new(out_max);
    let err_sink = if merge {
        out_sink.clone()
    } else {
        Sink::new(err_max)
    };
    let (out_tx, out_done) = std::sync::mpsc::channel::<()>();
    let (err_tx, err_done) = std::sync::mpsc::channel::<()>();
    let out_t = spawn_reader(
        child.stdout.take().expect("stdout"),
        out_sink.clone(),
        out_tx,
    );
    let err_t = spawn_reader(
        child.stderr.take().expect("stderr"),
        err_sink.clone(),
        err_tx,
    );

    let deadline = Instant::now() + Duration::from_secs(timeout_secs);
    let status: ExitStatus = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() >= deadline => {
                kill_and_reap(&mut child);
                wait_readers(&[out_done, err_done]);
                let _ = (out_t, err_t);
                return Err(crate::localized!(
                    "Zeitüberschreitung nach {timeout_secs}s (Prozess beendet).",
                    timeout_secs
                ));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                kill_and_reap(&mut child);
                wait_readers(&[out_done, err_done]);
                let _ = (out_t, err_t);
                return Err(crate::localized!(
                    "Fehler beim Warten auf {program}: {e}",
                    program,
                    e
                ));
            }
        }
    };
    wait_readers(&[out_done, err_done]);
    let _ = (out_t, err_t);
    let (out, out_trunc) = out_sink.take();
    let (err, _) = err_sink.take();
    if status.success() {
        let mut text = out;
        if out_trunc {
            text.push_str(crate::i18n::tr("\n… (Ausgabe wegen Größenlimit gekürzt)"));
        }
        Ok(text)
    } else {
        let code = match status.code() {
            Some(c) => crate::localized!("Exit-Code {c}", c),
            None => crate::i18n::tr("durch Signal beendet").to_string(),
        };
        let err = err.trim();
        let err = if err.is_empty() {
            crate::i18n::tr("keine Fehlerausgabe")
        } else {
            err
        };
        Err(crate::localized!(
            "{program} fehlgeschlagen ({code}): {err}",
            program,
            code,
            err
        ))
    }
}

// Keep subsequent actions tied to the same local endpoint as the snapshot.
pub fn docker_host() -> Result<&'static str, String> {
    use std::{os::unix::fs::FileTypeExt, path::PathBuf, sync::OnceLock};
    static ENDPOINT: OnceLock<String> = OnceLock::new();
    if let Some(value) = ENDPOINT.get() {
        return Ok(value);
    }
    let home =
        PathBuf::from(std::env::var_os("HOME").ok_or(crate::i18n::tr("HOME nicht gesetzt."))?);
    let mut candidates = vec![home.join(".docker/run/dockless.sock")];
    if let Some(base) = std::env::var_os("DOCKLESS_HOME").filter(|p| !p.is_empty()) {
        candidates.push(PathBuf::from(base).join("docker.sock"));
    }
    let agent = home.join("Library/LaunchAgents/dev.tnayuki.dockless.plist");
    if agent.is_file()
        && let Ok(result) = Command::new("/usr/bin/plutil")
            .args([
                "-extract",
                "Sockets.Listeners.SockPathName",
                "raw",
                "-o",
                "-",
            ])
            .arg(agent)
            .output()
        && result.status.success()
        && let Ok(path) = String::from_utf8(result.stdout)
    {
        candidates.push(PathBuf::from(path.trim_end()));
    }
    candidates.push(home.join(".dockless/docker.sock"));
    let socket = candidates
        .iter()
        .find(|p| p.is_absolute() && p.metadata().is_ok_and(|m| m.file_type().is_socket()))
        .ok_or(crate::i18n::tr("Kein Dockless-Socket gefunden."))?;
    Ok(ENDPOINT.get_or_init(|| format!("unix://{}", socket.display())))
}

fn with_host<'a>(host: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let mut v = Vec::with_capacity(args.len() + 2);
    v.push("--host");
    v.push(host);
    v.extend_from_slice(args);
    v
}

/// Runs docker with pinned host socket (8 MiB stdout, 4 KiB stderr).
pub fn docker(args: &[&str], timeout_secs: u64) -> Result<String, String> {
    let host = docker_host()?;
    run_cmd(
        docker_binary()?,
        &with_host(host, args),
        timeout_secs,
        STDOUT_CAP,
        STDERR_CAP,
        false,
    )
}

/// Last 300 lines with timestamp, combined output capped at 256 KiB.
pub fn logs(id: &str) -> Result<String, String> {
    let id = id.trim();
    if !valid_id(id) {
        return Err(crate::i18n::tr("Ungültige Container-ID.").to_string());
    }
    let host = docker_host()?;
    run_cmd(
        docker_binary()?,
        &with_host(host, &["logs", "--tail", "300", "--timestamps", id]),
        30,
        LOGS_CAP,
        LOGS_CAP,
        true,
    )
}

/// Strictly 12-64 lowercase hex digits, no leading dash.
fn valid_id(id: &str) -> bool {
    (12..=64).contains(&id.len())
        && !id.starts_with('-')
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_laeuft() {
        let out = run_cmd(
            "/bin/echo",
            &["dockless-test"],
            5,
            STDOUT_CAP,
            STDERR_CAP,
            false,
        )
        .expect("echo muss gelingen");
        assert_eq!(out, "dockless-test\n");
    }

    #[test]
    fn timeout_wird_erzwungen() {
        let err = run_cmd("/bin/sleep", &["5"], 1, STDOUT_CAP, STDERR_CAP, false).unwrap_err();
        assert!(err.contains("Zeitüberschreitung"));
        assert!(!err.contains("5"), "keine Argumente in Fehlern");
    }

    #[test]
    fn fehlerstatus_wird_gemeldet() {
        let err = run_cmd(
            "/usr/bin/false",
            &["--dockless-probe-flag"],
            5,
            STDOUT_CAP,
            STDERR_CAP,
            false,
        )
        .unwrap_err();
        assert!(err.contains("fehlgeschlagen"));
        assert!(err.contains("Exit-Code"));
        assert!(
            !err.contains("--dockless-probe-flag"),
            "keine Argumente in Fehlern"
        );
    }

    #[test]
    fn sink_behaelt_tail() {
        let s = Sink::new(4);
        s.push(b"abcdefg");
        let (txt, tr) = s.take();
        assert_eq!(txt, "defg");
        assert!(tr);
    }

    #[test]
    fn sink_leerer_push_unveraendert() {
        let s = Sink::new(8);
        s.push(b"");
        let (txt, tr) = s.take();
        assert_eq!(txt, "");
        assert!(!tr);
    }

    #[test]
    fn id_validierung() {
        assert!(valid_id("abc123def456"));
        assert!(valid_id(
            "a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2"
        ));
        assert!(!valid_id("short"));
        assert!(!valid_id(""));
        assert!(!valid_id("-abc123def456"));
        assert!(!valid_id("ABC123DEF456"));
        assert!(!valid_id("abc123def45g"));
        assert!(!valid_id("abc 123def456"));
        assert!(!valid_id("../etc"));
    }

    #[test]
    fn host_wird_vorangestellt() {
        let v = with_host("unix:///tmp/x.sock", &["ps"]);
        assert_eq!(v, vec!["--host", "unix:///tmp/x.sock", "ps"]);
    }
}
