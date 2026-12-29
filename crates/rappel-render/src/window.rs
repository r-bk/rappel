use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use rappel_ui::{Rgba, Scene};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::{
    Error, RendererOptions,
    damage::Damage,
    errors::kind::*,
    faded,
    gpu::{self, Gpu},
    opacity,
    swapchain::Swapchain,
    zoom,
};

const WINDOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acquired {
    Ready,
    Waiting,
    Skipped,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wait {
    pub time: Duration,
    pub gpu: bool,
}

struct Image {
    texture: wgpu::CurrentSurfaceTexture,
    wait: Wait,
}

pub struct Instance(wgpu::Instance);

impl Default for Instance {
    fn default() -> Self {
        Instance(gpu::instance())
    }
}

pub struct WindowRenderer {
    gpu: Gpu,
    surface: Arc<wgpu::Surface<'static>>,
    swapchain: Swapchain<Image>,
    frame: Option<wgpu::SurfaceTexture>,
    config: wgpu::SurfaceConfiguration,
    configured: bool,
    damage: Option<Damage>,
    wait: Wait,
}

impl WindowRenderer {
    pub fn new<W>(
        instance: &Instance,
        options: RendererOptions,
        window: W,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self, Error>
    where
        W: HasWindowHandle + HasDisplayHandle + Send + Sync + 'static,
    {
        let correction = options.correction.check()?;
        let surface = instance.0.create_surface(window).map_err(|error| {
            tracing::warn!(%error, "cannot make a GPU surface for the window");
            NO_SURFACE
        })?;
        let adapter = gpu::adapter(&instance.0, options.software, Some(&surface))?;
        let caps = surface.get_capabilities(&adapter);
        let Some((present_mode, alpha_mode)) =
            choose(&caps.formats, &caps.present_modes, &caps.alpha_modes)
        else {
            tracing::warn!(
                formats = ?caps.formats,
                alpha_modes = ?caps.alpha_modes,
                "the window surface lacks Bgra8Unorm or a known alpha mode"
            );
            return UNSUPPORTED_SURFACE.into();
        };
        let gpu = Gpu::new(&adapter, correction, WINDOW_FORMAT)?;
        let surface = Arc::new(surface);
        Ok(WindowRenderer {
            swapchain: swapchain(gpu.device.clone(), Arc::clone(&surface), wake)?,
            frame: None,
            gpu,
            surface,
            config: wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: WINDOW_FORMAT,
                color_space: wgpu::SurfaceColorSpace::Auto,
                width: 0,
                height: 0,
                present_mode,
                desired_maximum_frame_latency: 2,
                alpha_mode,
                view_formats: Vec::new(),
            },
            configured: false,
            damage: Some(Damage::default()),
            wait: Wait::default(),
        })
    }

    pub fn adapter_name(&self) -> &str {
        self.gpu.adapter_name()
    }

    pub fn is_software(&self) -> bool {
        self.gpu.is_software()
    }

    pub fn max_size(&self) -> u32 {
        self.gpu.max_size()
    }

    pub fn draws_subpixel(&self) -> bool {
        self.gpu.draws_subpixel()
    }

    pub fn draws_translucent(&self) -> bool {
        self.config.alpha_mode == wgpu::CompositeAlphaMode::PreMultiplied
    }

    pub fn last_wait(&self) -> Wait {
        self.wait
    }

    pub fn set_damage_regions(&mut self, on: bool) {
        if on != self.damage.is_some() {
            self.damage = on.then(Damage::default);
        }
    }

    pub fn acquire(&mut self, width: u32, height: u32) -> Result<Acquired, Error> {
        self.wait = Wait::default();
        if width == 0 || height == 0 {
            return EMPTY_SCENE.into();
        }
        if width > self.gpu.max_size() || height > self.gpu.max_size() {
            return TOO_LARGE.into();
        }
        if self.holds(width, height) {
            return Ok(Acquired::Ready);
        }
        self.frame = None;
        self.frame = self.next_frame(width, height)?;
        Ok(match (&self.frame, self.swapchain.is_waiting()) {
            (Some(_), _) => Acquired::Ready,
            (None, true) => Acquired::Waiting,
            (None, false) => Acquired::Skipped,
        })
    }

    pub fn present(&mut self, scene: &Scene) -> Result<(), Error> {
        if !self.holds(scene.width, scene.height) {
            return NO_IMAGE.into();
        }
        let Some(frame) = self.frame.take() else {
            return NO_IMAGE.into();
        };
        if let Some(damage) = &mut self.damage {
            damage.add(scene);
        }
        let draws = self.gpu.prepare(scene)?;
        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let translucent = self.draws_translucent();
        let clear = clear(scene, translucent);
        let zoom = zoom(scene).filter(|_| translucent);
        let encoder = self.gpu.encode(draws, &view, clear, zoom);
        self.gpu.queue.submit([encoder.finish()]);
        let regions = self
            .damage
            .as_mut()
            .map_or_else(Vec::new, |damage| damage.take(scene.width, scene.height));
        self.gpu.queue.present_with_damage(frame, &regions);
        Ok(())
    }

    fn holds(&self, width: u32, height: u32) -> bool {
        self.frame
            .as_ref()
            .is_some_and(|frame| frame.texture.width() == width && frame.texture.height() == height)
    }

    fn configure(&mut self, width: u32, height: u32) -> Result<(), Error> {
        if let Some(damage) = &mut self.damage {
            damage.whole();
        }
        self.config.width = width;
        self.config.height = height;
        let scope = self
            .gpu
            .device
            .push_error_scope(wgpu::ErrorFilter::Validation);
        self.surface.configure(&self.gpu.device, &self.config);
        self.configured = gpu::block_on(scope.pop()).is_none();
        if !self.configured {
            tracing::trace!("the window surface cannot be configured");
            return SURFACE_LOST.into();
        }
        Ok(())
    }

    fn next_frame(
        &mut self,
        width: u32,
        height: u32,
    ) -> Result<Option<wgpu::SurfaceTexture>, Error> {
        for _ in 0..3 {
            let resized = self.config.width != width || self.config.height != height;
            if !self.swapchain.is_waiting() && (resized || !self.configured) {
                self.configure(width, height)?;
            }
            let Some(image) = self.swapchain.take()? else {
                return Ok(None);
            };
            self.wait.time += image.wait.time;
            self.wait.gpu |= image.wait.gpu;
            let resized = self.config.width != width || self.config.height != height;
            match image.texture {
                _ if resized => {}
                wgpu::CurrentSurfaceTexture::Success(frame) => return Ok(Some(frame)),
                wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    self.configured = false;
                    return Ok(Some(frame));
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    return Ok(None);
                }
                wgpu::CurrentSurfaceTexture::Outdated => self.configured = false,
                status @ (wgpu::CurrentSurfaceTexture::Lost
                | wgpu::CurrentSurfaceTexture::Validation) => {
                    tracing::trace!(?status, "the window surface gives no frame");
                    return SURFACE_LOST.into();
                }
            }
        }
        Ok(None)
    }
}

