//! Explicitly enabled profiling hooks; absent from ordinary builds.

use crate::gpu;

#[cfg_attr(
    feature = "diagnostics",
    expect(
        clippy::let_underscore_must_use,
        clippy::print_stdout,
        reason = "the memory trace is best effort, and scripts/measure-window-memory.ps1 reads it"
    )
)]
pub(crate) fn checkpoint(stage: &str, device: Option<&gpu::Device>) {
    #[cfg(feature = "diagnostics")]
    {
        use std::io::{self, Write};
        if std::env::var_os("GLASSMERE_MEMORY_TRACE").is_none() {
            return;
        }
        if let Some(device) = device {
            gpu::report_memory(stage, device);
        }
        println!("MEMORY_STAGE {stage}");
        let _ = io::stdout().flush();
        let _ = io::stdin().read_line(&mut String::new());
    }
    #[cfg(not(feature = "diagnostics"))]
    let _ = (stage, device);
}
