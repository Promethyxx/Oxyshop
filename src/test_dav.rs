use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub struct Store {
    pub files: BTreeMap<String, (String, u64)>,
    pub dirs: BTreeSet<String>,
    pub requests: Vec<String>,
    pub refuse: Option<u16>,
    version: u64,
}

pub struct Server {
    pub url: String,
    store: Arc<Mutex<Store>>,
}

fn parent(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    trimmed
        .rfind('/')
        .map_or("", |end| trimmed.get(..=end).unwrap_or_default())
}

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

impl Store {
    fn has_dir(&self, path: &str) -> bool {
        path == "/" || self.dirs.contains(path)
    }

    pub fn put(&mut self, path: &str, body: &str) {
        let mut dir = parent(path).to_string();
        while dir.len() > 1 {
            self.dirs.insert(dir.clone());
            dir = parent(&dir).to_string();
        }
        self.version += 1;
        self.files
            .insert(path.to_string(), (body.to_string(), self.version));
    }

    fn listing(&self, dir: &str) -> String {
        let entries: String = self
            .files
            .keys()
            .filter(|path| parent(path) == dir)
            .map(|path| format!("<d:response><d:href>{path}</d:href></d:response>"))
            .collect();
        format!("<d:multistatus xmlns:d=\"DAV:\">{entries}</d:multistatus>")
    }

    fn move_to(&mut self, from: &str, to: &str) -> u16 {
        if let Some(file) = self.files.remove(from) {
            self.files.insert(to.to_string(), file);
            return 201;
        }
        let from = format!("{}/", from.trim_end_matches('/'));
        let to = format!("{}/", to.trim_end_matches('/'));
        if !self.dirs.contains(&from) {
            return 404;
        }
        if self.dirs.contains(&to) {
            return 412;
        }
        let moved = |path: &String| path.strip_prefix(&from).map(|rest| format!("{to}{rest}"));
        self.dirs = std::mem::take(&mut self.dirs)
            .into_iter()
            .map(|path| moved(&path).unwrap_or(path))
            .collect();
        self.files = std::mem::take(&mut self.files)
            .into_iter()
            .map(|(path, file)| (moved(&path).unwrap_or(path), file))
            .collect();
        201
    }

    fn answer(&mut self, head: &str, body: String) -> (u16, Option<u64>, String) {
        let mut words = head.split_whitespace();
        let method = words.next().unwrap_or_default().to_string();
        let path = words.next().unwrap_or_default().to_string();
        self.requests.push(format!("{method} {path}"));
        if let Some(status) = self.refuse {
            return (status, None, String::new());
        }
        let done = |status| (status, None, String::new());
        match method.as_str() {
            "GET" | "HEAD" => match self.files.get(&path) {
                Some((text, version)) => (200, Some(*version), text.clone()),
                None => done(404),
            },
            "PUT" => {
                if !self.has_dir(parent(&path)) {
                    return done(409);
                }
                let current = self.files.get(&path).map(|(_, v)| format!("\"{v}\""));
                let stale = header(head, "If-Match").is_some_and(|t| current.as_deref() != Some(t));
                if stale || (header(head, "If-None-Match").is_some() && current.is_some()) {
                    return done(412);
                }
                self.put(&path, &body);
                done(201)
            }
            "DELETE" => done(if self.files.remove(&path).is_some() {
                204
            } else {
                404
            }),
            "MKCOL" => {
                if !self.has_dir(parent(&path)) {
                    return done(409);
                }
                self.dirs.insert(path);
                done(201)
            }
            "PROPFIND" if self.has_dir(&path) => (207, None, self.listing(&path)),
            "PROPFIND" => done(404),
            "MOVE" => {
                let target = header(head, "Destination")
                    .and_then(|url| url::Url::parse(url).ok())
                    .map(|url| url.path().to_string())
                    .unwrap_or_default();
                done(self.move_to(&path, &target))
            }
            _ => done(405),
        }
    }
}

impl Server {
    pub fn start() -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let store = Arc::new(Mutex::new(Store::default()));
        let shared = store.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line.len() <= 2 {
                        break;
                    }
                    head.push_str(&line);
                }
                let length = header(&head, "Content-Length")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                let mut sent = vec![0; length];
                if reader.read_exact(&mut sent).is_err() {
                    continue;
                }
                let (status, version, body) = shared
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .answer(&head, String::from_utf8_lossy(&sent).into_owned());
                let tag = version.map_or_else(String::new, |v| format!("ETag: \"{v}\"\r\n"));
                let shown = if head.starts_with("HEAD") { "" } else { &body };
                let _ = write!(
                    reader.get_mut(),
                    "HTTP/1.1 {status} Answer\r\n{tag}Content-Length: {}\r\nConnection: close\r\n\r\n{shown}",
                    body.len()
                );
            }
        });
        Ok(Self { url, store })
    }

    pub fn store(&self) -> MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
