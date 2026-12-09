use super::super::World;
use crate::scenario::GridPos;
use crate::spatial::IMPASSABLE_COST;
use std::collections::HashSet;

impl World {
    pub(super) fn validate_path_invariants(&self) -> Result<(), String> {
        let blocked: HashSet<GridPos> = self.blocked_cells().into_iter().collect();
        for w in &self.workers {
            Self::validate_batch_lease(w)?;
            if w.training.proficiency.rate_permille == 0
                || w.cur_driver
                    .as_ref()
                    .is_some_and(|d| d.work_credit_permille >= 1000)
            {
                return Err("invalid manual work ledger".into());
            }
            if w.cur_driver
                .as_ref()
                .is_some_and(|d| d.holding_for_recovery)
                && (w.pather.moving
                    || self.recovery_hold(w.id).is_none_or(|h| {
                        !self.samples.iter().any(|s| {
                            s.id == h.sample
                                && s.location
                                    == crate::SampleLocation::CarriedBy { worker_id: w.id }
                                && s.claim == Some(crate::MaterialClaim::Job(h.job))
                        }) || self.slot_idx(h.destination).is_none()
                    }))
            {
                return Err("invalid recovery custody".into());
            }
            if w.pather.step_ticks_left == IMPASSABLE_COST {
                return Err(format!(
                    "worker {} pather step_ticks_left={} exceeds walkable cost bound",
                    w.id, w.pather.step_ticks_left
                ));
            }
            if w.gown_transition
                .is_some_and(|t| t.ticks_left == 0 || t.target == w.gown || !w.pather.moving)
            {
                return Err(format!("invalid gown transition for {}", w.id));
            }
            if w.gowning_ticks_left() > w.pather.step_ticks_left {
                return Err(format!(
                    "worker {} gowning_ticks_left={} exceeds step_ticks_left={}",
                    w.id,
                    w.gowning_ticks_left(),
                    w.pather.step_ticks_left
                ));
            }
            if w.pather.moving {
                if w.pather.remaining_steps.is_empty() {
                    if w.pather.step_ticks_left == 0 || w.pather.destination != Some(w.pos) {
                        return Err(format!(
                            "worker {} pather moving with empty steps must be dwelling at destination (left={}, dest={:?}, pos={:?})",
                            w.id, w.pather.step_ticks_left, w.pather.destination, w.pos
                        ));
                    }
                } else if w.pather.destination != w.pather.remaining_steps.back().copied() {
                    return Err(format!(
                        "worker {} pather destination {:?} mismatches final step {:?}",
                        w.id,
                        w.pather.destination,
                        w.pather.remaining_steps.back().copied()
                    ));
                }
            } else if w.pather.destination.is_some()
                || !w.pather.remaining_steps.is_empty()
                || w.pather.step_ticks_left != 0
            {
                return Err(format!(
                    "worker {} idle pather holds destination={:?} steps={} step_ticks_left={}",
                    w.id,
                    w.pather.destination,
                    w.pather.remaining_steps.len(),
                    w.pather.step_ticks_left
                ));
            }
            let mut prev_pos = w.pos;
            for step in &w.pather.remaining_steps {
                if !self.room.contains(*step) || blocked.contains(step) {
                    return Err(format!(
                        "worker {} pather step ({},{}) out of bounds or blocked",
                        w.id, step.x, step.y
                    ));
                }
                let manhattan = (step.x - prev_pos.x).abs() + (step.y - prev_pos.y).abs();
                if manhattan != 1 {
                    return Err(format!(
                        "worker {} pather discontinuity from ({},{}) to ({},{})",
                        w.id, prev_pos.x, prev_pos.y, step.x, step.y
                    ));
                }
                prev_pos = *step;
            }
        }
        Ok(())
    }
}

impl World {
    fn validate_batch_lease(w: &crate::WorkerState) -> Result<(), String> {
        if let Some(job) = &w.cur_job
            && job.kind.is_batch_load()
            && job.task_id.is_some()
        {
            let members = &job.lease.batch_members;
            if job.equipment_mode.is_none()
                || members.is_empty()
                || members.len() != job.lease.tasks.len()
                || members.iter().zip(&job.lease.tasks).any(|(m, &t)| {
                    m.task_ref != Some(t)
                        || m.released
                        || m.available_in_chamber
                        || m.units == 0
                        || m.total_auto_ticks == 0
                        || m.total_auto_ticks != m.ticks_remaining
                })
                || !members
                    .iter()
                    .filter_map(|m| m.sample_id)
                    .eq(job.lease.samples.iter().copied())
            {
                return Err("invalid admitted batch members".into());
            }
        }
        Ok(())
    }
}
