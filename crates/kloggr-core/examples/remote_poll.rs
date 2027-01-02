//! The URL follower's cost per check (#74), against a local server:
//! `cargo run --release -p kloggr-core --example remote_poll -- [seconds] [MiB] [lines/s]`
//!
//! Starts a small HTTP/1.1 server with `Range` support in a child process
//! (this example run as `remote_poll serve <port> <MiB> <lines/s>`), serving
//! a file of `MiB` generated lines that grows by `lines/s`. Then follows its
//! URL with [`remote::follow`] at the shortest interval (10 ms) for
//! `seconds` (default 10), and prints the checks done, the wall time and the
//! CPU time of this process (the follower only) per check, and the bytes
//! appended to the copy. The copy is in a temporary folder, removed after.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use kloggr_core::remote::{self, Control, Event, Fetch};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("serve") {
        let n = |i: usize| args[i].parse::<u64>().expect("number");
        return serve(n(1) as u16, n(2), n(3));
    }
    let seconds: u64 = args.first().map_or(10, |s| s.parse().expect("seconds"));
    let mib: u64 = args.get(1).map_or(8, |s| s.parse().expect("MiB"));
    let rate: u64 = args.get(2).map_or(0, |s| s.parse().expect("lines/s"));

    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut server = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "serve",
            &port.to_string(),
            &mib.to_string(),
            &rate.to_string(),
        ])
        .spawn()
        .expect("start the server");
    // Wait for it to listen.
    let start = Instant::now();
    while TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "server didn't start"
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    let dir = std::env::temp_dir().join(format!("kloggr-remote-poll-{}", std::process::id()));
    let cancel = Arc::new(AtomicBool::new(false));
    let control = Arc::new(Control::new(cancel.clone(), Duration::from_millis(10)));
    let stats = Arc::new(Mutex::new((0u64, 0u64, 0u64, None::<(Instant, f64)>)));
    let url = format!("http://127.0.0.1:{port}/app.log");
    let thread = {
        let (control, stats, dir) = (control.clone(), stats.clone(), dir.clone());
        std::thread::spawn(move || {
            remote::follow(
                &url,
                &dir,
                Fetch {
                    follow: true,
                    last_bytes: None,
                },
                &control,
                |event| {
                    let mut s = stats.lock().unwrap();
                    match event {
                        Event::Ready { .. } => s.3 = Some((Instant::now(), cpu_seconds())),
                        Event::Checked(n) => {
                            s.0 += 1;
                            s.1 += n;
                        }
                        Event::Retrying(e, _) => {
                            s.2 += 1;
                            eprintln!("retrying: {e}");
                        }
                        _ => {}
                    }
                },
            )
        })
    };
    let first = Instant::now();
    while stats.lock().unwrap().3.is_none() {
        assert!(
            first.elapsed() < Duration::from_secs(60),
            "download didn't finish"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let download = first.elapsed();
    std::thread::sleep(Duration::from_secs(seconds));
    let (checks, bytes, errors, ready) = *stats.lock().unwrap();
    let (t0, cpu0) = ready.unwrap();
    let wall = t0.elapsed().as_secs_f64();
    let cpu = cpu_seconds() - cpu0;
    cancel.store(true, Ordering::Relaxed);
    let _ = thread.join();
    let _ = server.kill();
    let _ = server.wait();
    let _ = std::fs::remove_dir_all(&dir);

    println!(
        "first download of {mib} MiB: {:.0} ms; then {checks} checks in {wall:.1} s at a 10 ms interval \
         ({:.2} ms per check, wall), {errors} errors",
        download.as_secs_f64() * 1000.0,
        wall * 1000.0 / checks.max(1) as f64
    );
    println!(
        "CPU {:.3} s: {:.0} µs per check; {bytes} bytes appended ({:.0} lines/s served)",
        cpu,
        cpu * 1e6 / checks.max(1) as f64,
        rate
    );
    println!(
        "checks={checks} wall_s={wall:.3} cpu_us_per_check={:.1} bytes={bytes} errors={errors}",
        cpu * 1e6 / checks.max(1) as f64
    );
}

/// User and system CPU time of this process, from `/proc/self/stat`
/// (Linux; 0 elsewhere).
fn cpu_seconds() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/self/stat") else {
        return 0.0;
    };
    let fields: Vec<&str> = stat
        .rsplit_once(')')
        .map_or("", |(_, r)| r)
        .split_whitespace()
        .collect();
    let ticks = |i: usize| {
        fields
            .get(i)
            .and_then(|f| f.parse::<f64>().ok())
            .unwrap_or(0.0)
    };
    // utime and stime are fields 14 and 15 (from 1), i.e. 11 and 12 after
    // the command name; clock ticks are 100 per second on Linux.
    (ticks(11) + ticks(12)) / 100.0
}

/// The served file: `mib` MiB of lines, then `rate` lines per second.
fn serve(port: u16, mib: u64, rate: u64) {
    let mut data = Vec::with_capacity((mib << 20) as usize);
    let mut n = 0u64;
    let line = |n: u64| {
        format!(
            "2027-01-02 10:{:02}:{:02}.{:03} INFO [worker-{}] request handled id={} took={}ms\n",
            n / 60_000 % 60,
            n / 1000 % 60,
            n % 1000,
            n % 32,
            n * 7919 % 1_000_000,
            n % 5000
        )
    };
    while (data.len() as u64) < mib << 20 {
        data.extend_from_slice(line(n).as_bytes());
        n += 1;
    }
    let data = Arc::new(Mutex::new(data));
    if rate > 0 {
        let data = data.clone();
        std::thread::spawn(move || {
            let tick = Duration::from_millis(10);
            let per_tick = (rate / 100).max(1);
            loop {
                std::thread::sleep(tick);
                let mut d = data.lock().unwrap();
                for _ in 0..per_tick {
                    d.extend_from_slice(line(n).as_bytes());
                    n += 1;
                }
            }
        });
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    for stream in listener.incoming().flatten() {
        let data = data.clone();
        std::thread::spawn(move || {
            let _ = connection(stream, &data);
        });
    }
}

/// Answers the requests of one keep-alive connection: `GET` with an
/// optional `Range: bytes=N-` or `bytes=-N`.
fn connection(stream: TcpStream, data: &Mutex<Vec<u8>>) -> std::io::Result<()> {
    stream.set_nodelay(true)?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut out = stream;
    loop {
        let mut range = None;
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        loop {
            let mut header = String::new();
            reader.read_line(&mut header)?;
            let h = header.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':')
                && k.eq_ignore_ascii_case("range")
            {
                range = v.trim().strip_prefix("bytes=").map(str::to_owned);
            }
        }
        let d = data.lock().unwrap();
        let len = d.len() as u64;
        let (start, partial) = match range.as_deref().and_then(|r| r.split_once('-')) {
            Some(("", n)) => (len.saturating_sub(n.parse().unwrap_or(0)), true),
            Some((a, _)) => (a.parse().unwrap_or(0), true),
            None => (0, false),
        };
        if start > len {
            write!(
                out,
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\n\r\n"
            )?;
            continue;
        }
        // Headers and body in one write: two small writes would wait for
        // the client's delayed ACK (Nagle), 40 ms per request.
        let mut response = if partial {
            format!(
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{len}\r\nContent-Length: {}\r\n\r\n",
                len.max(1) - 1,
                len - start
            )
        } else {
            format!("HTTP/1.1 200 OK\r\nContent-Length: {len}\r\n\r\n")
        }
        .into_bytes();
        response.extend_from_slice(&d[start as usize..]);
        drop(d);
        out.write_all(&response)?;
        out.flush()?;
    }
}
