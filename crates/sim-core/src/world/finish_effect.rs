use super::World;
use crate::job::FinishEffect;
use crate::{SimTick, StationId};

impl World {
    pub(super) fn apply_products(
        &mut self,
        products: &crate::material::DeclaredYield,
        now: SimTick,
    ) {
        for item in products.amounts.iter().filter(|p| p.amount != 0) {
            let ledger = self
                .reagents
                .get_mut(&item.reagent_id)
                .expect("admitted product");
            ledger
                .try_produce(item.amount)
                .expect("validated product ledger");
            self.logs.record(
                now,
                "reagent_produced",
                format!(
                    "{}产出 +{} 份 {}（{}，现库存 {}）",
                    products.receipt, item.amount, ledger.name, item.reagent_id, ledger.in_stock
                ),
            );
        }
    }

    pub(super) fn finish_worker_effect(&mut self, w: usize, now: SimTick) {
        let job = self.workers[w].cur_job.as_mut().expect("finishing worker");
        let station = job.target_station;
        let FinishEffect {
            products,
            room,
            cycle,
        } = std::mem::take(&mut job.finish);
        self.apply_products(&products, now);
        if let Some(r) = room {
            self.sanitize_with_receipt(r, &products.receipt, now);
        }
        if let Some((role, family)) = cycle
            && let Some(i) = station.and_then(|s: StationId| self.station_idx(s))
        {
            self.record_physical_cycle(i, role, family, now);
        }
    }
}
