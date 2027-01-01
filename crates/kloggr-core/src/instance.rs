//! One kloggr at a time (klogg: `SingleApplication`, and
//! `sendFilesToPrimaryInstance`).
//!
//! The first kloggr listens on a loopback TCP port and writes the port and
//! a random token to `instance` in the config directory, readable only by
//! its owner. A later kloggr reads it, connects, sends the token and the
//! files it was given, and exits once they arrive. The token keeps other
//! local users' programs from making kloggr open files. A stale file (the
//! first kloggr crashed) just fails to connect: the new kloggr takes over.
//!
//! The message is text: the token, then one absolute path per line, then an
//! empty line. A line `\0session NAME` (a path can't hold a NUL) asks to
//! open a named session (`kloggr --session NAME`), and `\0stdin PATH`
//! (after an optional `\0name NAME`) a capture of standard input to show
//! followed (`cmd | kloggr -`, [`crate::stdin`]). The answer is `ok`. A path that isn't valid Unicode is sent
//! in [`crate::raw_path::encode`]'s escaped form, so it arrives intact.

use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const FILE: &str = "instance";
const TIMEOUT: Duration = Duration::from_secs(2);

/// What a later launch sends.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message {
    pub files: Vec<PathBuf>,
    /// A named session to open (`--session NAME`).
    pub session: Option<String>,
    /// A capture of standard input to show, followed (`kloggr -`).
    pub stdin: Option<Capture>,
}

/// A capture of standard input ([`crate::stdin`]) and its tab's name
/// (`--name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capture {
    pub path: PathBuf,
    pub name: Option<String>,
}

const SESSION_LINE: &str = "\0session ";
const STDIN_LINE: &str = "\0stdin ";
const NAME_LINE: &str = "\0name ";

/// Sends `files` (made absolute) to the running kloggr. `Ok(true)` if one
/// received them; `Ok(false)` if none is running.
pub fn send_to_running(config_dir: &Path, files: &[PathBuf]) -> std::io::Result<bool> {
    send_message(config_dir, files, None, None)
}

/// Like [`send_to_running`], also asking it to open the named session
/// `session`, and to show the capture of standard input `stdin`.
pub fn send_message(
    config_dir: &Path,
    files: &[PathBuf],
    session: Option<&str>,
    stdin: Option<&Capture>,
) -> std::io::Result<bool> {
    let Some((port, token)) = read_instance_file(config_dir) else {
        return Ok(false);
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, TIMEOUT) else {
        return Ok(false);
    };
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let mut message = format!("{token}\n");
    for file in files {
        let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
        // A path with a line break can't be sent; such names don't occur
        // in practice.
        let file = crate::raw_path::encode(&file);
        if !file.contains(['\n', '\r']) {
            message += &file;
            message.push('\n');
        }
    }
    if let Some(name) = session.filter(|n| !n.contains(['\n', '\r'])) {
        message += SESSION_LINE;
        message += name;
        message.push('\n');
    }
    if let Some(capture) = stdin {
        let path = crate::raw_path::encode(&capture.path);
        if !path.contains(['\n', '\r']) {
            if let Some(name) = &capture.name {
                message += NAME_LINE;
                message += &name.replace(['\n', '\r'], " ");
                message.push('\n');
            }
            message += STDIN_LINE;
            message += &path;
            message.push('\n');
        }
    }
    message.push('\n');
    stream.write_all(message.as_bytes())?;
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer)?;
    Ok(answer.trim() == "ok")
}

/// The first kloggr's end: receives the files later launches send.
pub struct Server {
    listener: TcpListener,
    token: String,
    file: PathBuf,
}

