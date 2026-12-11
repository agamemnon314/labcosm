use crate::{ActionBlock, ProcessId, SampleDef, SampleId, SimTick, StationId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VesselDef {
    pub capacity: u32,
    pub initial: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BenchKind {
    Aliquot,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchDef {
    pub kind: BenchKind,
    pub duration: NonZeroU64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PortionId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BenchAction {
    Aliquot {
        source: SampleId,
        portion: PortionId,
        destination: SampleId,
        units: u32,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BenchExecution {
    pub process: ProcessId,
    pub station: StationId,
    pub operation: BenchAction,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerView {
    pub carrier: SampleId,
    pub capacity: u32,
    pub portion: Option<PortionId>,
    pub units: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transfer {
    pub tick: SimTick,
    pub process: ProcessId,
    pub parent: PortionId,
    pub child: PortionId,
    pub from: SampleId,
    pub to: SampleId,
    pub units: u32,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantityView {
    pub containers: Vec<ContainerView>,
    pub transfers: Vec<Transfer>,
}
impl QuantityView {
    pub fn is_empty(&self) -> bool {
        self.containers.is_empty() && self.transfers.is_empty()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct QuantityInventory {
    containers: BTreeMap<SampleId, ContainerView>,
    roots: BTreeMap<PortionId, (SampleId, u32)>,
    transfers: Vec<Transfer>,
    allocated: u64,
}
impl QuantityInventory {
    pub(crate) fn is_empty(&self) -> bool {
        self.containers.is_empty()
    }
    pub(crate) fn from_samples(samples: &[SampleDef]) -> Result<Self, String> {
        let mut inv = Self::default();
        let mut seeds: Vec<_> = samples
            .iter()
            .filter_map(|s| s.quantity.map(|d| (s.id, d)))
            .collect();
        seeds.sort_by_key(|x| x.0);
        for (carrier, d) in seeds {
            if d.capacity == 0 || d.initial > d.capacity {
                return Err("invalid initial quantitative container".into());
            }
            let portion = (d.initial > 0).then(|| {
                inv.allocated += 1;
                let id = PortionId(inv.allocated);
                inv.roots.insert(id, (carrier, d.initial));
                id
            });
            inv.containers.insert(
                carrier,
                ContainerView {
                    carrier,
                    capacity: d.capacity,
                    portion,
                    units: d.initial,
                },
            );
        }
        Ok(inv)
    }
    pub(crate) fn view(&self, visible: impl Fn(SampleId) -> bool) -> QuantityView {
        QuantityView {
            containers: self
                .containers
                .values()
                .filter(|v| visible(v.carrier))
                .copied()
                .collect(),
            transfers: self
                .transfers
                .iter()
                .filter(|t| visible(t.from) && visible(t.to))
                .copied()
                .collect(),
        }
    }
    pub(crate) fn check(&self, op: BenchAction) -> Result<(), ActionBlock> {
        match op {
            BenchAction::Aliquot {
                source,
                portion,
                destination,
                units,
            } => {
                let src = self
                    .containers
                    .get(&source)
                    .ok_or(ActionBlock::UnknownSample)?;
                let dst = self
                    .containers
                    .get(&destination)
                    .ok_or(ActionBlock::UnknownSample)?;
                if src.portion != Some(portion) {
                    return Err(ActionBlock::WrongProcess);
                }
                if units == 0 || units > src.units {
                    return Err(ActionBlock::InvalidQuantity);
                }
                if source == destination || dst.portion.is_some() {
                    return Err(ActionBlock::SlotOccupied);
                }
                if units > dst.capacity {
                    return Err(ActionBlock::ContainerCapacity);
                }
                Ok(())
            }
        }
    }
    pub(crate) fn transfer(&mut self, exec: BenchExecution, now: SimTick) {
        let BenchAction::Aliquot {
            source,
            portion,
            destination,
            units,
        } = exec.operation;
        let src = self.containers.get_mut(&source).expect("admitted source");
        src.units -= units;
        if src.units == 0 {
            src.portion = None;
        }
        self.allocated += 1;
        let child = PortionId(self.allocated);
        let dst = self
            .containers
            .get_mut(&destination)
            .expect("admitted destination");
        dst.units = units;
        dst.portion = Some(child);
        self.transfers.push(Transfer {
            tick: now,
            process: exec.process,
            parent: portion,
            child,
            from: source,
            to: destination,
            units,
        });
    }
    pub(crate) fn validate(&self, known: impl Fn(SampleId) -> bool) -> Result<(), String> {
        let mut balance = self.roots.clone();
        let mut processes = BTreeSet::new();
        for event in &self.transfers {
            let Some((carrier, left)) = balance.get_mut(&event.parent) else {
                return Err("missing parent portion".into());
            };
            if *carrier != event.from
                || event.units == 0
                || *left < event.units
                || event.child <= event.parent
                || !processes.insert(event.process)
            {
                return Err("invalid aliquot receipt".into());
            }
            *left -= event.units;
            if balance
                .insert(event.child, (event.to, event.units))
                .is_some()
            {
                return Err("duplicate child portion".into());
            }
        }
        if balance.keys().map(|id| id.0).max().unwrap_or(0) != self.allocated {
            return Err("invalid portion allocator".into());
        }
        for (key, c) in &self.containers {
            if !known(*key)
                || *key != c.carrier
                || c.capacity == 0
                || c.units > c.capacity
                || c.portion.is_some() != (c.units > 0)
            {
                return Err("invalid quantitative container".into());
            }
            if let Some(p) = c.portion
                && balance.remove(&p) != Some((*key, c.units))
            {
                return Err("container balance mismatch".into());
            }
        }
        if balance.values().any(|(_, left)| *left != 0) {
            return Err("unaccounted material".into());
        }
        Ok(())
    }
}
