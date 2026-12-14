use super::diff_ui::DisplayRows;
use super::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) enum Source {
    File(PathBuf, String, bool, Option<String>),
    Untracked(PathBuf, String),
    Patch(String),
}

pub(super) enum Loaded {
    Preview(String, Arc<DisplayRows>),
    Text(String, Arc<DisplayRows>),
    Highlighted(Arc<DisplayRows>, Arc<Highlights>),
}

#[derive(Default)]
pub(super) struct Highlights {
    pub jobs: Vec<(egui::text::LayoutJob, egui::text::LayoutJob)>,
    pub bytes: usize,
}

impl Highlights {
    fn new(jobs: Vec<(egui::text::LayoutJob, egui::text::LayoutJob)>) -> Self {
        let bytes = jobs.capacity() * 2 * std::mem::size_of::<egui::text::LayoutJob>()
            + jobs
                .iter()
                .flat_map(|(a, b)| [a, b])
                .map(|job| {
                    job.text.capacity()
                        + job.sections.capacity() * std::mem::size_of::<egui::text::LayoutSection>()
                })
                .sum::<usize>();
        Self { jobs, bytes }
    }
}

struct Read {
    id: u64,
    source: Source,
    visible: Option<(Arc<String>, Arc<DisplayRows>)>,
}

pub(super) struct Cached {
    pub root: PathBuf,
    pub selection: (String, bool, Option<String>),
    pub patch: Arc<String>,
    pub rows: Arc<DisplayRows>,
    pub highlighted: Arc<Highlights>,
    pub bytes: usize,
}

type HighlightRequest = (u64, String, Arc<DisplayRows>);

// A single, replaceable request: clicking through files never queues obsolete
// diffs behind repository refreshes or remote operations.
pub(super) struct Loader {
    pub previews: Arc<git::diff_preview::Previews>,
    next: Option<Read>,
    pending: Arc<Mutex<Option<Read>>>,
    generation: Arc<AtomicU64>,
    wake: mpsc::SyncSender<()>,
    preview_pending: Arc<Mutex<Option<(u64, Source)>>>,
    preview_wake: mpsc::SyncSender<()>,
    highlights: Arc<Mutex<Option<HighlightRequest>>>,
    highlight_wake: mpsc::SyncSender<()>,
    pub receive: mpsc::Receiver<(u64, git::Result<Loaded>)>,
}