impl Server {
    /// Listens, and writes the instance file so that later launches find
    /// this one.
    pub fn start(config_dir: &Path) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let token = random_token();
        std::fs::create_dir_all(config_dir)?;
        let file = config_dir.join(FILE);
        write_private(&file, &format!("{port} {token}\n"))?;
        Ok(Self {
            listener,
            token,
            file,
        })
    }

    /// Waits for launches (blocking: run it on a thread), and hands the
    /// files of each to `received`. Returns when listening fails.
    pub fn serve(&self, mut received: impl FnMut(Message)) {
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else { continue };
            match self.read_message(stream) {
                Ok(Some(files)) => received(files),
                Ok(None) => tracing::warn!("ignored a message with a wrong token"),
                Err(e) => tracing::warn!("cannot read a message from another kloggr: {e}"),
            }
        }
    }

    fn read_message(&self, stream: TcpStream) -> std::io::Result<Option<Message>> {
        stream.set_read_timeout(Some(TIMEOUT))?;
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut token = String::new();
        reader.read_line(&mut token)?;
        if token.trim_end() != self.token {
            return Ok(None);
        }
        let mut message = Message::default();
        let mut name = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 {
                break;
            }
            let line = line.trim_end_matches(['\n', '\r']);
            if line.is_empty() {
                break;
            }
            if let Some(name) = line.strip_prefix(SESSION_LINE) {
                message.session = Some(name.to_owned());
                continue;
            }
            if let Some(text) = line.strip_prefix(NAME_LINE) {
                name = Some(text.to_owned());
                continue;
            }
            if let Some(path) = line.strip_prefix(STDIN_LINE) {
                // Only a capture: a message can't make kloggr delete or
                // follow another file as standard input.
                match crate::raw_path::decode(path).filter(|p| crate::stdin::is_capture(p)) {
                    Some(path) => {
                        message.stdin = Some(Capture {
                            path,
                            name: name.take(),
                        })
                    }
                    None => tracing::warn!("ignored a malformed capture from another kloggr"),
                }
                continue;
            }
            match crate::raw_path::decode(line) {
                Some(file) => message.files.push(file),
                None => tracing::warn!("ignored a malformed path from another kloggr: {line}"),
            }
        }
        (&stream).write_all(b"ok\n")?;
        Ok(Some(message))
    }

    /// Removes the instance file, if it is still this kloggr's.
    pub fn stop(&self) {
        let ours = std::fs::read_to_string(&self.file)
            .is_ok_and(|s| s.split_whitespace().nth(1) == Some(self.token.as_str()));
        if ours {
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// The path of a `file://` URL, as macOS passes files opened from Finder
/// (`application:openURLs:`). `None` for other URLs.
pub fn path_from_file_url(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let decoded = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    Some(PathBuf::from(decoded.into_owned()))
}

fn read_instance_file(config_dir: &Path) -> Option<(u16, String)> {
    let text = std::fs::read_to_string(config_dir.join(FILE)).ok()?;
    let mut parts = text.split_whitespace();
    let port = parts.next()?.parse().ok()?;
    let token = parts.next()?.to_owned();
    Some((port, token))
}

/// 128 random bits as hex. `RandomState` is seeded by the system's random
/// source, which spares a dependency for this one use.
fn random_token() -> String {
    let word = |salt: u64| {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(salt);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        h.finish()
    };
    format!(
        "{:016x}{:016x}",
        word(1),
        word(u64::from(std::process::id()))
    )
}

/// Writes `text` to `path`, readable only by its owner on Unix.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("kloggr-instance-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn no_running_instance() {
        let dir = Dir::new("none");
        assert!(!send_to_running(&dir.0, &[]).unwrap());
        // A stale file: nothing listens on its port.
        std::fs::create_dir_all(&dir.0).unwrap();
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        std::fs::write(dir.0.join(FILE), format!("{port} abc\n")).unwrap();
        assert!(!send_to_running(&dir.0, &[]).unwrap());
    }

    #[test]
    fn sends_files_to_the_running_instance() {
        let dir = Dir::new("send");
        let server = std::sync::Arc::new(Server::start(&dir.0).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.0.join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let serving = server.clone();
        std::thread::spawn(move || serving.serve(move |files| tx.send(files).unwrap()));

        let relative = PathBuf::from("logs/app.log");
        let absolute = PathBuf::from("/var/log/syslog");
        // variar/klogg#223: a name that isn't valid Unicode arrives intact.
        let odd = crate::raw_path::tests::odd_path();
        assert!(
            send_to_running(&dir.0, &[relative.clone(), absolute.clone(), odd.clone()]).unwrap()
        );
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // (On Windows "/var/log/syslog" gets the current drive.)
        let expected = [&relative, &absolute, &odd].map(|p| std::path::absolute(p).unwrap());
        assert_eq!(got.files, expected);
        assert_eq!(got.session, None);
        // No files: the running kloggr is just asked to show itself.
        assert!(send_to_running(&dir.0, &[]).unwrap());
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            Message::default()
        );
        // A named session (`--session`), with or without files.
        assert!(
            send_message(
                &dir.0,
                std::slice::from_ref(&absolute),
                Some("pay ments"),
                None
            )
            .unwrap()
        );
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(got.session.as_deref(), Some("pay ments"));
        assert_eq!(got.files.len(), 1);
        // Standard input (#71): a capture and its tab's name.
        let capture = Capture {
            path: std::env::temp_dir()
                .join("kloggr-stdin-1-1")
                .join("stdin.log"),
            name: Some("build log".into()),
        };
        assert!(send_message(&dir.0, &[], None, Some(&capture)).unwrap());
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(got.stdin.as_ref(), Some(&capture));
        assert!(got.files.is_empty());
        let unnamed = Capture {
            name: None,
            ..capture
        };
        assert!(send_message(&dir.0, &[], None, Some(&unnamed)).unwrap());
        let got = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(got.stdin, Some(unnamed));
        // Any other file is refused as standard input.
        let other = Capture {
            path: absolute.clone(),
            name: None,
        };
        assert!(send_message(&dir.0, &[], None, Some(&other)).unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().stdin, None);

        // A wrong token is refused.
        let (port, _) = read_instance_file(&dir.0).unwrap();
        std::fs::write(dir.0.join(FILE), format!("{port} wrong\n")).unwrap();
        // (The answer is an error or no "ok": the connection is dropped.)
        assert!(!matches!(send_to_running(&dir.0, &[absolute]), Ok(true)));
        assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());

        // Stopping removes the file only if it is still ours.
        server.stop();
        assert!(dir.0.join(FILE).exists(), "another kloggr's file stays");
        write_private(&dir.0.join(FILE), &format!("{port} {}\n", server.token)).unwrap();
        server.stop();
        assert!(!dir.0.join(FILE).exists());
    }

    #[test]
    fn file_urls() {
        assert_eq!(
            path_from_file_url("file:///Users/me/My%20Logs/app.log"),
            Some(PathBuf::from("/Users/me/My Logs/app.log"))
        );
        assert_eq!(
            path_from_file_url("file://localhost/var/log/caf%C3%A9.log"),
            Some(PathBuf::from("/var/log/café.log"))
        );
        assert_eq!(path_from_file_url("https://example.com/a.log"), None);
        assert_eq!(path_from_file_url("file://server/share/a.log"), None);
    }

    #[test]
    fn tokens_differ() {
        assert_ne!(random_token(), random_token());
        assert_eq!(random_token().len(), 32);
    }
}
