use serde::{Deserialize, Serialize};
use std::fmt;

/// Stable worker identifier.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct WorkerId(pub u32);

/// Stable station identifier.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StationId(pub u32);

/// Stable physical sample identifier (`S8+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SampleId(pub u32);

/// Stable storage rack slot identifier (`S8+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct StorageSlotId(pub u32);

/// Stable reagent catalog identifier (`S11.1+`; `ReagentId(1)` is the legacy default reagent).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ReagentId(pub u32);

impl Default for ReagentId {
    fn default() -> Self {
        Self(1)
    }
}

/// Process / equipment compatibility family identifier (`S11.1+` metadata, used for `p-batch`/`s-batch` in `S11.2`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct FamilyId(pub u32);

/// Stable enclosed room identifier (`S14+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RoomId(pub u32);

/// Stable interior door / airlock identifier (`S14+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DoorId(pub u32);

/// Stable reusable Standard Operating Procedure identifier (`S15+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SopId(pub u32);

/// Stable physical operation-scope identifier for credentials (`S20.5+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct OperationScopeId(pub u32);

/// Stable batch production order identifier (`S15+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BatchOrderId(pub u32);

/// Bitmask of operator qualifications required by an atomic task or held by a worker (`S11.1+`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct SkillMask(pub u32);

impl SkillMask {
    pub const fn none() -> Self {
        Self::NONE
    }
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }
    pub const NONE: Self = Self(0);
    pub const UPSTREAM: Self = Self(1 << 0);
    pub const PURIFICATION: Self = Self(1 << 1);
    pub const ANALYTICAL: Self = Self(1 << 2);
    pub const DOCUMENTATION: Self = Self(1 << 3);
    pub const ENGINEERING: Self = Self(1 << 4);
    pub const ALL: Self = Self(0xFFFF_FFFF);

    #[must_use]
    pub const fn all() -> Self {
        Self::ALL
    }

    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn satisfies(self, required: Self) -> bool {
        (self.0 & required.0) == required.0
    }
}

impl Default for SkillMask {
    fn default() -> Self {
        Self::ALL
    }
}

/// Monotonic, non-reusable job identifier (mirrors `Job.loadID` from `UniqueIDsManager`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct JobId(pub u64);

/// Station execution identity, independent of order and job numbering.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProcessId(pub u64);

/// Stable execution identity derived from the first member's unique job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CoopGroupId(pub u64);

/// Monotonic, non-reusable queued task identifier.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TaskId(pub u64);

/// Monotonic, non-reusable station wait-request identifier for FIFO arbitration.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RequestId(pub u64);

impl fmt::Display for WorkerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "W{}", self.0)
    }
}

impl fmt::Display for StationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "S{}", self.0)
    }
}

impl fmt::Display for SampleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SMP{}", self.0)
    }
}

impl fmt::Display for StorageSlotId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SLOT{}", self.0)
    }
}

impl fmt::Display for ReagentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RG{}", self.0)
    }
}

impl fmt::Display for FamilyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FAM{}", self.0)
    }
}

impl fmt::Display for RoomId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RM{}", self.0)
    }
}

impl fmt::Display for DoorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DR{}", self.0)
    }
}

impl fmt::Display for SopId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SOP{}", self.0)
    }
}

impl fmt::Display for OperationScopeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OP{}", self.0)
    }
}

impl fmt::Display for BatchOrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ORD{}", self.0)
    }
}

impl fmt::Display for SkillMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SKILL({:#x})", self.0)
    }
}

impl fmt::Display for JobId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "J{}", self.0)
    }
}

impl fmt::Display for ProcessId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "P{}", self.0)
    }
}

impl fmt::Display for TaskId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "T{}", self.0)
    }
}

impl fmt::Display for RequestId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "R{}", self.0)
    }
}

/// Allocates monotonic, non-reusable runtime IDs (mirrors `Verse.UniqueIDsManager`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniqueIdsManager {
    pub next_process_id: u64,
    pub next_job_id: u64,
    pub next_task_id: u64,
    pub next_request_id: u64,
}

impl Default for UniqueIdsManager {
    fn default() -> Self {
        Self {
            next_process_id: 1,
            next_job_id: 1,
            next_task_id: 1,
            next_request_id: 1,
        }
    }
}

impl UniqueIdsManager {
    #[must_use]
    pub fn alloc_process_id(&mut self) -> ProcessId {
        let id = ProcessId(self.next_process_id);
        self.next_process_id = self
            .next_process_id
            .checked_add(1)
            .expect("process ID exhausted");
        id
    }

    #[must_use]
    pub fn alloc_job_id(&mut self) -> JobId {
        let id = JobId(self.next_job_id);
        self.next_job_id = self.next_job_id.saturating_add(1);
        id
    }

    #[must_use]
    pub fn alloc_task_id(&mut self) -> TaskId {
        let id = TaskId(self.next_task_id);
        self.next_task_id = self.next_task_id.saturating_add(1);
        id
    }

    #[must_use]
    pub fn alloc_request_id(&mut self) -> RequestId {
        let id = RequestId(self.next_request_id);
        self.next_request_id = self.next_request_id.saturating_add(1);
        id
    }
}
