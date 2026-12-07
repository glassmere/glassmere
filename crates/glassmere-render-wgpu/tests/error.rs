use glassmere_render_wgpu::RenderError;
use std::error::Error as _;

fn is_send_sync<T: Send + Sync + 'static>() {}

#[test]
fn a_render_error_says_which_step_failed_and_keeps_the_cause() {
    is_send_sync::<RenderError>();
    let prepare = RenderError::PrepareText("atlas full".into());
    assert_eq!(prepare.to_string(), "text not prepared: atlas full");
    assert_eq!(prepare.source().unwrap().to_string(), "atlas full");

    let draw = RenderError::DrawText("removed from atlas".into());
    assert_eq!(draw.to_string(), "text not drawn: removed from atlas");
    assert_eq!(draw.source().unwrap().to_string(), "removed from atlas");
}
