pub(super) mod claim;
pub(super) mod grant;
pub(super) mod refresh;
pub(super) mod unload;

use super::World;
use crate::ids::{JobId, TaskId};
use crate::time::SimTick;

impl World {
    pub(in crate::world) fn arbitrate_work(&mut self, now: SimTick) -> Vec<(TaskId, JobId)> {
        let mut granted = self.grant_station_requests(now);
        self.dispatch_awaiting_unloads(now);
        let added = self.refresh_worker_requests(now);
        if added {
            granted.extend(self.grant_station_requests(now));
        }
        granted
    }
}
