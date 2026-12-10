use super::*;

#[derive(Clone, Default)]
struct Switches {
    step: usize,
    waiting: bool,
    requested: Option<Instant>,
    samples: Vec<serde_json::Value>,
}

pub(super) fn save_image(path: &std::path::Path, image: &egui::ColorImage) {
    let file = std::fs::File::create(path).expect("Create native capture");
    let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("Native capture header");
    let bytes: Vec<_> = image
        .pixels
        .iter()
        .flat_map(|pixel| pixel.to_array())
        .collect();
    writer
        .write_image_data(&bytes)
        .expect("Native capture pixels");
}

impl Workbench {
    pub(super) fn smoke_menu(
        &self,
        ctx: &egui::Context,
        button: &egui::Response,
        bounds: Option<egui::Rect>,
    ) {
        if !std::env::args().any(|argument| argument == "--smoke")
            || !matches!(std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref(), Ok("Menu" | "MenuNarrow"))
            || self.busy || self.started.elapsed() < Duration::from_secs(3)
        {
            return;
        }
        if let Some(bounds) = bounds {
            assert!(ctx.content_rect().contains_rect(bounds.expand(6.0)), "Main menu extends outside the native window");
            assert!(bounds.height() < 480.0, "Git menu has become an ungrouped action list");
        } else {
            egui::Popup::open_id(ctx, egui::Popup::default_response_id(button));
            ctx.request_repaint();
        }
    }

    pub(super) fn smoke_interaction(&mut self, ctx: &egui::Context) {
        let Some(destination) = std::env::var_os("GIT_WORKBENCH_CAPTURE") else {
            return;
        };
        let destination = PathBuf::from(destination);
        if std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref() == Ok("LogLayout")
            && self.started.elapsed() > Duration::from_secs(3)
            && self.log_commit.is_empty()
            && !self.busy
        {
            if let Some(commit) = self.log.first() {
                self.focused_tool = Some("git");
                self.select_log_commit(commit.hash.clone());
            }
        }
        let first = destination.with_extension("first.png");
        if !first.exists() {
            if let Some(image) = ctx.input(|input| {
                input.events.iter().find_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            }) {
                crate::startup_checkpoint("first_presented_frame");
                assert!(image.width() >= 900 && image.height() >= 600);
                let bright = image
                    .pixels
                    .iter()
                    .filter(|pixel| pixel.r() > 235 && pixel.g() > 235 && pixel.b() > 235)
                    .count();
                assert!(
                    bright * 5 < image.pixels.len(),
                    "First presented frame is mostly white"
                );
                save_image(&first, &image);
            }
        }
        if std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref() != Ok("FileSwitch")
            || self.started.elapsed() < Duration::from_secs(3)
        {
            return;
        }
        let key = egui::Id::new("file-switch-verification");
        let mut probe = ctx.data(|data| data.get_temp::<Switches>(key).unwrap_or_default());
        let files: Vec<_> = self
            .state
            .as_ref()
            .into_iter()
            .flat_map(|s| &s.changes)
            .filter(|change| !change.conflict())
            .take(3)
            .map(|change| (change.path.clone(), change.staged()))
            .collect();
        if files.len() < 3 {
            return;
        }
        if probe.waiting && !self.rows.is_empty() {
            let sample = probe.samples.last_mut().unwrap();
            if sample["display_ms"].is_null() {
                sample["display_ms"] =
                    (probe.requested.unwrap().elapsed().as_secs_f64() * 1000.0).into();
            }
        }
        if probe.waiting && !self.diff_loading {
            let expected = &files[(probe.step - 1) % files.len()];
            assert!(
                self.selected
                    .as_ref()
                    .is_some_and(|selected| selected.0 == expected.0 && selected.1 == expected.1)
            );
            assert!(!self.rows.is_empty(), "Selected file did not render");
            probe.samples.last_mut().unwrap()["verified_ms"] = probe
                .requested
                .unwrap()
                .elapsed()
                .as_secs_f64()
                .mul_add(1000.0, 0.0)
                .into();
            probe.waiting = false;
        }
        if !probe.waiting && probe.step < 12 && !self.busy {
            // Keep a real status refresh running while selecting a different
            // file, then immediately supersede another selection.
            if probe.step == 0 || probe.step == 6 {
                self.refresh();
            }
            let file = &files[probe.step % files.len()];
            let started = Instant::now();
            probe.requested = Some(started);
            self.select(
                files[(probe.step + 1) % files.len()].0.clone(),
                files[(probe.step + 1) % files.len()].1,
                None,
            );
            self.select(file.0.clone(), file.1, None);
            assert!(
                self.selected
                    .as_ref()
                    .is_some_and(|selection| selection.0 == file.0)
            );
            let prepared = self.root().is_some_and(|root| {
                self.diff_loader
                    .previews
                    .get(&root, &file.0, file.1)
                    .is_some()
            });
            probe.samples.push(serde_json::json!({ "file":file.0, "staged":file.1, "prepared_preview":prepared, "selection_ms":started.elapsed().as_secs_f64()*1000.0, "cached_text":!self.rows.is_empty(), "display_ms":null, "verified_ms":null }));
            probe.step += 1;
            probe.waiting = true;
        }
        if probe.step == 12 && !probe.waiting {
            let cached = probe
                .samples
                .iter()
                .filter(|sample| sample["cached_text"] == true)
                .count();
            assert!(
                cached >= 6,
                "Recent files were not retained in the bounded cache"
            );
            std::fs::write(
                destination.with_extension("switches.json"),
                serde_json::to_vec_pretty(&probe.samples).unwrap(),
            )
            .expect("Write file-switch measurements");
        } else {
            ctx.request_repaint_after(Duration::from_millis(5));
        }
        ctx.data_mut(|data| data.insert_temp(key, probe));
    }
}
