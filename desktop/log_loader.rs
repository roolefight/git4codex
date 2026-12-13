use super::*;
use std::sync::atomic::{AtomicU64, Ordering};

type Request = (u64, PathBuf, String);

// Log inspection never reserves the worker that serializes repository writes.
// While Git starts on Windows, collapse rapid selections to the newest one.
pub(super) struct Loader {
    generation: Arc<AtomicU64>,
    requests: mpsc::Sender<Request>,
    results: mpsc::Receiver<(u64, git::Result<git::CommitDetails>)>,
}

impl Loader {
    pub fn new(context: egui::Context) -> Self {
        let (requests, pending) = mpsc::channel::<Request>();
        let (ready, results) = mpsc::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        std::thread::spawn(move || {
            while let Ok(first) = pending.recv() {
                let (id, root, hash) = pending.try_iter().last().unwrap_or(first);
                let cancelled = || current.load(Ordering::Relaxed) != id;
                if cancelled() {
                    continue;
                }
                let result = git::commit_details_cancellable(&root, &hash, &cancelled);
                if cancelled() {
                    continue;
                }
                if ready.send((id, result)).is_err() {
                    break;
                }
                context.request_repaint();
            }
        });
        Self {
            generation,
            requests,
            results,
        }
    }

    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    pub fn request(&self, root: PathBuf, hash: String) {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.requests.send((id, root, hash));
    }

    pub fn take(&self) -> Option<git::Result<git::CommitDetails>> {
        let current = self.generation.load(Ordering::Relaxed);
        self.results
            .try_iter()
            .find_map(|(id, result)| (id == current).then_some(result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_replies_cannot_replace_a_new_selection_or_cross_projects() {
        let (requests, pending) = mpsc::channel();
        let (ready, results) = mpsc::channel();
        let loader = Loader {
            generation: Arc::new(AtomicU64::new(0)),
            requests,
            results,
        };
        for hash in ["first", "second", "last"] {
            loader.request("project".into(), hash.into());
        }
        let ids: Vec<_> = pending.try_iter().map(|request| request.0).collect();
        ready.send((ids[0], Err("stale".into()))).unwrap();
        ready.send((ids[2], Err("latest".into()))).unwrap();
        ready.send((ids[1], Err("late".into()))).unwrap();
        assert!(matches!(loader.take(), Some(Err(error)) if error == "latest"));
        assert!(loader.take().is_none());
        ready
            .send((ids[2], Err("previous project".into())))
            .unwrap();
        loader.cancel();
        assert!(loader.take().is_none());
    }
}
