use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) enum Source {
    File(PathBuf, String, bool, Option<String>),
    Patch(String, String),
}

pub(super) enum Loaded {
    Preview(String, Arc<Vec<DiffRow>>),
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
    pub previews: Arc<git::diff_preview::Previews>,
    pending: Arc<Mutex<Option<(u64, Source)>>>,
    generation: Arc<AtomicU64>,
    wake: mpsc::SyncSender<()>,
    preview_pending: Arc<Mutex<Option<(u64, PathBuf, String, bool)>>>,
    preview_wake: mpsc::SyncSender<()>,
    pub receive: mpsc::Receiver<(u64, git::Result<Loaded>)>,
}

impl Loader {
    pub fn new(context: egui::Context) -> Self {
        let pending = Arc::new(Mutex::new(None::<(u64, Source)>));
        let generation = Arc::new(AtomicU64::new(0));
        let (wake, requests) = mpsc::sync_channel(1);
        let (results, receive) = mpsc::channel();
        let previews = Arc::new(git::diff_preview::Previews::new());
        let prepared = previews.clone();
        let preview_pending = Arc::new(Mutex::new(None::<(u64, PathBuf, String, bool)>));
        let (preview_wake, preview_requests) = mpsc::sync_channel(1);
        let (preview_jobs, preview_generation) = (preview_pending.clone(), generation.clone());
        let (preview_results, preview_context) = (results.clone(), context.clone());
        // A Windows process launch itself cannot be cancelled. Preview delivery
        // must remain independent even while an obsolete Git process starts.
        std::thread::spawn(move || {
            while preview_requests.recv().is_ok() {
                let Some((id, root, file, staged)) = preview_jobs.lock().unwrap().take() else {
                    continue;
                };
                if preview_generation.load(Ordering::Relaxed) != id {
                    continue;
                }
                let Some(patch) = prepared.get(&root, &file, staged) else {
                    continue;
                };
                let (patch, rows) = prepare(patch);
                if preview_generation.load(Ordering::Relaxed) != id {
                    continue;
                }
                if preview_results
                    .send((id, Ok(Loaded::Preview(patch, rows))))
                    .is_err()
                {
                    break;
                }
                preview_context.request_repaint();
            }
        });
        let highlights = Arc::new(Mutex::new(None::<(u64, String, Arc<Vec<DiffRow>>)>));
        let (highlight_wake, highlight_requests) = mpsc::sync_channel(1);
        let (highlight_pending, highlight_generation) = (highlights.clone(), generation.clone());
        let (highlight_results, highlight_context) = (results.clone(), context.clone());
        // Syntax regex compilation/parsing must never hold up the next file's
        // Git read. Both queues keep only the most recent selection.
        std::thread::spawn(move || {
            let mut syntaxes = None;
            let theme = idea_theme();
            while highlight_requests.recv().is_ok() {
                let Some((id, file, rows)) = highlight_pending.lock().unwrap().take() else {
                    continue;
                };
                let cancelled = || highlight_generation.load(Ordering::Relaxed) != id;
                if cancelled() {
                    continue;
                }
                let syntax = syntaxes.get_or_insert_with(|| {
                    syntect::dumps::from_uncompressed_data(include_bytes!(concat!(
                        env!("OUT_DIR"),
                        "/syntaxes.pack"
                    )))
                    .expect("Bundled syntax definitions")
                });
                if let Some(lines) = highlight::lines(&file, &rows, syntax, &theme, cancelled) {
                    if cancelled() {
                        continue;
                    }
                    if highlight_results
                        .send((id, Ok(Loaded::Highlighted(Arc::new(lines)))))
                        .is_err()
                    {
                        break;
                    }
                    highlight_context.request_repaint();
                }
            }
        });
        let queued = pending.clone();
        let current = generation.clone();
        std::thread::spawn(move || {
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
                let (patch, rows) = prepare(patch);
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
                *highlights.lock().unwrap() = Some((id, file, rows));
                let _ = highlight_wake.try_send(());
            }
        });
        Self {
            previews,
            preview_pending,
            preview_wake,
            pending,
            generation,
            wake,
            receive,
        }
    }

    pub fn cancel(&self) -> u64 {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        self.pending.lock().unwrap().take();
        self.preview_pending.lock().unwrap().take();
        id
    }

    pub fn request(&self, source: Source) -> u64 {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        *self.preview_pending.lock().unwrap() = match &source {
            Source::File(root, file, staged, None) => {
                Some((id, root.clone(), file.clone(), *staged))
            }
            _ => None,
        };
        let _ = self.preview_wake.try_send(());
        *self.pending.lock().unwrap() = Some((id, source));
        let _ = self.wake.try_send(());
        id
    }
}

