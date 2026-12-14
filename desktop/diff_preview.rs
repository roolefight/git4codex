use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

// Previews are read-only. Every selection still runs its own authoritative diff
// before line operations become available. Keep the whole cache below 8 MiB.
#[derive(Default)]
struct Cache {
    root: PathBuf,
    patches: BTreeMap<(String, bool), String>,
    bytes: usize,
}

pub struct Previews {
    cache: Arc<Mutex<Cache>>,
    pending: Arc<Mutex<Option<(u64, PathBuf, [bool; 2])>>>,
    generation: Arc<AtomicU64>,
    wake: mpsc::SyncSender<()>,
}

impl Previews {
    pub fn new() -> Self {
        let cache = Arc::new(Mutex::new(Cache::default()));
        let pending = Arc::new(Mutex::new(None::<(u64, PathBuf, [bool; 2])>));
        let generation = Arc::new(AtomicU64::new(0));
        let (wake, receive) = mpsc::sync_channel(1);
        let (stored, queued, current) = (cache.clone(), pending.clone(), generation.clone());
        thread::spawn(move || {
            while receive.recv().is_ok() {
                let Some((id, root, sides)) = queued.lock().unwrap().take() else {
                    continue;
                };
                let cancelled = || current.load(Ordering::Relaxed) != id;
                for (staged, needed) in [false, true].into_iter().zip(sides) {
                    if !needed || cancelled() {
                        continue;
                    }
                    let Ok(patches) = batch(&root, staged, &cancelled) else {
                        continue;
                    };
                    let mut cache = stored.lock().unwrap();
                    if cancelled() {
                        break;
                    }
                    cache.patches.retain(|(_, side), _| *side != staged);
                    cache.bytes = cache
                        .patches
                        .iter()
                        .map(|((file, _), patch)| file.len() + patch.len())
                        .sum();
                    for (file, patch) in patches {
                        let bytes = file.len() + patch.len();
                        if cache.bytes + bytes > 8 * 1024 * 1024 {
                            continue;
                        }
                        cache.bytes += bytes;
                        cache.patches.insert((file, staged), patch);
                    }
                }
            }
        });
        Self {
            cache,
            pending,
            generation,
            wake,
        }
    }

    pub fn warm(&self, state: &Snapshot) {
        self.enqueue(
            &state.root,
            [
                state
                    .changes
                    .iter()
                    .any(|change| change.unstaged() && change.work != '?' && !change.conflict()),
                state.changes.iter().any(Change::staged),
            ],
        );
    }

    pub fn warm_all(&self, root: &Path) {
        self.enqueue(root, [true, true]);
    }

    pub fn is_for(&self, root: &Path) -> bool {
        self.cache.lock().unwrap().root == root
    }

    fn enqueue(&self, root: &Path, sides: [bool; 2]) {
        let id = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let mut cache = self.cache.lock().unwrap();
        if cache.root != root {
            *cache = Cache {
                root: root.to_owned(),
                ..Default::default()
            };
        }
        drop(cache);
        *self.pending.lock().unwrap() = Some((id, root.to_owned(), sides));
        let _ = self.wake.try_send(());
    }

    pub fn try_small(&self, root: &Path, file: &str, staged: bool) -> Option<String> {
        let cache = self.cache.try_lock().ok()?;
        if cache.root != root {
            return None;
        }
        let patch = cache.patches.get(&(file.into(), staged))?;
        (patch.len() <= 4096 && patch.lines().take(65).count() <= 64).then(|| patch.clone())
    }

    pub fn get(&self, root: &Path, file: &str, staged: bool) -> Option<String> {
        let cache = self.cache.lock().unwrap();
        (cache.root == root)
            .then(|| cache.patches.get(&(file.into(), staged)).cloned())
            .flatten()
    }
}

fn batch(
    root: &Path,
    staged: bool,
    cancelled: &dyn Fn() -> bool,
) -> Result<BTreeMap<String, String>> {
    let mut args = vec![
        "diff",
        "--raw",
        "-z",
        "--patch",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--diff-filter=AMDT",
        "--unified=12",
    ];
    if staged {
        args.push("--cached");
    }
    args.push("--");
    let (success, bytes) = output_cancellable(root, &args, None, cancelled)?;
    if !success {
        return Err("Preview unavailable".into());
    }
    if bytes.is_empty() {
        return Ok(BTreeMap::new());
    }
    // Keep raw paths paired with patches before decoding. A non-UTF-8 file
    // must not discard the preloaded diffs for the rest of the repository.
    let boundary = bytes
        .windows(2)
        .position(|w| w == b"\0\0")
        .ok_or("Incomplete preview")?;
    let fields: Vec<_> = bytes[..boundary].split(|b| *b == 0).collect();
    let patches = &bytes[boundary + 2..];
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in patches.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b"diff --git ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    if fields.len() != starts.len() * 2 || starts.first() != Some(&0) {
        return Err("Ambiguous preview; use a single-file diff".into());
    }
    starts.push(patches.len());
    let mut result = BTreeMap::new();
    for (record, range) in fields.chunks_exact(2).zip(starts.windows(2)) {
        if !record[0].starts_with(b":")
            || !matches!(record[0].last(), Some(b'M' | b'A' | b'D' | b'T'))
        {
            return Err("Unsupported preview record".into());
        }
        if let (Ok(path), Ok(patch)) = (
            std::str::from_utf8(record[1]),
            std::str::from_utf8(&patches[range[0]..range[1]]),
        ) {
            result.insert(path.to_owned(), patch.to_owned());
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_previews_match_git_for_quoted_paths_binary_and_index_changes() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        run(root, &["init", "-b", "main"]).unwrap();
        run(root, &["config", "core.autocrlf", "false"]).unwrap();
        for file in ["space name.ts", "中文.md", "binary.dat", "deleted.txt"] {
            fs::write(root.join(file), "original\n").unwrap();
        }
        run(root, &["add", "."]).unwrap();
        run(
            root,
            &[
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-m",
                "base",
            ],
        )
        .unwrap();
        fs::write(root.join("space name.ts"), "staged\n").unwrap();
        run(root, &["add", "space name.ts"]).unwrap();
        fs::write(root.join("space name.ts"), "working\n").unwrap();
        fs::write(root.join("中文.md"), "changed\n").unwrap();
        fs::write(root.join("binary.dat"), b"\0binary\0").unwrap();
        fs::remove_file(root.join("deleted.txt")).unwrap();
        for staged in [false, true] {
            let patches = batch(root, staged, &|| false).unwrap();
            assert_eq!(patches.len(), if staged { 1 } else { 4 });
            for (file, patch) in patches {
                assert_eq!(patch, diff(root, &file, staged, None).unwrap());
                // Also compare with the normal Git launcher on Windows.
                let mut args = vec![
                    "-c", "color.ui=false", "diff", "--no-ext-diff",
                    "--no-textconv", "--no-renames", "--unified=12",
                ];
                if staged {
                    args.push("--cached");
                }
                args.extend(["--", &file]);
                assert_eq!(patch, run(root, &args).unwrap());
            }
        }
        fs::write(root.join("space name.ts"), b"legacy text: \xff\xfe\n").unwrap();
        let remaining = batch(root, false, &|| false).unwrap();
        assert!(!remaining.contains_key("space name.ts"));
        assert_eq!(
            remaining["中文.md"],
            diff(root, "中文.md", false, None).unwrap()
        );
        assert!(batch(root, false, &|| true).is_err());
    }
}
