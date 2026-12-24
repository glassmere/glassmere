//! Hands a drag that left the window to the operating system.
//!
//! The core's side is payload-agnostic (`Context::dragging`, `export_drag`,
//! `finish_exported_drag`), so what can leave the app is decided here alone:
//! files, through the `drag` crate, on Windows and macOS. Text needs a data
//! object of our own and would be one more arm in `start`.
use glassmere_core::{DragOutcome, DragPayload};
use std::sync::mpsc::Receiver;
use winit::window::Window;

/// Starts a system drag. `None` means this payload cannot leave the app here,
/// and the in-app drag goes on. On Windows this returns only when the
/// drag is over; on macOS the outcome arrives later.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn start(window: &Window, payload: &DragPayload) -> Option<Receiver<DragOutcome>> {
    let DragPayload::Files(files) = payload else {
        return None;
    };
    if !draggable(files) {
        tracing::warn!("system drag not started: no files, or one the shell cannot name");
        return None;
    }
    let (sender, receiver) = std::sync::mpsc::channel();
    drag::start_drag(
        window,
        drag::DragItem::Files(files.clone()),
        drag::Image::Raw(include_bytes!("drag-icon.png").to_vec()),
        move |result, _| {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "the receiver is gone once nobody waits for the outcome"
            )]
            let _ = sender.send(match result {
                drag::DragResult::Dropped => DragOutcome::Dropped,
                drag::DragResult::Cancel => DragOutcome::Cancelled,
            });
        },
        // Always a copy. A move makes the receiving app delete the
        // source file; add a flag on the payload when an app needs that.
        drag::Options::default(),
    )
    // A file that does not exist is the usual reason.
    .inspect_err(|error| tracing::warn!("system drag not started: {error}"))
    .ok()?;
    Some(receiver)
}

// The `drag` crate needs a GTK window on Linux, which winit does not
// give us. Upgrade path: XDND and wl_data_device of our own.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn start(_: &Window, _: &DragPayload) -> Option<Receiver<DragOutcome>> {
    None
}

#[cfg(any(windows, target_os = "macos"))]
fn draggable(files: &[std::path::PathBuf]) -> bool {
    !files.is_empty() && files.iter().all(|file| shell_can_name(file))
}

/// `drag` panics on a path the shell has no item for. It resolves each file,
/// which on Windows gives the `\\?\` form, and keeps that form for a network
/// share or a path past `MAX_PATH`. A file that cannot be resolved is left to
/// `drag`, which reports it.
#[cfg(windows)]
fn shell_can_name(file: &std::path::Path) -> bool {
    let Ok(resolved) = file.canonicalize() else {
        return true;
    };
    let resolved = resolved.to_string_lossy();
    let plain = resolved.strip_prefix(r"\\?\").unwrap_or(&resolved);
    plain.as_bytes().get(1) == Some(&b':') && plain.encode_utf16().count() < 260
}

#[cfg(target_os = "macos")]
fn shell_can_name(_: &std::path::Path) -> bool {
    true
}

#[cfg(all(test, windows))]
mod tests {
    use super::draggable;
    use std::path::PathBuf;

    #[test]
    fn an_ordinary_file_can_be_dragged_out() {
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(draggable(&[file]));
    }

    #[test]
    fn a_drag_of_no_files_stays_inside() {
        assert!(!draggable(&[]));
    }

    #[test]
    fn a_file_past_the_shells_path_length_stays_inside() {
        let root = std::env::temp_dir().join(format!("glassmere-drag-{}", std::process::id()));
        let folder = root.join("a".repeat(150)).join("b".repeat(150));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("file.txt"), "x").unwrap();
        let dragged = draggable(&[folder.join("file.txt")]);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(!dragged);
    }
}
