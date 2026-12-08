#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod git;
mod graph;
mod hosting;
mod inline_diff;
mod ui;

fn main() -> eframe::Result {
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
    eframe::run_native(
        "Git Workbench",
        eframe::NativeOptions {
            persist_window: !arguments.iter().any(|arg| arg == "--smoke"),
            persistence_path: std::env::var_os("GIT_WORKBENCH_CAPTURE")
                .map(|path| std::path::PathBuf::from(path).with_extension("state.ron")),
            viewport: eframe::egui::ViewportBuilder::default()
                .with_inner_size([1360.0, 900.0])
                .with_min_inner_size([900.0, 600.0])
                .with_app_id("git-workbench-desktop"),
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(ui::Workbench::new(cc)))),
    )
}
