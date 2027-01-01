//! A single background thread sends the data to the cloud, one upload at a time.

use crate::storage::Config;
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Longest time the closing window waits for the uploads.
const FLUSH_LIMIT: Duration = Duration::from_secs(20);

type Handler = Box<dyn Fn(Config) + Send>;

enum Job {
    Save(Box<Config>),
    Flush(Sender<()>),
}

#[derive(Clone)]
pub struct Uploader {
    jobs: Sender<Job>,
    handler: Arc<Mutex<Option<Handler>>>,
}

impl Default for Uploader {
    fn default() -> Self {
        let (jobs, queue) = channel();
        let handler = Arc::new(Mutex::new(None));
        let shared = handler.clone();
        std::thread::spawn(move || worker(&queue, &shared));
        Self { jobs, handler }
    }
}

impl Uploader {
    /// The handler exchanges the data of a profile with the servers, on the upload thread.
    pub fn run_with(&self, handler: impl Fn(Config) + Send + 'static) {
        *self.handler.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(handler));
    }

    pub fn save(&self, config: Config) {
        if self.jobs.send(Job::Save(Box::new(config))).is_err() {
            eprintln!("sync: upload thread stopped");
        }
    }

    /// Waits until everything queued so far has been sent.
    pub fn flush(&self) {
        let (done, wait) = channel();
        if self.jobs.send(Job::Flush(done)).is_ok() && wait.recv_timeout(FLUSH_LIMIT).is_err() {
            eprintln!("sync: upload not finished");
        }
    }
}

/// One exchange per profile is enough: it reads the data when it runs.
fn enqueue(pending: &mut VecDeque<Job>, job: Job) {
    if let Job::Save(new) = &job
        && let Some(waiting) = pending
            .iter_mut()
            .find(|j| matches!(j, Job::Save(old) if old.active_profile == new.active_profile))
    {
        *waiting = job;
        return;
    }
    pending.push_back(job);
}

fn worker(queue: &Receiver<Job>, handler: &Mutex<Option<Handler>>) {
    let mut pending = VecDeque::new();
    loop {
        if pending.is_empty() {
            match queue.recv() {
                Ok(job) => enqueue(&mut pending, job),
                Err(_) => return,
            }
        }
        while let Ok(job) = queue.try_recv() {
            enqueue(&mut pending, job);
        }
        match pending.pop_front() {
            Some(Job::Save(config)) => {
                if let Some(handler) = handler
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                {
                    handler(*config);
                }
            }
            Some(Job::Flush(done)) => {
                let _ = done.send(());
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(profile: &str, url: &str) -> Config {
        Config {
            active_profile: profile.into(),
            servers: crate::storage::Servers {
                url: url.into(),
                ..Default::default()
            },
            ..Config::default()
        }
    }

    #[test]
    fn a_flush_waits_and_each_profile_is_exchanged_once() {
        let uploader = Uploader::default();
        let (seen, received) = channel();
        let (go, wait) = channel::<()>();
        uploader.run_with(move |cfg| {
            if cfg.active_profile == "first" {
                let _ = wait.recv();
            }
            let _ = seen.send((cfg.active_profile, cfg.servers.url));
        });
        uploader.save(config("first", ""));
        for (profile, url) in [("a", "one"), ("b", "two"), ("a", "three")] {
            uploader.save(config(profile, url));
        }
        let _ = go.send(());
        uploader.flush();
        let seen: Vec<_> = received.try_iter().collect();
        let expected = [("first", ""), ("a", "three"), ("b", "two")];
        assert_eq!(seen, expected.map(|(p, u)| (p.to_string(), u.to_string())));
    }
}
