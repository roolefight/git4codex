#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod appearance;
mod git;
mod graph;
mod hosting;
mod i18n;
mod inline_diff;
mod ui;

fn main() -> eframe::Result {
    startup_checkpoint("main");
    let arguments: Vec<_> = std::env::args_os().collect();
    if arguments
        .get(1)
        .is_some_and(|a| a == "--rebase-sequence" || a == "--rebase-message")
    {
        let result = if arguments.len() == 4 {
            git::rebase::editor(
                std::path::Path::new(&arguments[2]),
                std::path::Path::new(&arguments[3]),
                arguments[1] == "--rebase-sequence",
            )
        } else {
            Err("Invalid editor arguments".into())
        };
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let smoke = arguments.iter().any(|arg| arg == "--smoke");
    let startup_maximized = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let window_maximized = startup_maximized.clone();
    let size = if smoke && matches!(std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref(), Ok("Narrow" | "MenuNarrow")) {
        [1080.0, 720.0]
    } else {
        [1360.0, 900.0]
    };
    eframe::run_native(
        "GITFROMIDEA",
        eframe::NativeOptions {
            // Winit's Windows maximize path calls ShowWindow even while hidden.
            // Preserve the restored preference, but defer applying it until a
            // complete frame has reached the front buffer.
            window_builder: Some(Box::new(move |builder| {
                window_maximized.store(
                    builder.maximized.unwrap_or(false),
                    std::sync::atomic::Ordering::Relaxed,
                );
                builder.with_maximized(false)
            })),
            persist_window: !arguments.iter().any(|arg| arg == "--smoke"),
            persistence_path: std::env::var_os("GIT_WORKBENCH_CAPTURE")
                .map(|path| std::path::PathBuf::from(path).with_extension("state.ron")),
            viewport: eframe::egui::ViewportBuilder::default()
                .with_decorations(false)
                .with_icon(
                    eframe::icon_data::from_png_bytes(include_bytes!("assets/app.png"))
                        .expect("Bundled app icon"),
                )
                .with_inner_size(size)
                .with_min_inner_size([1000.0, 680.0])
                .with_maximized(
                    !smoke
                        || std::env::var("GIT_WORKBENCH_SMOKE_VIEW").as_deref()
                            == Ok("StartupMaximized"),
                )
                // Keep existing projects, review drafts and window preferences.
                .with_app_id("git-workbench-desktop"),
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(move |cc| {
            startup_checkpoint("native_context");
            Ok(Box::new(ui::Workbench::new(
                cc,
                startup_maximized.load(std::sync::atomic::Ordering::Relaxed),
            )))
        }),
    )
}

// Only the isolated native smoke mode records startup timings. Normal launches
// do not create diagnostic files or retain a sampling thread.
pub(crate) fn startup_checkpoint(stage: &str) {
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    static SAMPLES: OnceLock<Mutex<Vec<(String, f64)>>> = OnceLock::new();
    let started = START.get_or_init(Instant::now);
    let Some(path) = std::env::var_os("GIT_WORKBENCH_CAPTURE")
        .filter(|_| std::env::args_os().any(|arg| arg == "--smoke"))
    else {
        return;
    };
    let mut samples = SAMPLES.get_or_init(Mutex::default).lock().unwrap();
    if samples.iter().any(|(name, _)| name == stage) {
        return;
    }
    samples.push((stage.into(), started.elapsed().as_secs_f64() * 1000.0));
    std::fs::write(
        std::path::PathBuf::from(path).with_extension("startup.json"),
        serde_json::to_vec_pretty(&*samples).unwrap(),
    )
    .expect("Write native startup timings");
}
