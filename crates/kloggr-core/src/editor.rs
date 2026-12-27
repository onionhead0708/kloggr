//! The external editor command of Edit > Open in Editor.
//!
//! klogg only opens the system's default application for the file
//! (`openFileInDefaultApplication`), which does nothing visible when that
//! application is klogg itself (variar/klogg#116). kloggr can run a command
//! instead, set in Options > File.
//!
//! The command is split into words like a shell does, with `"…"` and `'…'`
//! quoting but no backslash escapes, so Windows paths can be written as they
//! are. `{file}` is replaced by the file's path and `{line}` by a line
//! number; without `{file}`, the path is added as the last argument.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

/// The placeholder for the file's path.
pub const FILE: &str = "{file}";
/// The placeholder for the line number (1-based).
pub const LINE: &str = "{line}";

/// The program and its arguments for `command`, `file` and `line`; `None`
/// for an empty command (or an unclosed quote).
pub fn command_line(command: &str, file: &Path, line: u64) -> Option<(OsString, Vec<OsString>)> {
    let words = split(command)?;
    let has_file = words.iter().any(|w| w.contains(FILE));
    let line = line.to_string();
    let mut words = words.into_iter().map(|w| expand(&w, file, &line));
    let program = words.next()?;
    let mut args: Vec<OsString> = words.collect();
    if !has_file {
        args.push(file.as_os_str().to_owned());
    }
    Some((program, args))
}

/// Starts the editor on `file` at `line`, without waiting for it.
pub fn open(command: &str, file: &Path, line: u64) -> std::io::Result<()> {
    let (program, args) = command_line(command, file, line).ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "empty editor command")
    })?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reap it when it exits, so it doesn't stay a zombie on Unix.
    std::thread::Builder::new()
        .name("kloggr-editor".into())
        .spawn(move || child.wait())
        .map(drop)
}

/// `word` with the placeholders replaced. The path is joined as an
/// `OsString`, so paths that aren't valid Unicode stay intact.
fn expand(word: &str, file: &Path, line: &str) -> OsString {
    let word = word.replace(LINE, line);
    let mut out = OsString::new();
    let mut parts = word.split(FILE);
    if let Some(first) = parts.next() {
        out.push(first);
    }
    for part in parts {
        out.push(file.as_os_str());
        out.push(part);
    }
    out
}

/// Splits `s` into words at unquoted whitespace; quotes group and are
/// removed. `None` if there is no word or a quote isn't closed.
fn split(s: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote = None;
    for c in s.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                in_word = true;
            }
            None if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            None => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if quote.is_some() {
        return None;
    }
    if in_word {
        words.push(word);
    }
    (!words.is_empty()).then_some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(command: &str, file: &str, n: u64) -> Option<Vec<String>> {
        let (program, args) = command_line(command, Path::new(file), n)?;
        Some(
            std::iter::once(program)
                .chain(args)
                .map(|s| s.into_string().unwrap())
                .collect(),
        )
    }

    #[test]
    fn path_appended_without_placeholder() {
        assert_eq!(
            line("gedit", "/var/log/a b.log", 3).unwrap(),
            ["gedit", "/var/log/a b.log"]
        );
        assert_eq!(
            line("  open  -a TextEdit ", "/a.log", 1).unwrap(),
            ["open", "-a", "TextEdit", "/a.log"]
        );
    }

    #[test]
    fn placeholders() {
        assert_eq!(
            line("code -g {file}:{line}", "/a.log", 42).unwrap(),
            ["code", "-g", "/a.log:42"]
        );
        assert_eq!(
            line("notepad++ -n{line} {file}", "C:\\logs\\a.log", 7).unwrap(),
            ["notepad++", "-n7", "C:\\logs\\a.log"]
        );
        // Only the line: the path is still appended.
        assert_eq!(
            line("vim +{line}", "/a.log", 5).unwrap(),
            ["vim", "+5", "/a.log"]
        );
    }

    #[test]
    fn quoting_keeps_backslashes_and_spaces() {
        assert_eq!(
            line(
                r#""C:\Program Files\Notepad++\notepad++.exe" -n{line} '{file}'"#,
                "C:\\a.log",
                1
            )
            .unwrap(),
            [
                r"C:\Program Files\Notepad++\notepad++.exe",
                "-n1",
                r"C:\a.log"
            ]
        );
        assert_eq!(line(r#"a "" b"#, "/f", 1).unwrap(), ["a", "", "b", "/f"]);
        assert_eq!(line("a\"b c\"d", "/f", 1).unwrap(), ["ab cd", "/f"]);
    }

    #[test]
    fn empty_or_unclosed() {
        assert_eq!(line("", "/f", 1), None);
        assert_eq!(line("   ", "/f", 1), None);
        assert_eq!(line("code \"{file}", "/f", 1), None);
        assert!(open(" ", Path::new("/f"), 1).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn non_unicode_paths_stay_intact() {
        use std::os::unix::ffi::OsStrExt;
        let file = Path::new(std::ffi::OsStr::from_bytes(b"/tmp/\xff.log"));
        let (_, args) = command_line("ed {file}", file, 1).unwrap();
        assert_eq!(args, [file.as_os_str()]);
    }

    #[cfg(unix)]
    #[test]
    fn starts_the_program() {
        let dir = std::env::temp_dir().join(format!("kloggr-editor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out");
        let command = format!("sh -c 'echo \"$0 $1\" > {}' {{line}}", out.display());
        open(&command, Path::new("/x.log"), 9).unwrap();
        let mut text = String::new();
        for _ in 0..100 {
            text = std::fs::read_to_string(&out).unwrap_or_default();
            if !text.is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(text, "9 /x.log\n");
        assert!(open("kloggr-no-such-editor-program", Path::new("/x.log"), 1).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
