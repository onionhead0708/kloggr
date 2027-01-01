# No built-in SSH or SFTP client for now

**klogg:** opens local files and, through Qt's network module, http(s) URLs. SSH and SFTP were asked for in variar/klogg#278 and #607; the maintainer pointed to sshfs, saw no big advantage in an SSH client inside klogg, and noted that Qt no longer provides SFTP.

**kloggr:** the same: no SSH or SFTP client (#73, on hold; owner's decision, 2027-01-01). The user guide (*Remote files*) shows how to open and follow a remote file with the user's own tools: `ssh host tail -F -n +1 FILE | kloggr - --name NAME` (with `-c 100M` for the end of a very large file), or an sshfs mount with **Check files at an interval**. kloggr never builds or runs that `ssh` command itself (the rule of `20270101-150000-reading-standard-input.md`).

If an SFTP client is ever built (reconsidered if Windows users ask for it), these rules hold:
- logins through the SSH agent only; no passwords or key passphrases stored, except in the operating system's keychain if that is ever added;
- host keys checked against `~/.ssh/known_hosts`: an unknown host is refused, with a hint to connect once with `ssh` to accept its key, instead of a "trust this host?" question; a changed key is always refused;
- the connection runs on a worker thread, never on the UI thread, and a remote tab is temporary like a downloaded one.

**Why:** `ssh | kloggr -` and sshfs already open and follow remote files, and they use the user's SSH configuration (aliases, jump hosts, per-host keys, 2FA) and OpenSSH's host-key checks, which a first client in kloggr would lack. An SSH client would add cryptographic code to keep patched, a re-implementation of `known_hosts`, an async runtime and several MB to the binary.

**Code:** none; `docs/user-guide.md` (*Remote files*), `kloggr_core::stdin`.
