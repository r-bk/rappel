mod atlas;
mod correction;
mod damage;
mod gpu;
mod graphs;
mod images;
mod paint;
mod rows;
mod swapchain;
mod window;
mod window_frame;
mod zoom;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use correction::Correction;
pub use errors::Error;
pub use gpu::{Adapter, Frame, Renderer, RendererOptions, adapters, has_adapter};
pub use paint::Painter;
pub use window::{Acquired, Instance, Wait, WindowRenderer};

use rappel_ui::{Rgba, Scene};

fn opacity(scene: &Scene) -> f32 {
    scene.opacity.clamp(0.0, 1.0)
}

fn zoom(scene: &Scene) -> Option<f32> {
    (scene.zoom < 1.0).then(|| scene.zoom.max(0.0))
}

fn faded(color: Rgba, opacity: f32) -> [f32; 4] {
    premultiplied(color).map(|channel| channel * opacity)
}

fn premultiplied(color: Rgba) -> [f32; 4] {
    let a = f32::from(color.a) / 255.0;
    [
        f32::from(color.r) / 255.0 * a,
        f32::from(color.g) / 255.0 * a,
        f32::from(color.b) / 255.0 * a,
        a,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    // Exercises which zoom of a scene the renderer draws.
    // Simulates the zoom of a band through a hide, at full size, and
    // values that no hide gives: above 1, below 0 and not a number.
    #[test]
    fn draws_a_zoom_only_below_one() {
        let zoomed = |value| {
            zoom(&Scene {
                zoom: value,
                ..Default::default()
            })
        };
        assert_eq!(zoomed(1.0), None);
        assert_eq!(zoomed(1.5), None);
        assert_eq!(zoomed(f32::NAN), None);
        assert_eq!(zoomed(0.8), Some(0.8));
        assert_eq!(zoomed(-1.0), Some(0.0));
    }
}
