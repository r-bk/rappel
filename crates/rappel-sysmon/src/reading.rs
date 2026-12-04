use std::{sync::Arc, time::Instant};

use crate::Options;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
    pub free: u64,
    pub shared: u64,
    pub buff_cache: u64,
    pub available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub received: f64,
    pub sent: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Io {
    pub read: f64,
    pub written: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub one: f32,
    pub five: f32,
    pub fifteen: f32,
    pub running: u32,
    pub threads: u32,
    pub cpus: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Interface {
    pub name: Arc<str>,
    pub traffic: Option<Traffic>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub cpu: Option<f32>,
    pub cores: Vec<f32>,
    pub load: Option<Load>,
    pub memory: Option<Memory>,
    pub network: Option<Traffic>,
    pub interfaces: Vec<Interface>,
    pub disk: Option<Io>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: Arc<str>,
    pub processes: u32,
    pub cpu: Option<f32>,
    pub memory: u64,
    pub disk: Option<Io>,
}

pub trait Sampler {
    fn read(&mut self, options: &Options, now: Instant, reading: &mut Reading);

    fn reset(&mut self);

    fn read_programs(&mut self, _now: Instant, programs: &mut Vec<Program>) {
        programs.clear();
    }

    fn forget_programs(&mut self) {}
}
