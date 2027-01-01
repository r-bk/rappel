use smithay_client_toolkit::{
    delegate_dispatch2, delegate_registry,
    output::{OutputHandler, OutputInfo, OutputState},
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
};
use wayland_client::{
    Connection, QueueHandle, globals::registry_queue_init, protocol::wl_output::WlOutput,
};

use crate::{Error, errors::kind::*};

#[derive(Clone, Debug, PartialEq)]
pub struct Survey {
    pub globals: Vec<(String, u32)>,
    pub monitors: Vec<Monitor>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub name: String,
    pub model: String,
    pub size: (i32, i32),
    pub refresh: f64,
    pub logical_size: Option<(i32, i32)>,
    pub scale: i32,
}

struct Surveyor {
    registry: RegistryState,
    outputs: OutputState,
}

pub fn survey() -> Result<Survey, Error> {
    let connection = Connection::connect_to_env().map_err(|error| {
        tracing::warn!(%error, "cannot connect to the Wayland compositor");
        NO_COMPOSITOR
    })?;
    look(&connection)
}

fn look(connection: &Connection) -> Result<Survey, Error> {
    let (globals, mut queue) = registry_queue_init(connection).map_err(|error| {
        tracing::warn!(%error, "cannot list the globals of the compositor");
        DISCONNECTED
    })?;
    let mut listed: Vec<(String, u32)> = globals.contents().with_list(|list| {
        list.iter()
            .map(|global| (global.interface.clone(), global.version))
            .collect()
    });
    listed.sort();
    let mut surveyor = Surveyor {
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &queue.handle()),
    };
    for _ in 0..2 {
        queue.roundtrip(&mut surveyor).map_err(|error| {
            tracing::warn!(%error, "the compositor does not tell its outputs");
            DISCONNECTED
        })?;
    }
    let outputs = &surveyor.outputs;
    Ok(Survey {
        globals: listed,
        monitors: outputs
            .outputs()
            .filter_map(|output| outputs.info(&output))
            .map(Monitor::from)
            .collect(),
    })
}

impl From<OutputInfo> for Monitor {
    fn from(info: OutputInfo) -> Monitor {
        let mode = info.modes.iter().find(|mode| mode.current);
        Monitor {
            name: info.name.unwrap_or_default(),
            model: format!("{} {}", info.make, info.model).trim().to_owned(),
            size: mode.map_or((0, 0), |mode| mode.dimensions),
            refresh: mode.map_or(0.0, |mode| f64::from(mode.refresh_rate) / 1000.0),
            logical_size: info.logical_size,
            scale: info.scale_factor,
        }
    }
}

impl OutputHandler for Surveyor {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }

    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ProvidesRegistryState for Surveyor {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }

    registry_handlers![OutputState];
}

delegate_registry!(Surveyor);
delegate_dispatch2!(Surveyor);

#[cfg(test)]
mod tests {
    use std::{
        os::unix::net::UnixStream,
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        thread,
        time::Duration,
    };

    use wayland_server::{
        Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource,
        protocol::{
            wl_compositor::{self, WlCompositor},
            wl_output::{Mode, Subpixel, Transform, WlOutput as ServerOutput},
        },
    };

    use super::*;

    struct Server;

    impl GlobalDispatch<WlCompositor, ()> for Server {
        fn bind(
            _: &mut Self,
            _: &DisplayHandle,
            _: &Client,
            resource: New<WlCompositor>,
            _: &(),
            data_init: &mut DataInit<'_, Self>,
        ) {
            data_init.init(resource, ());
        }
    }

    impl Dispatch<WlCompositor, ()> for Server {
        fn request(
            _: &mut Self,
            _: &Client,
            _: &WlCompositor,
            _: wl_compositor::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
        }
    }

    impl GlobalDispatch<ServerOutput, ()> for Server {
        fn bind(
            _: &mut Self,
            _: &DisplayHandle,
            _: &Client,
            resource: New<ServerOutput>,
            _: &(),
            data_init: &mut DataInit<'_, Self>,
        ) {
            let output = data_init.init(resource, ());
            output.geometry(
                0,
                0,
                600,
                340,
                Subpixel::Unknown,
                "ACME".to_owned(),
                "Wide 27".to_owned(),
                Transform::Normal,
            );
            output.mode(Mode::empty(), 1280, 720, 60_000);
            output.mode(Mode::Current, 3840, 2160, 59_997);
            output.scale(2);
            output.name("DP-1".to_owned());
            output.description("ACME Wide 27 with the serial 12345".to_owned());
            output.done();
        }
    }

    impl Dispatch<ServerOutput, ()> for Server {
        fn request(
            _: &mut Self,
            _: &Client,
            _: &ServerOutput,
            _: <ServerOutput as Resource>::Request,
            _: &(),
            _: &DisplayHandle,
            _: &mut DataInit<'_, Self>,
        ) {
        }
    }

    // Exercises what rappel report reads from the compositor.
    // Simulates a compositor in a thread of the test, with one monitor that
    // has a second mode and whose description holds a serial number.
    #[test]
    fn lists_the_globals_and_the_monitors() {
        // Start the compositor, which serves until the end of the test.
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut display = Display::<Server>::new().unwrap();
        let mut handle = display.handle();
        handle.create_global::<Server, WlCompositor, ()>(6, ());
        handle.create_global::<Server, ServerOutput, ()>(4, ());
        handle.insert_client(theirs, Arc::new(())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let serving = thread::spawn(move || {
            while !stopped.load(Ordering::Relaxed) {
                display.dispatch_clients(&mut Server).unwrap();
                display.flush_clients().unwrap();
                thread::sleep(Duration::from_millis(1));
            }
        });
        // The globals come by name with their versions.
        let survey = look(&Connection::from_socket(ours).unwrap()).unwrap();
        assert_eq!(
            survey.globals,
            [("wl_compositor".to_owned(), 6), ("wl_output".to_owned(), 4)]
        );
        // The monitor comes with its current mode, and without its
        // description, which may hold a serial number.
        assert_eq!(
            survey.monitors,
            [Monitor {
                name: "DP-1".to_owned(),
                model: "ACME Wide 27".to_owned(),
                size: (3840, 2160),
                refresh: 59.997,
                logical_size: None,
                scale: 2,
            }]
        );
        stop.store(true, Ordering::Relaxed);
        serving.join().unwrap();
    }
}
