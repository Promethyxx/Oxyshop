//! A single background thread sends the data to the cloud, one upload at a time.

use crate::data::AppState;
use crate::storage::{DavConfig, sync_save};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Longest time the closing window waits for the uploads.
const FLUSH_LIMIT: Duration = Duration::from_secs(20);

type Listener = Box<dyn Fn(Result<(), String>) + Send>;

enum Job {
    Save(Box<(DavConfig, AppState)>),
    Flush(Sender<()>),
}

#[derive(Clone)]
pub struct Uploader {
    jobs: Sender<Job>,
    listener: Arc<Mutex<Option<Listener>>>,
}

impl Default for Uploader {
    fn default() -> Self {
        let (jobs, queue) = channel();
        let listener = Arc::new(Mutex::new(None));
        let shared = listener.clone();
        std::thread::spawn(move || worker(&queue, &shared));
        Self { jobs, listener }
    }
}

impl Uploader {
    /// The listener receives the outcome of every upload, on the upload thread.
    pub fn watch(&self, listener: impl Fn(Result<(), String>) + Send + 'static) {
        *self.listener.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(listener));
    }

    pub fn save(&self, config: DavConfig, state: AppState) {
        if self
            .jobs
            .send(Job::Save(Box::new((config, state))))
            .is_err()
        {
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

/// A newer save of a profile replaces the one still waiting.
fn enqueue(pending: &mut VecDeque<Job>, job: Job) {
    if let Job::Save(new) = &job
        && let Some(waiting) = pending
            .iter_mut()
            .find(|j| matches!(j, Job::Save(old) if old.0.active_profile == new.0.active_profile))
    {
        *waiting = job;
        return;
    }
    pending.push_back(job);
}

fn worker(queue: &Receiver<Job>, listener: &Mutex<Option<Listener>>) {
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
            Some(Job::Save(save)) => {
                let (config, state) = *save;
                let result = sync_save(&config, &state);
                if let Err(e) = &result {
                    eprintln!("sync: {e}");
                }
                if let Some(listener) = listener
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .as_ref()
                {
                    listener(result);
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
    use crate::test_dav::Server;

    fn save(profile: &str, wish: &str) -> Job {
        let config = DavConfig {
            active_profile: profile.into(),
            ..DavConfig::default()
        };
        let mut state = AppState::with_defaults();
        state.wish_add(wish);
        Job::Save(Box::new((config, state)))
    }

    #[test]
    fn only_the_latest_waiting_save_of_each_profile_is_kept() {
        let mut pending = VecDeque::new();
        for job in [save("a", "one"), save("b", "two"), save("a", "three")] {
            enqueue(&mut pending, job);
        }
        let kept: Vec<_> = pending
            .iter()
            .filter_map(|job| match job {
                Job::Save(s) => Some((s.0.active_profile.as_str(), s.1.wishlist.clone())),
                Job::Flush(_) => None,
            })
            .collect();
        assert_eq!(
            kept,
            [
                ("a", vec!["three".to_string()]),
                ("b", vec!["two".to_string()])
            ]
        );
    }

    #[test]
    fn a_flush_waits_for_the_last_save_and_outcomes_are_reported()
    -> Result<(), Box<dyn std::error::Error>> {
        let server = Server::start()?;
        let config = DavConfig {
            url: server.url.clone(),
            user: "u".into(),
            pass: "p".into(),
            ..DavConfig::default()
        };
        let uploader = Uploader::default();
        let (outcomes, received) = channel();
        uploader.watch(move |result| {
            let _ = outcomes.send(result.is_ok());
        });

        let mut state = AppState::with_defaults();
        for wish in ["Kettle", "Lamp"] {
            state.wish_add(wish);
            uploader.save(config.clone(), state.clone());
        }
        uploader.flush();
        assert_eq!(crate::storage::sync_load(&config)?.wishlist, state.wishlist);
        assert!(received.try_iter().all(|ok| ok));

        server.store().refuse = Some(500);
        uploader.save(config, state);
        uploader.flush();
        assert_eq!(received.try_iter().collect::<Vec<_>>(), [false]);
        Ok(())
    }
}
