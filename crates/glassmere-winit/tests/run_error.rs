use glassmere_winit::RunError;
use std::error::Error as _;

fn is_send_sync<T: Send + Sync + 'static>() {}

#[test]
fn a_run_error_fits_box_dyn_error_in_main() {
    is_send_sync::<RunError>();
    let boxed: Box<dyn std::error::Error> = RunError::Graphics("no adapter".into()).into();
    assert_eq!(boxed.to_string(), "no adapter");
}

#[test]
fn a_run_error_says_where_it_came_from_and_keeps_the_cause() {
    let event_loop = RunError::EventLoop("not supported".into());
    assert_eq!(event_loop.to_string(), "event loop: not supported");
    assert_eq!(event_loop.source().unwrap().to_string(), "not supported");

    let window = RunError::Window("no display".into());
    assert_eq!(window.to_string(), "window: no display");
    assert_eq!(window.source().unwrap().to_string(), "no display");

    let gpu = RunError::Gpu("lost".into());
    assert_eq!(gpu.to_string(), "graphics: lost");
    assert_eq!(gpu.source().unwrap().to_string(), "lost");

    let sheet = RunError::Stylesheet("app.css: line 3: bad".into());
    assert_eq!(sheet.to_string(), "app.css: line 3: bad");
    assert!(sheet.source().is_none());
}

#[cfg(feature = "gpu")]
#[test]
fn a_render_error_keeps_its_cause() {
    use glassmere_render_wgpu::RenderError;

    let render = RunError::from(RenderError::DrawText("removed".into()));
    assert_eq!(render.to_string(), "text not drawn: removed");
    assert_eq!(
        render.source().unwrap().to_string(),
        "text not drawn: removed"
    );
}