fn swapchain(
    device: wgpu::Device,
    surface: Arc<wgpu::Surface<'static>>,
    wake: impl Fn() + Send + 'static,
) -> Result<Swapchain<Image>, Error> {
    let acquire = move || {
        let idle = device
            .poll(wgpu::PollType::Poll)
            .is_ok_and(|status| status.is_queue_empty());
        let started = Instant::now();
        let texture = surface.get_current_texture();
        Image {
            texture,
            wait: Wait {
                time: started.elapsed(),
                gpu: !idle,
            },
        }
    };
    Swapchain::new(acquire, wake)
}

fn choose(
    formats: &[wgpu::TextureFormat],
    present_modes: &[wgpu::PresentMode],
    alpha_modes: &[wgpu::CompositeAlphaMode],
) -> Option<(wgpu::PresentMode, wgpu::CompositeAlphaMode)> {
    if !formats.contains(&WINDOW_FORMAT) {
        return None;
    }
    let present_mode = if present_modes.contains(&wgpu::PresentMode::Mailbox) {
        wgpu::PresentMode::Mailbox
    } else {
        wgpu::PresentMode::Fifo
    };
    let alpha_mode = [
        wgpu::CompositeAlphaMode::PreMultiplied,
        wgpu::CompositeAlphaMode::Opaque,
        wgpu::CompositeAlphaMode::Inherit,
    ]
    .into_iter()
    .find(|mode| alpha_modes.contains(mode))?;
    Some((present_mode, alpha_mode))
}

