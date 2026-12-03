//! Explicitly enabled profiling hooks; absent from ordinary builds.

pub(crate) fn checkpoint(stage: &str, device: Option<&wgpu::Device>) {
    #[cfg(feature = "diagnostics")]
    {
        use std::io::{self, Write};
        if std::env::var_os("GLASSMERE_MEMORY_TRACE").is_none() {
            return;
        }
        if let Some(device) = device {
            let _ = device.poll(wgpu::PollType::wait_indefinitely());
            if let Some(report) = device.generate_allocator_report() {
                eprintln!(
                    "GPU_MEMORY {stage} allocated={} reserved={} allocations={}",
                    report.total_allocated_bytes,
                    report.total_reserved_bytes,
                    report.allocations.len()
                );
            }
        }
        println!("MEMORY_STAGE {stage}");
        let _ = io::stdout().flush();
        let _ = io::stdin().read_line(&mut String::new());
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = (stage, device);
}

pub(crate) fn render_statistics(stage: &str, stats: glassmere_render_wgpu::RenderStats) {
    #[cfg(feature = "diagnostics")]
    if std::env::var_os("GLASSMERE_MEMORY_TRACE").is_some() {
        eprintln!("RENDER_STATS {stage} {stats:?}");
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = (stage, stats);
}
