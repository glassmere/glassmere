//! A build without the GPU renderer, asked for a GPU by name, opens its window
//! on the CPU renderer and says so. It opens a real window, so it runs only
//! when named, as CI does under Xvfb:
//! `cargo test -p glassmere-winit --no-default-features --test cpu_only_window`.

#[cfg(not(feature = "gpu"))]
fn main() -> Result<(), glassmere_winit::RunError> {
    use glassmere_winit::{AppOptions, GraphicsBackend, GraphicsOptions, run_with};

    let options = AppOptions {
        // Ends the run; a window that presents nothing does not get there.
        frame_limit: Some(3),
        graphics: GraphicsOptions {
            backend: GraphicsBackend::Direct3D12,
            ..Default::default()
        },
        ..Default::default()
    };
    run_with(options, (), |(), _| {})
}

#[cfg(feature = "gpu")]
fn main() {}
