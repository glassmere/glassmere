//! The `GpuSetup` example of the crate documentation: it builds the options
//! and the callback it shows.
use glassmere_winit::{AppOptions, GpuSetup};

#[test]
fn the_documented_gpu_setup_builds() {
    let options = AppOptions {
        gpu: Some(GpuSetup::new(|renderer| {
            renderer.set_custom_draw(
                7,
                Some(Box::new(|draw| {
                    let _ = draw.format;
                })),
            );
        })),
        ..AppOptions::default()
    };
    assert!(options.gpu.is_some());
}
