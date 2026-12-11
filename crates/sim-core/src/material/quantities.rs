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
    Measure,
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
    Measure {
        carrier: SampleId,
        portion: PortionId,
    },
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) signal: Option<u8>,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Withdrawal {
    pub tick: SimTick,
    pub process: ProcessId,
    pub station: StationId,
    pub carrier: SampleId,
    pub portion: PortionId,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub tick: SimTick,
    pub input: Withdrawal,
    pub value: u8,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuantityView {
    pub containers: Vec<ContainerView>,
    pub transfers: Vec<Transfer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<Reading>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub withdrawals: Vec<Withdrawal>,
}
impl QuantityView {
    pub fn is_empty(&self) -> bool {
        self.containers.is_empty()
            && self.transfers.is_empty()
            && self.withdrawals.is_empty()
            && self.readings.is_empty()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct QuantityInventory {
    containers: BTreeMap<SampleId, ContainerView>,
    roots: BTreeMap<PortionId, (SampleId, u32)>,
    transfers: Vec<Transfer>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    readings: Vec<Reading>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    withdrawals: Vec<Withdrawal>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    warm: BTreeMap<PortionId, u8>,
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
    pub(crate) fn view(
        &self,
        visible: impl Fn(SampleId) -> bool,
        panel: impl Fn(StationId) -> bool,
    ) -> QuantityView {
        QuantityView {
            withdrawals: self
                .withdrawals
                .iter()
                .filter(|w| panel(w.station))
                .copied()
                .collect(),
            readings: self
                .readings
                .iter()
                .filter(|r| panel(r.input.station))
                .copied()
                .collect(),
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
            BenchAction::Measure { carrier, portion } => {
                let c = self
                    .containers
                    .get(&carrier)
                    .ok_or(ActionBlock::UnknownSample)?;
                if c.portion != Some(portion) {
                    return Err(ActionBlock::WrongProcess);
                }
                Ok(())
            }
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
        } = exec.operation
        else {
            return;
        };
        let src = self.containers.get_mut(&source).expect("admitted source");
        src.units -= units;
        if src.units == 0 {
            src.portion = None;
        }
        self.allocated += 1;
        let child = PortionId(self.allocated);
        if let Some(warm) = self.warm.get(&portion).copied() {
            self.warm.insert(child, warm);
        }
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
    pub(crate) fn expose(&mut self, carrier: SampleId) {
        if let Some(id) = self.containers.get(&carrier).and_then(|c| c.portion) {
            let warm = self.warm.entry(id).or_default();
            *warm = warm.saturating_add(1).min(100);
        }
    }
    pub(crate) fn withdraw(&mut self, exec: BenchExecution, now: SimTick) -> Option<u8> {
        let BenchAction::Measure { carrier, portion } = exec.operation else {
            return None;
        };
        let c = self.containers.get_mut(&carrier).expect("admitted carrier");
        c.units -= 1;
        if c.units == 0 {
            c.portion = None;
        }
        self.withdrawals.push(Withdrawal {
            tick: now,
            process: exec.process,
            station: exec.station,
            carrier,
            portion,
        });
        Some(100 - self.warm.get(&portion).copied().unwrap_or(0))
    }
    fn withdrawal(&self, exec: BenchExecution) -> Option<Withdrawal> {
        self.withdrawals.iter().copied().find(|w| {
            w.process == exec.process
                && w.station == exec.station
                && exec.operation
                    == (BenchAction::Measure {
                        carrier: w.carrier,
                        portion: w.portion,
                    })
        })
    }
    pub(crate) fn check_pending(&self, exec: BenchExecution) -> bool {
        match exec.operation {
            BenchAction::Measure { .. } => {
                exec.signal.is_some_and(|x| x <= 100)
                    && self.withdrawal(exec).is_some()
                    && !self
                        .readings
                        .iter()
                        .any(|r| r.input.process == exec.process)
            }
            BenchAction::Aliquot { .. } => {
                exec.signal.is_none() && self.check(exec.operation).is_ok()
            }
        }
    }
    pub(crate) fn finish(&mut self, exec: BenchExecution, now: SimTick) {
        if let Some(value) = exec.signal {
            let input = self.withdrawal(exec).expect("accepted measurement");
            self.readings.push(Reading {
                input,
                tick: now,
                value,
            });
        } else {
            self.transfer(exec, now);
        }
    }
    pub(crate) fn validate(
        &self,
        known: impl Fn(SampleId) -> bool,
        now: SimTick,
        next_process: u64,
    ) -> Result<(), String> {
        let mut balance = self.roots.clone();
        let mut processes = BTreeSet::new();
        let mut created: BTreeMap<_, _> = self.roots.keys().map(|&id| (id, SimTick(0))).collect();
        let valid_process = |id: ProcessId| id.0 > 0 && id.0 < next_process;
        for event in &self.transfers {
            let Some((carrier, left)) = balance.get_mut(&event.parent) else {
                return Err("missing parent portion".into());
            };
            if event.tick > now
                || !valid_process(event.process)
                || created.get(&event.parent).is_none_or(|t| *t > event.tick)
                || *carrier != event.from
                || event.units == 0
                || *left < event.units
                || event.child <= event.parent
                || !processes.insert(event.process)
            {
                return Err("invalid aliquot receipt".into());
            }
            created.insert(event.child, event.tick);
            *left -= event.units;
            if balance
                .insert(event.child, (event.to, event.units))
                .is_some()
            {
                return Err("duplicate child portion".into());
            }
        }
        for w in &self.withdrawals {
            let Some((carrier, left)) = balance.get_mut(&w.portion) else {
                return Err("unknown measured portion".into());
            };
            if w.tick > now
                || !valid_process(w.process)
                || created.get(&w.portion).is_none_or(|t| *t > w.tick)
                || *carrier != w.carrier
                || *left == 0
                || !processes.insert(w.process)
            {
                return Err("invalid withdrawal".into());
            }
            *left -= 1;
        }
        let mut published = BTreeSet::new();
        for r in &self.readings {
            if r.tick > now
                || !self.withdrawals.contains(&r.input)
                || r.tick <= r.input.tick
                || r.value > 100
                || !published.insert(r.input.process)
            {
                return Err("invalid reading".into());
            }
        }
        if self
            .warm
            .iter()
            .any(|(p, v)| !balance.contains_key(p) || *v > 100)
        {
            return Err("invalid portion condition".into());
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
