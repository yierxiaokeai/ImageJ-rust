#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("ImageJ Rust 桌面版只支持 Windows。");

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod results;
#[cfg(windows)]
mod shell;
#[cfg(windows)]
mod workspace;

#[cfg(windows)]
fn main() {
    use eframe::{NativeOptions, Renderer, egui};
    let paths = std::env::args_os()
        .skip(1)
        .map(std::path::PathBuf::from)
        .collect();
    let options = NativeOptions {
        renderer: Renderer::Glow,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1224.0, 804.0])
            .with_min_inner_size([880.0, 590.0])
            .with_maximized(true)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    let result = eframe::run_native(
        "ImageJ Rust",
        options,
        Box::new(move |cc| {
            shell::style(&cc.egui_ctx);
            Ok(Box::new(app::App::new(paths)))
        }),
    );
    if let Err(error) = result {
        rfd::MessageDialog::new()
            .set_title("无法启动 ImageJ Rust")
            .set_description(format!("{error}\n\n请检查显卡驱动是否支持 OpenGL 3.3。"))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
