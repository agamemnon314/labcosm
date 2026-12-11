use serde::{Deserialize, Serialize};
/// All levels are dimensionless simulation settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThermalDef {
    pub target: u16,
    pub hold: u16,
    pub safe: u16,
}
impl ThermalDef {
    pub(crate) fn valid(self) -> bool {
        self.target > self.safe && self.hold > 0
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThermalPhase {
    Heating,
    Holding,
    Cooling,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThermalCycle {
    pub level: u16,
    pub held: u16,
    pub phase: ThermalPhase,
}
impl ThermalCycle {
    pub(crate) fn new() -> Self {
        Self {
            level: 0,
            held: 0,
            phase: ThermalPhase::Heating,
        }
    }
    pub(crate) fn step(&mut self, d: ThermalDef, powered: bool) {
        match self.phase {
            ThermalPhase::Cooling => {
                self.level = self.level.saturating_sub(1);
            }
            _ if !powered => {
                self.level = self.level.saturating_sub(1);
                self.held = 0;
                self.phase = ThermalPhase::Heating;
            }
            ThermalPhase::Heating => {
                self.level += 1;
                if self.level == d.target {
                    self.phase = ThermalPhase::Holding;
                }
            }
            ThermalPhase::Holding => {
                self.held += 1;
                if self.held == d.hold {
                    self.phase = ThermalPhase::Cooling;
                }
            }
        }
    }
    pub(crate) fn remaining(self, d: ThermalDef) -> u64 {
        let cooldown = u64::from(d.target.saturating_sub(d.safe));
        match self.phase {
            ThermalPhase::Cooling => u64::from(self.level.saturating_sub(d.safe)),
            _ => {
                u64::from(d.target.saturating_sub(self.level))
                    + u64::from(d.hold.saturating_sub(self.held))
                    + cooldown
            }
        }
    }
    pub(crate) fn valid(self, d: ThermalDef) -> bool {
        match self.phase {
            ThermalPhase::Heating => self.level < d.target && self.held == 0,
            ThermalPhase::Holding => self.level == d.target && self.held < d.hold,
            ThermalPhase::Cooling => {
                self.level >= d.safe && self.level <= d.target && self.held == d.hold
            }
        }
    }
}
