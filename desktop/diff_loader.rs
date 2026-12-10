use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) enum Source {
    File(PathBuf, String, bool, Option<String>),
    Patch(String, String),
}

pub(super) enum Loaded {
    Text(String, Arc<Vec<DiffRow>>),
    Highlighted(Arc<Vec<(egui::text::LayoutJob, egui::text::LayoutJob)>>),
}

pub(super) struct Cached {
    pub root: PathBuf,
    pub selection: (String, bool, Option<String>),
    pub patch: String,
    pub rows: Arc<Vec<DiffRow>>,
    pub highlighted: Arc<Vec<(egui::text::LayoutJob, egui::text::LayoutJob)>>,
    pub bytes: usize,
}

// A single, replaceable request: clicking through files never queues obsolete
// diffs behind repository refreshes or remote operations.
pub(super) struct Loader {
    pending: Arc<Mutex<Option<(u64, Source)>>>,
    generation: Arc<AtomicU64>,
    wake: mpsc::SyncSender<()>,
    pub receive: mpsc::Receiver<(u64, git::Result<Loaded>)>,
}

impl Loader {
    pub fn new(context: egui::Context) -> Self {
        let pending = Arc::new(Mutex::new(None::<(u64, Source)>));
        let generation = Arc::new(AtomicU64::new(0));
        let (wake, requests) = mpsc::sync_channel(1);
        let (results, receive) = mpsc::channel();
        let queued = pending.clone();
        let current = generation.clone();
        std::thread::spawn(move || {
            let mut syntaxes = None;
            let theme = idea_theme();
            while requests.recv().is_ok() {
                let Some((id, source)) = queued.lock().unwrap().take() else {
                    continue;
                };
                let cancelled = || current.load(Ordering::Relaxed) != id;
                let (file, result) = match source {
                    Source::File(root, file, staged, commit) => {
                        let result = git::diff_cancellable(
                            &root,
                            &file,
                            staged,
                            commit.as_deref(),
                            &cancelled,
                        );
                        (file, result)
                    }
                    Source::Patch(file, patch) => (file, Ok(patch)),
                };
                if cancelled() {
                    continue;
                }
                let patch = match result {
                    Ok(patch) => patch,
                    Err(error) => {
                        let _ = results.send((id, Err(error)));
                        context.request_repaint();
                        continue;
                    }
                };
                let oversized = patch.len() > 2 * 1024 * 1024
                    || patch.lines().count() > 20_000
                    || patch.lines().any(|line| line.chars().count() > 2_000);
                let patch = if oversized {
                    tr("此 Diff 超过文本预览上限（2 MiB、20,000 行或单行 2,000 字符）。可按整文件操作，或在资源管理器中打开查看。没有显示被截断的代码。").into()
                } else {
                    patch
                };
                let rows = Arc::new(if oversized {
                    Vec::new()
                } else {
                    diff_rows(&patch)
                });
                if cancelled() {
                    continue;
                }
                if results
                    .send((id, Ok(Loaded::Text(patch, rows.clone()))))
                    .is_err()
                {
                    break;
                }
                context.request_repaint();
                if rows.is_empty() {
                    continue;
                }
                let syntax = syntaxes.get_or_insert_with(|| {
                    syntect::dumps::from_uncompressed_data(include_bytes!(concat!(
                        env!("OUT_DIR"),
                        "/syntaxes.pack"
                    )))
                    .expect("Bundled syntax definitions")
                });
                if let Some(highlighted) = highlight::lines(&file, &rows, syntax, &theme, cancelled)
                {
                    if cancelled() {
                        continue;
                    }
                    if results
                        .send((id, Ok(Loaded::Highlighted(Arc::new(highlighted)))))
                        .is_err()
                    {
                        break;
                    }
                    context.request_repaint();
                }
            }
        });
        Self {
            pending,
            generation,
            wake,
            receive,
        }
    }

    pub fn cancel(&self) -> u64 {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.pending.lock().unwrap().take();
        id
    }

    pub fn request(&self, source: Source) -> u64 {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        *self.pending.lock().unwrap() = Some((id, source));
        let _ = self.wake.try_send(());
        id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_selection_replaces_pending_diff_and_text_precedes_highlighting() {
        let loader = Loader::new(egui::Context::default());
        for index in 0..100 {
            loader.request(Source::Patch(
                "old.ts".into(),
                format!("@@ -1 +1 @@\n-old\n+{index}\n"),
            ));
        }
        let id = loader.request(Source::Patch(
            "current.ts".into(),
            "@@ -1 +1 @@\n-old\n+const selected = true;\n".into(),
        ));
        let mut text_seen = false;
        loop {
            let (generation, reply) = loader.receive.recv_timeout(Duration::from_secs(5)).unwrap();
            if generation != id {
                continue;
            }
            match reply.unwrap() {
                Loaded::Text(patch, rows) => {
                    assert!(patch.contains("selected = true"));
                    assert!(!rows.is_empty());
                    text_seen = true;
                }
                Loaded::Highlighted(lines) => {
                    assert!(text_seen);
                    assert!(!lines.is_empty());
                    break;
                }
            }
        }
        assert_ne!(loader.cancel(), id);
    }

    #[test]
    fn file_requests_revalidate_working_tree_and_keep_index_side_separate() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        git::run(root, &["init", "-b", "main"]).unwrap();
        git::run(root, &["config", "core.autocrlf", "false"]).unwrap();
        std::fs::write(root.join("example.ts"), "const value = 'staged';\n").unwrap();
        git::run(root, &["add", "example.ts"]).unwrap();
        let loader = Loader::new(egui::Context::default());
        let read = |staged| {
            let id = loader.request(Source::File(
                root.to_owned(),
                "example.ts".into(),
                staged,
                None,
            ));
            loop {
                let (generation, reply) = loader
                    .receive
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap();
                if generation != id {
                    continue;
                }
                if let Loaded::Text(patch, _) = reply.unwrap() {
                    return patch;
                }
            }
        };
        std::fs::write(root.join("example.ts"), "const value = 'working';\n").unwrap();
        assert!(read(false).contains("+const value = 'working'"));
        std::fs::write(root.join("example.ts"), "const value = 'external edit';\n").unwrap();
        assert!(read(false).contains("+const value = 'external edit'"));
        let staged = read(true);
        assert!(staged.contains("+const value = 'staged'"));
        assert!(!staged.contains("external edit"));
        assert_eq!(
            std::fs::read_to_string(root.join("example.ts")).unwrap(),
            "const value = 'external edit';\n"
        );
        assert!(
            git::diff_cancellable(root, "example.ts", false, None, &|| true)
                .unwrap_err()
                .contains("superseded")
        );
    }
}