fn prepare(patch: String) -> (String, Arc<Vec<DiffRow>>) {
    let oversized = patch.len() > 2 * 1024 * 1024
        || patch.lines().count() > 20_000
        || patch.lines().any(|line| line.chars().count() > 2_000);
    if oversized {
        return (tr("此 Diff 超过文本预览上限（2 MiB、20,000 行或单行 2,000 字符）。可按整文件操作，或在资源管理器中打开查看。没有显示被截断的代码。").into(), Arc::default());
    }
    let rows = Arc::new(diff_rows(&patch));
    (patch, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Read-only timing probe; requires GITFROMIDEA_BENCH_REPOSITORY"]
    fn measure_repository_file_switches() {
        let root = PathBuf::from(std::env::var_os("GITFROMIDEA_BENCH_REPOSITORY").unwrap());
        let files = git::run(&root, &["diff", "--name-only", "-z", "--no-ext-diff"]).unwrap();
        let loader = Loader::new(egui::Context::default());
        if std::env::var_os("GITFROMIDEA_BENCH_PRELOAD").is_some() {
            loader.previews.warm(&Snapshot {
                root: root.clone(),
                changes: vec![git::Change {
                    path: String::new(),
                    old: None,
                    index: ' ',
                    work: 'M',
                }],
                ..Default::default()
            });
            let started = Instant::now();
            while loader
                .previews
                .get(&root, files.split('\0').next().unwrap(), false)
                .is_none()
            {
                assert!(
                    started.elapsed() < Duration::from_secs(30),
                    "Batch preview did not become available"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let mut samples = Vec::new();
        for file in files.split('\0').filter(|file| !file.is_empty()).take(24) {
            let started = Instant::now();
            let id = loader.request(Source::File(root.clone(), file.into(), false, None));
            let mut text_ms = 0.0;
            let mut preview_ms = None;
            let mut line_count = 0;
            loop {
                let (generation, result) = loader
                    .receive
                    .recv_timeout(Duration::from_secs(30))
                    .unwrap();
                if generation != id {
                    continue;
                }
                match result.unwrap() {
                    Loaded::Preview(_, _) => {
                        preview_ms = Some(started.elapsed().as_secs_f64() * 1000.0)
                    }
                    Loaded::Text(_, rows) => {
                        text_ms = started.elapsed().as_secs_f64() * 1000.0;
                        line_count = rows.len();
                        if rows.is_empty() {
                            break;
                        }
                    }
                    Loaded::Highlighted(_) => break,
                }
            }
            samples.push(serde_json::json!({"file":file,"rows":line_count,"preview_ms":preview_ms,"text_ms":text_ms,"highlight_ms":started.elapsed().as_secs_f64()*1000.0-text_ms}));
        }
        let path = std::env::var_os("GITFROMIDEA_BENCH_OUTPUT").unwrap();
        std::fs::write(path, serde_json::to_vec_pretty(&samples).unwrap()).unwrap();
        assert!(!samples.is_empty());
    }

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
                Loaded::Preview(_, _) => panic!("Patch sources do not use repository previews"),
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
        loader.previews.warm(&Snapshot {
            root: root.to_owned(),
            changes: vec![git::Change {
                path: "example.ts".into(),
                old: None,
                index: 'A',
                work: 'M',
            }],
            ..Default::default()
        });
        let started = Instant::now();
        while loader.previews.get(root, "example.ts", false).is_none() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(read(false).contains("+const value = 'working'"));
        std::fs::write(root.join("example.ts"), "const value = 'external edit';\n").unwrap();
        // The immediate preview may be stale; the authoritative Text result
        // must reflect external edits before the UI enables line operations.
        assert!(
            loader
                .previews
                .get(root, "example.ts", false)
                .unwrap()
                .contains("+const value = 'working'")
        );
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
        loader.previews.warm(&Snapshot {
            root: root.join("other-project"),
            ..Default::default()
        });
        assert!(loader.previews.get(root, "example.ts", false).is_none());
    }
}
