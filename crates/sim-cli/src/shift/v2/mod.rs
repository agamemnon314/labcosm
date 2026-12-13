//! Experimental shift-v2. An experiment lead is independent of each physical executor.
use super::{
    model::{Change, Event, Profile, Source},
    read,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sim_core::{
    Command, CommandOutcome, JobId, PhysicalAction, ScenarioDef, SkillMask, StationId as S,
    WorkerAction, WorkerControl, WorkerId as P, WorkerObservation, World, WorldIntervention,
};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    fs,
    path::Path,
};
mod calendar;
mod communication;
mod decisions;
mod forecast;
use forecast::Forecast;
mod model;
pub(super) mod operations;
mod organization;
mod strategy;
use organization::{Gate, Office, Right, Scope};
use strategy::*;
mod research;
mod runner;
pub(super) use research::research;
mod session;
mod study;
pub(super) mod team;
use calendar::{Calendar, CalendarPolicy};
use model::*;
pub(super) use runner::run;
use study::{Study, Treatment};
