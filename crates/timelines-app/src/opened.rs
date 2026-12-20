//! Files handed to the app by the system: dropped on the Dock or Finder icon, chosen with
//! "Open With", or passed on the command line. Each hand-over is kept as its own group so that
//! one file opens in the viewer and several go to Batch convert.

use eframe::egui;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static PENDING: Mutex<Vec<Vec<PathBuf>>> = Mutex::new(Vec::new());
static CTX: OnceLock<egui::Context> = OnceLock::new();

/// Queues a group of files and wakes the window so they are picked up on the next frame.
pub fn push(paths: Vec<PathBuf>) {
    if paths.is_empty() {
        return;
    }
    PENDING.lock().unwrap().push(paths);
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

/// Called once the window exists, so later hand-overs can wake it.
pub fn set_context(ctx: &egui::Context) {
    let _ = CTX.set(ctx.clone());
    if !PENDING.lock().unwrap().is_empty() {
        ctx.request_repaint();
    }
}

pub fn take() -> Vec<Vec<PathBuf>> {
    std::mem::take(&mut *PENDING.lock().unwrap())
}
