use super::super::World;
use crate::TaskStatus;
use crate::material::DeclaredYield;

impl World {
    pub(super) fn validate_finish_effects(&self) -> Result<(), String> {
        let check = |p: &DeclaredYield| {
            if p.amounts
                .iter()
                .any(|x| !self.reagents.contains_key(&x.reagent_id))
            {
                Err("unknown reagent in admitted finish effects".to_owned())
            } else {
                Ok(())
            }
        };
        for job in self.workers.iter().filter_map(|w| w.cur_job.as_ref()) {
            check(&job.finish.products)?;
            if job
                .finish
                .room
                .is_some_and(|r| self.environment.room_by_id(r).is_none())
            {
                return Err("unknown room in admitted finish effects".into());
            }
            for member in &job.lease.batch_members {
                check(&member.products)?;
            }
        }
        for station in &self.stations {
            if let Some(run) = &station.autonomous_process {
                check(&run.products)?;
            }
            if let Some(batch) = &station.active_batch {
                for member in &batch.members {
                    check(&member.products)?;
                }
            }
        }
        let Some(wf) = self.wf() else {
            return Ok(());
        };
        for run in &wf.unattended_unbound {
            check(&run.products)?;
        }
        for (task, receipt) in &wf.work_receipts {
            if receipt.task_id != Some(*task)
                || receipt.start_tick > receipt.completed_tick
                || receipt.completed_tick > self.now_tick()
                || self.worker_idx(receipt.worker_id).is_none()
                || !matches!(wf.tasks.find_node(*task).and_then(|n| n.atomic_status()),
                    Some(TaskStatus::HoldingForEndGate{station_id,worker_id:None,job_id:None,since_tick,..})
                    if *station_id == receipt.station_id && *since_tick == receipt.completed_tick)
            {
                return Err("invalid detached work confirmation receipt".into());
            }
        }
        Ok(())
    }
}
