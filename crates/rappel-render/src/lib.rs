mod atlas;
mod correction;
mod gpu;
mod rows;
mod window;

pub mod errors {
    tighterror::include_errors!(errors);
}

pub use correction::Correction;
pub use errors::Error;
pub use gpu::{Frame, Renderer, RendererOptions};
pub use window::{Instance, Presented, WindowRenderer};

use rappel_ui::{Rgba, Scene};

fn opacity(scene: &Scene) -> f32 {
    scene.opacity.clamp(0.0, 1.0)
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
