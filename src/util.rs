use chrono::{DateTime, Local, NaiveDate};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Horodatage ISO-8601 -> jour local.
pub fn local_day(ts: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(ts).ok().map(|d| d.with_timezone(&Local).date_naive())
}

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// Premier binaire exécutable trouvé parmi les emplacements usuels.
pub fn find_binary(name: &str) -> Option<PathBuf> {
    let h = home();
    let candidates = [
        h.join(".local/bin").join(name),
        h.join(".claude/local").join(name),
        PathBuf::from("/opt/homebrew/bin").join(name),
        PathBuf::from("/usr/local/bin").join(name),
        h.join(".npm-global/bin").join(name),
    ];
    candidates.into_iter().find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

pub struct CmdOutput {
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Lance une commande avec un environnement propre et un délai maximal.
/// Renvoie `None` si le lancement échoue ou si le délai est dépassé.
pub fn run_with_timeout(bin: &Path, args: &[&str], timeout: Duration) -> Option<CmdOutput> {
    let h = home();
    let workdir = std::env::temp_dir().join("tokenbar-cli");
    let _ = std::fs::create_dir_all(&workdir);
    let mut child = Command::new(bin)
        .args(args)
        .current_dir(&workdir)
        .env(
            "PATH",
            format!("/usr/bin:/bin:/usr/sbin:/sbin:/usr/local/bin:/opt/homebrew/bin:{}/.local/bin", h.display()),
        )
        .env("TERM", "dumb")
        .env("CI", "1")
        .env("NO_COLOR", "1")
        .env_remove("SHELL")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;

    let mut out = child.stdout.take()?;
    let mut err = child.stderr.take()?;
    let t_out = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let t_err = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some(CmdOutput {
        status: status.code(),
        stdout: t_out.join().unwrap_or_default(),
        stderr: t_err.join().unwrap_or_default(),
    })
}

/// Lit les octets ajoutés à un fichier depuis `offset`, en ne gardant que les
/// lignes complètes. Renvoie (texte, nouvel offset).
pub fn read_new_lines(path: &Path, offset: u64) -> Option<(String, u64)> {
    let mut f = File::open(path).ok()?;
    f.seek(SeekFrom::Start(offset)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let last_nl = buf.iter().rposition(|&b| b == b'\n')?;
    buf.truncate(last_nl + 1);
    let consumed = buf.len() as u64;
    Some((String::from_utf8_lossy(&buf).into_owned(), offset + consumed))
}

/// Journal de diagnostic : ~/Library/Logs/TokenBar.log
pub fn log(msg: impl AsRef<str>) {
    use std::io::Write;
    let path = home().join("Library/Logs/TokenBar.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {}", Local::now().format("%H:%M:%S%.3f"), msg.as_ref());
    }
}