fn clear(scene: &Scene, translucent: bool) -> [f32; 4] {
    if translucent && scene.body.is_some() {
        [0.0; 4]
    } else if translucent {
        faded(scene.background, opacity(scene))
    } else {
        faded(
            Rgba {
                a: 255,
                ..scene.background
            },
            1.0,
        )
    }
}

#[cfg(test)]
mod tests {
    use wgpu::{
        CompositeAlphaMode::{Inherit, Opaque, PostMultiplied, PreMultiplied},
        PresentMode::{Fifo, Immediate, Mailbox},
        TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm},
    };

    use rappel_ui::{Rgba, Scene};

    use super::{choose, clear};

    // Exercises the choice of format, present mode and alpha mode.
    // Simulates Mesa on Wayland, which lists an sRGB format first and offers
    // Mailbox and premultiplied alpha.
    #[test]
    fn picks_unorm_mailbox_and_premultiplied_alpha() {
        let chosen = choose(
            &[Bgra8UnormSrgb, Bgra8Unorm],
            &[Fifo, Mailbox, Immediate],
            &[Opaque, PreMultiplied],
        );
        assert_eq!(chosen, Some((Mailbox, PreMultiplied)));
    }

    // Exercises the fallbacks of the present mode and the alpha mode.
    // Simulates drivers that offer neither Mailbox nor premultiplied alpha,
    // one of them not even opaque alpha.
    #[test]
    fn falls_back_to_fifo_and_opaque_alpha() {
        let chosen = choose(&[Bgra8Unorm], &[Fifo], &[Inherit, Opaque]);
        assert_eq!(chosen, Some((Fifo, Opaque)));
        let chosen = choose(&[Bgra8Unorm], &[Fifo], &[PostMultiplied, Inherit]);
        assert_eq!(chosen, Some((Fifo, Inherit)));
    }

    // Exercises a window that takes no Bgra8Unorm frames.
    // Simulates a driver that offers only RGBA and sRGB formats.
    #[test]
    fn refuses_a_window_without_bgra8_unorm() {
        let chosen = choose(&[Bgra8UnormSrgb, Rgba8Unorm], &[Fifo], &[Opaque]);
        assert_eq!(chosen, None);
    }

    // Exercises a window that offers no alpha mode rappel draws for.
    // Simulates a driver that offers only postmultiplied alpha.
    #[test]
    fn refuses_a_window_without_a_known_alpha_mode() {
        let chosen = choose(&[Bgra8Unorm], &[Fifo], &[PostMultiplied]);
        assert_eq!(chosen, None);
    }

    // Exercises the background of a window without premultiplied alpha.
    // Simulates a band with opacity below 1 halfway through a fade on such
    // a window, which must be drawn opaque, and on one with premultiplied
    // alpha, where the fade scales the premultiplied background.
    #[test]
    fn draws_the_background_opaque_without_premultiplied_alpha() {
        let scene = Scene {
            background: Rgba {
                r: 0xff,
                g: 0,
                b: 0,
                a: 0x80,
            },
            opacity: 0.5,
            ..Scene::default()
        };
        let a = 128.0 / 255.0;
        assert_eq!(clear(&scene, false), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(clear(&scene, true), [0.5 * a, 0.0, 0.0, 0.5 * a]);
    }

    // Exercises the clear color of a scene with a body.
    // Simulates the window of window mode inside its margin, on a GPU with
    // premultiplied alpha and on one without.
    #[test]
    fn clears_to_transparent_around_a_body() {
        let scene = Scene {
            background: Rgba::opaque(0xff, 0, 0),
            body: Some(rappel_ui::Area {
                x: 12,
                y: 12,
                width: 100,
                height: 50,
            }),
            ..Scene::default()
        };
        // The margin stays clear where the window can be translucent.
        assert_eq!(clear(&scene, true), [0.0; 4]);
        // Without premultiplied alpha the frame stays opaque.
        assert_eq!(clear(&scene, false), [1.0, 0.0, 0.0, 1.0]);
    }
}
