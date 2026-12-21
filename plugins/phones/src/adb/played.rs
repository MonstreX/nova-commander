//! An `adb` server played for the tests: one phone, whose file system is a folder of the test's. It knows
//! the requests and the shell's commands the plugin sends, no others.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct Phone {
    pub root: PathBuf,
    pub listed: String,
    pub features: String,
    /// Links by their paths: what each leads to.
    pub links: HashMap<String, String>,
    /// Entries nobody may describe; folders nobody may read or write.
    pub hidden: Vec<String>,
    pub shut: Vec<String>,
    /// What was asked for, without the server's own questions.
    pub asked: Vec<String>,
    /// How many bytes of a file come before the cable is pulled out.
    pub pulled: Option<usize>,
    /// The folders another file system is mounted at.
    pub mounts: Vec<String>,
    /// The server hangs: it answers nothing.
    pub hung: bool,
}

#[derive(Clone)]
pub struct Played {
    pub phone: Arc<Mutex<Phone>>,
    pub port: u16,
}

const MISSING: u32 = 2;
const SHUT: u32 = 13;

type Told = std::io::Result<()>;

impl Played {
    pub fn new(root: &Path, features: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let phone = Phone {
            root: root.to_path_buf(),
            listed: "R58M device product:o1s model:Pixel_6 device:o1s transport_id:3\n".to_string(),
            features: features.to_string(),
            ..Phone::default()
        };
        let played = Self {
            phone: Arc::new(Mutex::new(phone)),
            port,
        };
        let ours = played.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let ours = ours.clone();
                std::thread::spawn(move || ours.serve(stream));
            }
        });
        played
    }

    pub fn with<T>(&self, call: impl FnOnce(&mut Phone) -> T) -> T {
        call(&mut self.phone.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The file of the test's the phone's `path` is, its links followed.
    fn disk(&self, path: &str) -> PathBuf {
        self.with(|phone| {
            let mut path = path
                .trim_end_matches("/.")
                .trim_end_matches('/')
                .to_string();
            for (link, target) in &phone.links {
                if path == *link || path.starts_with(&format!("{link}/")) {
                    path = format!("{target}{}", &path[link.len()..]);
                }
            }
            phone.root.join(path.trim_start_matches('/'))
        })
    }

    fn serve(&self, mut stream: TcpStream) -> Told {
        loop {
            let mut length = [0; 4];
            stream.read_exact(&mut length)?;
            let length = usize::from_str_radix(&String::from_utf8_lossy(&length), 16).unwrap();
            let mut request = vec![0; length];
            stream.read_exact(&mut request)?;
            let request = String::from_utf8(request).unwrap();
            if self.with(|phone| phone.hung) {
                std::thread::sleep(Duration::from_secs(30));
                return Ok(());
            }
            let text = |text: String| format!("OKAY{:04x}{text}", text.len());
            if request == "host:devices-l" {
                let listed = self.with(|phone| phone.listed.clone());
                return stream.write_all(text(listed).as_bytes());
            }
            if request == "host-serial:R58M:features" {
                let features = self.with(|phone| phone.features.clone());
                return stream.write_all(text(features).as_bytes());
            }
            if request == "host:transport:R58M" {
                stream.write_all(b"OKAY")?;
                continue;
            }
            if request.starts_with("host:") {
                let why = "device 'none' not found";
                return stream.write_all(format!("FAIL{:04x}{why}", why.len()).as_bytes());
            }
            stream.write_all(b"OKAY")?;
            return match request.strip_prefix("exec:") {
                Some(command) => self.run(&mut stream, command),
                None => self.sync(&mut stream),
            };
        }
    }

    fn run(&self, stream: &mut TcpStream, command: &str) -> Told {
        if let Some(rest) = command.strip_prefix("tail -c +") {
            let (from, rest) = rest.split_once(' ').unwrap();
            let path = words(rest).remove(0);
            self.with(|phone| phone.asked.push(format!("tail {from} {path}")));
            let data = std::fs::read(self.disk(&path)).unwrap_or_default();
            let from = (from.parse::<usize>().unwrap() - 1).min(data.len());
            let pulled = self.with(|phone| phone.pulled);
            let data = &data[from..];
            return stream.write_all(&data[..pulled.unwrap_or(data.len()).min(data.len())]);
        }
        let command = command.strip_prefix("{ ").unwrap();
        let command = command
            .strip_suffix("; } 2>&1 </dev/null; printf '\\n%s' $?")
            .unwrap();
        let said = self.command(command);
        let (text, number) = match said {
            Ok(text) => (text, 0),
            Err(text) => (text, 1),
        };
        stream.write_all(format!("{text}\n{number}").as_bytes())
    }

    fn command(&self, command: &str) -> Result<String, String> {
        if command.starts_with("getprop") {
            return Ok("Google\nPixel 6\n15\n".to_string());
        }
        if command == super::super::shell::VOLUMES {
            return Ok("@/sdcard\n/dev/fuse 2048 1024 1024 50% /storage/emulated\n\
                @/storage/1A2B-3C4D\n"
                .to_string());
        }
        let words = words(command);
        if command.contains("stat -c %d") {
            // `stat` tells nothing of what is not there.
            let there = words.iter().all(|word| self.disk(word).exists());
            return match there && self.mount(&words[0]) == self.mount(&words[1]) {
                true => Ok(String::new()),
                false => Err(String::new()),
            };
        }
        let shown = command.split(' ').next().unwrap_or_default();
        if !matches!(shown, "if" | "[") {
            self.with(|phone| phone.asked.push(command.to_string()));
        }
        let shut = |path: &str| {
            let path = path.trim_end_matches('/');
            self.with(|phone| phone.shut.iter().any(|one| one == path))
        };
        let why = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => "x: No such file or directory".to_string(),
            std::io::ErrorKind::AlreadyExists => "x: File exists".to_string(),
            std::io::ErrorKind::DirectoryNotEmpty => "x: Directory not empty".to_string(),
            _ => format!("x: {error}"),
        };
        let disk = |at: usize| self.disk(&words[at]);
        match shown {
            "if" if disk(0).exists() => Ok("there\n".to_string()),
            "if" if !disk(2).is_dir() => Ok("nowhere\n".to_string()),
            "if" if shut(&words[2]) => Ok("shut\n".to_string()),
            "if" => Ok(String::new()),
            "ls" if shut(&words[0]) => Err("ls: x: Permission denied".to_string()),
            "ls" => std::fs::read_dir(disk(0))
                .map(|_| String::new())
                .map_err(why),
            "mkdir" => std::fs::create_dir(disk(0))
                .map(|()| String::new())
                .map_err(why),
            "rmdir" => std::fs::remove_dir(disk(0))
                .map(|()| String::new())
                .map_err(why),
            "rm" => {
                let link = self.with(|phone| phone.links.remove(&words[0]).is_some());
                if !link {
                    let _ = std::fs::remove_file(disk(0));
                }
                Ok(String::new())
            }
            "mv" => std::fs::rename(disk(0), disk(1))
                .map(|()| String::new())
                .map_err(why),
            // The test's disk may tell no case apart: one file by two names.
            "[" => {
                let (one, other) = (disk(0).canonicalize(), disk(1).canonicalize());
                match one.is_ok() && one.ok() == other.ok() {
                    true => Ok(String::new()),
                    false => Err(String::new()),
                }
            }
            _ => panic!("a command nobody knows: {command}"),
        }
    }

    /// The folder of the file system `path` is on.
    fn mount(&self, path: &str) -> String {
        let path = path.trim_end_matches('/');
        let mounts = self.with(|phone| phone.mounts.clone());
        let ours = mounts.into_iter().filter(|mount| {
            (path.strip_prefix(mount.as_str()))
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        ours.max_by_key(String::len).unwrap_or_default()
    }

    /// Mode, size, date of `path`; the error of the second form.
    fn stat(&self, path: &str, follow: bool) -> Result<(u32, u64, u64), u32> {
        let (hidden, link) = self.with(|phone| {
            let hidden = phone.hidden.iter().any(|one| one == path);
            (hidden, phone.links.contains_key(path))
        });
        if hidden {
            return Err(SHUT);
        }
        if link && !follow {
            return Ok((0o120_777, 9, 1_000_000_000));
        }
        let found = std::fs::metadata(self.disk(path)).map_err(|_| MISSING)?;
        if path.ends_with("/.") && !found.is_dir() {
            return Err(20);
        }
        let since = found
            .modified()
            .unwrap()
            .duration_since(UNIX_EPOCH)
            .unwrap();
        let mode = if found.is_dir() { 0o040_755 } else { 0o100_644 };
        Ok((mode, found.len(), since.as_secs()))
    }

    fn sync(&self, stream: &mut TcpStream) -> Told {
        loop {
            let mut head = [0; 8];
            stream.read_exact(&mut head)?;
            let length = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
            let mut path = vec![0; length];
            stream.read_exact(&mut path)?;
            let path = String::from_utf8(path).unwrap();
            match &head[..4] {
                b"LIST" => self.list(stream, &path, false)?,
                b"LIS2" => self.list(stream, &path, true)?,
                b"STAT" => {
                    let (mode, size, date) = self.stat(&path, false).unwrap_or_default();
                    let mut data = b"STAT".to_vec();
                    data.extend(mode.to_le_bytes());
                    data.extend((size as u32).to_le_bytes());
                    data.extend((date as u32).to_le_bytes());
                    stream.write_all(&data)?;
                }
                b"LST2" | b"STA2" => {
                    let mut data = head[..4].to_vec();
                    data.extend(wide(self.stat(&path, &head[..4] == b"STA2")));
                    stream.write_all(&data)?;
                }
                b"RECV" => self.give(stream, &path)?,
                b"SEND" => self.take(stream, &path)?,
                _ => panic!("a request nobody knows"),
            }
        }
    }

    fn list(&self, stream: &mut TcpStream, path: &str, second: bool) -> Told {
        let path = path.trim_end_matches('/');
        self.with(|phone| phone.asked.push(format!("list {path}/")));
        let shut = self.with(|phone| phone.shut.iter().any(|one| one == path));
        let mut names = vec![".".to_string(), "..".to_string()];
        let entries = std::fs::read_dir(self.disk(path))
            .into_iter()
            .flatten()
            .flatten();
        names.extend(entries.map(|entry| entry.file_name().into_string().unwrap()));
        self.with(|phone| {
            let inside = |link: &&String| link.rsplit_once('/').is_some_and(|(at, _)| at == path);
            let links = phone.links.keys().filter(inside);
            names.extend(
                links
                    .filter_map(|link| link.rsplit_once('/'))
                    .map(|(_, name)| name.to_string()),
            );
        });
        for name in names.iter().filter(|_| !shut) {
            let stat = self.stat(&format!("{path}/{name}"), false);
            let mut data = Vec::new();
            match (second, stat) {
                (true, stat) => {
                    data.extend(b"DNT2");
                    data.extend(wide(stat));
                }
                // The first form leaves out what it may not describe.
                (false, Err(_)) => continue,
                (false, Ok((mode, size, date))) => {
                    data.extend(b"DENT");
                    data.extend(mode.to_le_bytes());
                    data.extend((size as u32).to_le_bytes());
                    data.extend((date as u32).to_le_bytes());
                }
            }
            data.extend((name.len() as u32).to_le_bytes());
            data.extend(name.as_bytes());
            stream.write_all(&data)?;
        }
        let mut done = b"DONE".to_vec();
        done.resize(4 + if second { 72 } else { 16 }, 0);
        stream.write_all(&done)
    }

    fn give(&self, stream: &mut TcpStream, path: &str) -> Told {
        self.with(|phone| phone.asked.push(format!("recv {path}")));
        let Ok(data) = std::fs::read(self.disk(path)) else {
            return fail(stream, "open failed: No such file or directory");
        };
        let pulled = self.with(|phone| phone.pulled);
        for piece in data.chunks(64 << 10) {
            stream.write_all(b"DATA")?;
            stream.write_all(&(piece.len() as u32).to_le_bytes())?;
            if let Some(most) = pulled {
                stream.write_all(&piece[..most.min(piece.len())])?;
                return Err(std::io::ErrorKind::BrokenPipe.into());
            }
            stream.write_all(piece)?;
        }
        stream.write_all(b"DONE\0\0\0\0")
    }

    fn take(&self, stream: &mut TcpStream, request: &str) -> Told {
        let (path, mode) = request.rsplit_once(',').unwrap();
        assert_eq!(mode.parse(), Ok(0o100_644));
        self.with(|phone| phone.asked.push(format!("send {path}")));
        let disk = self.disk(path);
        std::fs::write(&disk, b"").unwrap();
        let mut whole = Vec::new();
        loop {
            let mut head = [0; 8];
            if stream.read_exact(&mut head).is_err() {
                // Given up: nothing is left of it.
                return std::fs::remove_file(&disk);
            }
            let number = u32::from_le_bytes(head[4..].try_into().unwrap());
            match &head[..4] {
                b"DATA" => {
                    assert!(number <= 64 << 10, "adbd takes no longer pieces");
                    let at = whole.len();
                    whole.resize(at + number as usize, 0);
                    stream.read_exact(&mut whole[at..])?;
                }
                b"DONE" => {
                    if self.with(|phone| phone.shut.iter().any(|one| one == path)) {
                        std::fs::remove_file(&disk)?;
                        return fail(stream, "couldn't write: No space left on device");
                    }
                    std::fs::write(&disk, &whole)?;
                    let date: SystemTime = UNIX_EPOCH + Duration::from_secs(number.into());
                    std::fs::File::options()
                        .write(true)
                        .open(&disk)?
                        .set_modified(date)?;
                    return stream.write_all(b"OKAY\0\0\0\0");
                }
                _ => panic!("a piece nobody knows"),
            }
        }
    }
}

fn fail(stream: &mut TcpStream, why: &str) -> Told {
    stream.write_all(b"FAIL")?;
    stream.write_all(&(why.len() as u32).to_le_bytes())?;
    stream.write_all(why.as_bytes())
}

/// The second form's description.
fn wide(stat: Result<(u32, u64, u64), u32>) -> Vec<u8> {
    let (error, (mode, size, date)) = match stat {
        Ok(stat) => (0, stat),
        Err(error) => (error, (0, 0, 0)),
    };
    let mut data = Vec::new();
    data.extend(u32::to_le_bytes(error));
    data.extend([7; 16]);
    for number in [mode, 1, 0, 0] {
        data.extend(number.to_le_bytes());
    }
    data.extend(size.to_le_bytes());
    data.extend([9; 8]);
    data.extend(date.to_le_bytes());
    data.extend([9; 8]);
    data
}

/// The quoted words of a command, as the shell reads them.
fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut rest = command;
    while let Some(at) = rest.find('\'') {
        let mut word = String::new();
        rest = &rest[at + 1..];
        loop {
            let end = rest.find('\'').unwrap();
            word.push_str(&rest[..end]);
            rest = &rest[end + 1..];
            match rest.strip_prefix("\\''") {
                Some(more) => {
                    word.push('\'');
                    rest = more;
                }
                None => break,
            }
        }
        words.push(word);
    }
    words
}
