mod supervision;
use super::{ActionBlock, ActionCheck, ActionPhase, CommandOutcome, World};
use crate::{
    CoopGroupId, FacilityRole, JobCondition, JobId, SimTick, SkillMask, StationId,
    ToilCompleteMode, WorkerId,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoopRole {
    Operator,
    Witness,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopMember {
    pub role: CoopRole,
    pub worker: WorkerId,
    pub job: JobId,
    pub ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopExecutionSession {
    pub id: CoopGroupId,
    pub station: Option<StationId>,
    pub members: Vec<CoopMember>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trainee: Option<WorkerId>,
}

impl World {
    #[must_use]
    pub fn cooperative_sessions(&self) -> &[CoopExecutionSession] {
        &self.coop_sessions
    }

    pub(in crate::world) fn register_group(
        &mut self,
        station: Option<StationId>,
        lead: (WorkerId, JobId),
        others: &[(WorkerId, JobId)],
    ) {
        let witness = station
            .and_then(|id| self.station_idx(id))
            .is_some_and(|i| {
                self.stations[i].equipment.joint_witness
                    || matches!(
                        self.stations[i].equipment.operation,
                        Some(crate::OperationDef::Check { .. })
                    )
            });
        let members = std::iter::once(lead)
            .chain(others.iter().copied())
            .enumerate()
            .map(|(i, (worker, job))| CoopMember {
                role: if i == 0 {
                    CoopRole::Operator
                } else if i == 1 && witness {
                    CoopRole::Witness
                } else {
                    CoopRole::Assistant
                },
                worker,
                job,
                ready: self.member_ready(worker, job, false),
            })
            .collect();
        self.coop_sessions.push(CoopExecutionSession {
            id: CoopGroupId(lead.1.0),
            station,
            members,
            trainee: None,
        });
    }
    fn member_ready(&self, worker: WorkerId, job: JobId, paused: bool) -> bool {
        self.worker_idx(worker)
            .and_then(|i| self.workers[i].cur_driver.as_ref())
            .is_some_and(|d| {
                d.job_id == job
                    && !d.ended
                    && !paused
                    && d.cur_toil()
                        .is_some_and(|t| t.complete_mode == ToilCompleteMode::Delay)
            })
    }
    pub(super) fn refresh_groups(&mut self, paused_jobs: &BTreeSet<JobId>) {
        if self.coop_sessions.is_empty() {
            return;
        }
        let mut groups = std::mem::take(&mut self.coop_sessions);
        groups.retain_mut(|s| {
            for m in &mut s.members {
                if !self.worker_idx(m.worker).is_some_and(|w| {
                    self.workers[w]
                        .cur_job
                        .as_ref()
                        .is_some_and(|j| j.id == m.job)
                }) {
                    return false;
                }
                m.ready = self.member_ready(m.worker, m.job, paused_jobs.contains(&m.job));
            }
            true
        });
        self.coop_sessions = groups;
    }

    pub(super) fn compute_frozen_coop_jobs(
        &self,
        now: SimTick,
        managed_jobs: &BTreeSet<JobId>,
    ) -> HashSet<JobId> {
        self.coop_sessions
            .iter()
            .filter(|s| {
                let physical = s
                    .members
                    .first()
                    .is_some_and(|m| !managed_jobs.contains(&m.job));
                let unavailable = physical
                    && s.station.is_some_and(|id| {
                        self.check_station_action(
                            None,
                            id,
                            FacilityRole::Process,
                            None,
                            ActionPhase::Ongoing,
                        )
                        .is_err()
                    });
                unavailable
                    || !s.members.iter().all(|m| {
                        m.ready
                            && self
                                .worker_idx(m.worker)
                                .and_then(|w| self.workers[w].cur_driver.as_ref())
                                .is_some_and(|d| d.toil_started_tick < now)
                    })
            })
            .flat_map(|s| s.members.iter().map(|m| m.job))
            .collect()
    }
    pub(in crate::world) fn group_for(&self, w: usize) -> Option<&CoopExecutionSession> {
        let job = self.workers[w].cur_job.as_ref()?.id;
        self.coop_sessions
            .iter()
            .find(|s| s.members.iter().any(|m| m.job == job))
    }
    pub(in crate::world) fn check_joint(
        &self,
        station: StationId,
        operator: WorkerId,
        witness: WorkerId,
        skill: SkillMask,
        ticks: u64,
    ) -> ActionCheck {
        self.check_pair(station, operator, witness, skill, ticks, false)
    }
    pub(in crate::world) fn check_pair(
        &self,
        station: StationId,
        operator: WorkerId,
        witness: WorkerId,
        skill: SkillMask,
        ticks: u64,
        training: bool,
    ) -> ActionCheck {
        let st = &self.stations[self
            .station_idx(station)
            .ok_or(ActionBlock::UnknownStation)?];
        if !training
            && let Some(operation) = st.equipment.operation
            && !matches!(operation,crate::OperationDef::Check{duration,witness_skill,..} if duration.get()==ticks && witness_skill==skill)
        {
            return Err(ActionBlock::ModeUnavailable);
        }
        if operator == witness || ticks == 0 || st.extra_interaction_pos.is_empty() {
            return Err(ActionBlock::RoleMismatch);
        }
        if self.station_is_busy(station) {
            return Err(ActionBlock::StationBusy);
        }
        for (slot, id) in [operator, witness].into_iter().enumerate() {
            let i = self.available_operator(id)?;
            self.check_station_action(
                if training && slot == 1 { None } else { Some(i) },
                station,
                FacilityRole::Process,
                None,
                ActionPhase::Start,
            )?;
            if self.institution.enforce_skills
                && (!self.workers[i].skills.satisfies(st.required_skills)
                    || (slot == 1 && !self.workers[i].skills.satisfies(skill)))
            {
                return Err(ActionBlock::MissingSkill);
            }
            if !self.can_reach(self.workers[i].pos, st.interaction_spot_for_slot(slot)) {
                return Err(ActionBlock::Unreachable);
            }
        }
        Ok(())
    }
    pub(in crate::world) fn start_joint(
        &mut self,
        station: StationId,
        operator: WorkerId,
        witness: WorkerId,
        ticks: u64,
    ) -> CommandOutcome {
        let now = self.now_tick();
        let group = CoopGroupId(self.ids.next_job_id);
        let mut members = Vec::new();
        let mut walk = 0;
        for (slot, id) in [operator, witness].into_iter().enumerate() {
            let i = self.worker_idx(id).expect("validated joint operator");
            let job = self
                .launch_physical_coop_station_worker_job(
                    i,
                    station,
                    group,
                    2,
                    slot,
                    ticks,
                    0,
                    crate::EnvironmentImpact::ShedsParticles,
                    None,
                    Default::default(),
                    &[],
                    1000,
                    None,
                    now,
                )
                .expect("checked path");
            walk = walk.max(
                self.workers[i]
                    .cur_job
                    .as_ref()
                    .expect("joint job")
                    .walk_ticks,
            );
            members.push((id, job));
        }
        self.register_group(Some(station), members[0], &members[1..]);
        self.coop_sessions.last_mut().expect("registered").members[1].role = CoopRole::Witness;
        CommandOutcome::Accepted {
            job_id: members[0].1,
            start_tick: now,
            expected_end_tick: SimTick(now.0.saturating_add(walk).saturating_add(ticks)),
        }
    }
    pub(in crate::world) fn finish_direct_group(
        &mut self,
        w: usize,
        cond: JobCondition,
        now: SimTick,
        managed_jobs: &BTreeSet<JobId>,
    ) -> bool {
        let Some(s) = self.group_for(w) else {
            return false;
        };
        if self.workers[w]
            .cur_job
            .as_ref()
            .is_some_and(|j| managed_jobs.contains(&j.id))
        {
            return false;
        }
        let result = s
            .trainee
            .zip(s.station)
            .map(|(trainee, station)| (trainee, station, s.id, s.members[0].worker));
        let members = s.members.clone();
        if cond == JobCondition::Succeeded
            && let Some((trainee, station, session, mentor)) = result
        {
            let i = self.worker_idx(trainee).expect("group member");
            self.workers[i]
                .training
                .complete_course(crate::CourseResult {
                    session,
                    station,
                    finished: now,
                    mentor,
                    assessed: None,
                });
        }
        for m in members {
            let i = self.worker_idx(m.worker).expect("registered worker");
            self.cleanup_current_job(i, cond, now);
        }
        true
    }
    pub(in crate::world) fn validate_groups(
        &self,
        paused_jobs: &BTreeSet<JobId>,
    ) -> Result<(), String> {
        let mut seen = HashSet::new();
        for s in &self.coop_sessions {
            if s.members.len() < 2 || s.members[0].job.0 != s.id.0 {
                return Err("invalid cooperative identity".into());
            }
            for (i, m) in s.members.iter().enumerate() {
                let j = self
                    .worker_idx(m.worker)
                    .and_then(|w| self.workers[w].cur_job.as_ref())
                    .ok_or("missing group worker")?;
                if j.id != m.job
                    || !seen.insert(m.job)
                    || j.target_station != s.station
                    || (i == 0) != (m.role == CoopRole::Operator)
                    || self.member_ready(m.worker, m.job, paused_jobs.contains(&m.job)) != m.ready
                {
                    return Err("invalid cooperative member".into());
                }
                if let Some(station) = s.station
                    && !self
                        .reservations
                        .reserved_by_claimant(station, m.worker)
                        .is_some_and(|r| r.coop_group == Some(s.id))
                {
                    return Err("missing shared claim".into());
                }
            }
        }
        self.validate_supervision()
    }
}