impl Loader {
    pub fn new(context: egui::Context) -> Self {
        let pending = Arc::new(Mutex::new(None::<Read>));
        let generation = Arc::new(AtomicU64::new(0));
        let (wake, requests) = mpsc::sync_channel(1);
        let (results, receive) = mpsc::channel();
        let previews = Arc::new(git::diff_preview::Previews::new());
        let prepared = previews.clone();
        let preview_pending = Arc::new(Mutex::new(None::<(u64, Source)>));
        let (preview_wake, preview_requests) = mpsc::sync_channel(1);
        let (preview_jobs, preview_generation) = (preview_pending.clone(), generation.clone());
        let (preview_results, preview_context) = (results.clone(), context.clone());
        // A Windows process launch itself cannot be cancelled. Preview delivery
        // must remain independent even while an obsolete Git process starts.
        std::thread::spawn(move || {
            while preview_requests.recv().is_ok() {
                let Some((id, source)) = preview_jobs.lock().unwrap().take() else {
                    continue;
                };
                if preview_generation.load(Ordering::Relaxed) != id {
                    continue;
                }
                let patch = match source {
                    Source::Untracked(root, file) => git::untracked_preview(&root, &file).ok(),
                    Source::File(root, file, staged, None) => prepared.get(&root, &file, staged),
                    _ => None,
                };
                let Some(patch) = patch else { continue };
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
        let highlights = Arc::new(Mutex::new(None::<HighlightRequest>));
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
                highlight::lines(&file, &rows, syntax, &theme, cancelled, |jobs| {
                    if cancelled() {
                        return;
                    }
                    let reply = Loaded::Highlighted(rows.clone(), Arc::new(Highlights::new(jobs)));
                    if highlight_results.send((id, Ok(reply))).is_ok() {
                        highlight_context.request_repaint();
                    }
                });
            }
        });
        let queued = pending.clone();
        let current = generation.clone();
        std::thread::spawn(move || {
            while requests.recv().is_ok() {
                let Some(Read {
                    id,
                    source,
                    visible,
                }) = queued.lock().unwrap().take()
                else {
                    continue;
                };
                let cancelled = || current.load(Ordering::Relaxed) != id;
                let result = match source {
                    Source::Untracked(root, file) => {
                        git::verify_untracked(&root, &file, &cancelled)
                    }
                    Source::File(root, file, staged, commit) => {
                        git::diff_cancellable(&root, &file, staged, commit.as_deref(), &cancelled)
                    }
                    Source::Patch(patch) => Ok(patch),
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
                let (patch, rows) = match visible {
                    Some((known, rows)) if known.as_str() == patch => (patch, rows),
                    _ => prepare(patch),
                };
                if cancelled() {
                    continue;
                }
                if results.send((id, Ok(Loaded::Text(patch, rows)))).is_err() {
                    break;
                }
                context.request_repaint();
            }
        });
        Self {
            previews,
            preview_pending,
            preview_wake,
            highlights,
            highlight_wake,
            next: None,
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
        self.highlights.lock().unwrap().take();
        id
    }

    // Color the rows actually accepted for display. A preview can arrive
    // before Git, or after it, and may differ from the verified patch.
    pub fn highlight(&self, id: u64, file: &str, rows: &Arc<DisplayRows>) {
        if rows.is_empty() || self.generation.load(Ordering::Relaxed) != id {
            return;
        }
        *self.highlights.lock().unwrap() = Some((id, file.into(), rows.clone()));
        let _ = self.highlight_wake.try_send(());
    }

    // A warm, small patch can be shown in the click frame. Never wait for
    // the batch mutex, touch the filesystem, or parse large input here.
    pub fn immediate(&self, source: &Source) -> Option<(String, Arc<DisplayRows>)> {
        let Source::File(root, file, staged, None) = source else {
            return None;
        };
        self.previews.try_small(root, file, *staged).map(prepare)
    }

    pub fn queue(
        &mut self,
        source: Source,
        visible: Option<(Arc<String>, Arc<DisplayRows>)>,
    ) -> u64 {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        if visible.is_none() {
            let preview = match &source {
                Source::File(root, file, staged, None) => {
                    Some(Source::File(root.clone(), file.clone(), *staged, None))
                }
                Source::Untracked(root, file) => {
                    Some(Source::Untracked(root.clone(), file.clone()))
                }
                _ => None,
            };
            if let Some(preview) = preview {
                *self.preview_pending.lock().unwrap() = Some((id, preview));
                let _ = self.preview_wake.try_send(());
            }
        }
        self.next = Some(Read {
            id,
            source,
            visible,
        });
        id
    }

    // Let the selected file reach the display before a Windows Git launch
    // can contend with drawing it. A cold read still starts immediately.
    // Return true to request the next frame, even if the pointer is idle.
    pub fn finish_frame(&mut self, initial_generation: u64) -> bool {
        let Some(read) = self.next.take() else {
            return false;
        };
        if self.generation.load(Ordering::Relaxed) != read.id {
            return false;
        }
        if read.visible.is_some() && read.id != initial_generation {
            self.next = Some(read);
            return true;
        }
        *self.pending.lock().unwrap() = Some(read);
        let _ = self.wake.try_send(());
        true
    }

    #[cfg(test)]
    fn request(&mut self, source: Source) -> u64 {
        let id = self.queue(source, None);
        self.finish_frame(0);
        id
    }
}

fn prepare(patch: String) -> (String, Arc<DisplayRows>) {
    let oversized = patch.len() > 2 * 1024 * 1024
        || patch.lines().count() > 20_000
        || patch.lines().any(|line| line.chars().count() > 2_000);
    if oversized {
        return (tr("此 Diff 超过文本预览上限（2 MiB、20,000 行或单行 2,000 字符）。可按整文件操作，或在资源管理器中打开查看。没有显示被截断的代码。").into(), Arc::default());
    }
    let rows = Arc::new(DisplayRows::new(diff_rows(&patch)));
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
        let mut loader = Loader::new(egui::Context::default());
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
                        loader.highlight(id, file, &rows);
                    }
                    Loaded::Highlighted(..) => break,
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
        let mut loader = Loader::new(egui::Context::default());
        for index in 0..100 {
            loader.request(Source::Patch(format!("@@ -1 +1 @@\n-old\n+{index}\n")));
        }
        let id = loader.request(Source::Patch(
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
                    loader.highlight(id, "current.ts", &rows);
                    text_seen = true;
                }
                Loaded::Highlighted(_, lines) => {
                    assert!(text_seen);
                    assert!(!lines.jobs.is_empty());
                    break;
                }
            }
        }
        assert_ne!(loader.cancel(), id);
    }

    #[test]
    fn frame_verifies_only_last_selection_and_reuses_matching_rows() {
        let mut loader = Loader::new(egui::Context::default());
        let (patch, rows) = prepare("@@ -1 +1 @@\n-old\n+new\n".into());
        let patch = Arc::new(patch);
        let previous = || Some((patch.clone(), rows.clone()));
        loader.queue(Source::Patch("discard".into()), None);
        let last = loader.queue(Source::Patch(patch.as_ref().clone()), previous());
        assert!(loader.receive.try_recv().is_err());
        assert!(loader.finish_frame(0));
        assert_eq!(loader.next.as_ref().unwrap().id, last);
        assert!(loader.pending.lock().unwrap().is_none());
        assert!(loader.finish_frame(last));
        assert!(!loader.finish_frame(last));
        let (id, result) = loader.receive.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(id, last);
        let Loaded::Text(_, verified) = result.unwrap() else {
            panic!("Expected verified text")
        };
        assert!(Arc::ptr_eq(&verified, &rows));

        let updated_id = loader.queue(
            Source::Patch("@@ -1 +1 @@\n-old\n+updated\n".into()),
            previous(),
        );
        assert!(loader.finish_frame(updated_id));
        let (_, result) = loader.receive.recv_timeout(Duration::from_secs(5)).unwrap();
        let Loaded::Text(_, updated) = result.unwrap() else {
            panic!("Expected changed text")
        };
        assert!(!Arc::ptr_eq(&updated, &rows));
        assert_eq!(updated[1].right.as_ref().unwrap().1, "updated");
        loader.queue(Source::Patch("cancelled".into()), previous());
        loader.cancel();
        assert!(!loader.finish_frame(updated_id));
    }

    #[test]
    fn gives_the_first_screen_colors_before_finishing_a_large_file() {
        let loader = Loader::new(egui::Context::default());
        let id = loader.cancel();
        let (_, rows) = prepare(format!(
            "@@ -0,0 +1,500 @@\n{}",
            "+const item = true;\n".repeat(500)
        ));
        loader.highlight(id, "large.ts", &rows);
        for expected in [64, rows.len()] {
            let (generation, reply) = loader
                .receive
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
            let Loaded::Highlighted(source, lines) = reply.unwrap() else {
                panic!("Expected highlights")
            };
            assert_eq!(generation, id);
            assert!(Arc::ptr_eq(&rows, &source));
            assert_eq!(lines.jobs.len(), expected);
            assert!(lines.bytes > 0);
        }
    }

    #[test]
    fn preview_highlighting_is_bound_to_the_rows_that_requested_it() {
        let loader = Loader::new(egui::Context::default());
        let id = loader.cancel();
        let (_, preview) = prepare("@@ -1 +1 @@\n-old\n+const x = 1;\n".into());
        let (_, verified) = prepare("@@ -1 +1 @@\n-old\n+const x = 2;\n".into());
        // No Git result is needed to color the visible preview.
        loader.highlight(id, "sample.ts", &preview);
        let (generation, reply) = loader.receive.recv_timeout(Duration::from_secs(5)).unwrap();
        let Loaded::Highlighted(rows, lines) = reply.unwrap() else {
            panic!("Expected highlights")
        };
        assert_eq!(generation, id);
        assert!(Arc::ptr_eq(&rows, &preview));
        assert!(!Arc::ptr_eq(&rows, &verified));
        assert!(!lines.jobs.is_empty());
        loader.cancel();
        loader.highlight(id, "sample.ts", &preview);
        assert!(loader.highlights.lock().unwrap().is_none());
    }

    #[test]
    fn file_requests_revalidate_working_tree_and_keep_index_side_separate() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        git::run(root, &["init", "-b", "main"]).unwrap();
        git::run(root, &["config", "core.autocrlf", "false"]).unwrap();
        std::fs::write(root.join("example.ts"), "const value = 'staged';\n").unwrap();
        git::run(root, &["add", "example.ts"]).unwrap();
        let mut loader = Loader::new(egui::Context::default());
        let previews = loader.previews.clone();
        let mut read = |staged| {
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
        previews.warm(&Snapshot {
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
        while previews.get(root, "example.ts", false).is_none() {
            assert!(started.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            previews
                .try_small(root, "example.ts", false)
                .unwrap()
                .contains("+const value = 'working'")
        );
        assert!(
            previews
                .try_small(&root.join("other"), "example.ts", false)
                .is_none()
        );
        assert!(read(false).contains("+const value = 'working'"));
        std::fs::write(root.join("example.ts"), "const value = 'external edit';\n").unwrap();
        // The immediate preview may be stale; the authoritative Text result
        // must reflect external edits before the UI enables line operations.
        assert!(
            previews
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
