# Stage S16 Specification: Cleanroom Gowning & Piecewise Fatigue / Rest-Zone Recovery ("人")

> **Status**: Active (`S16` in Route A queue `S13 -> UI2 -> S14 -> S15 -> S16`)\
> **Reference Anchor**: Local `RimWorld 1.7.5028 rev893` (see [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json))

---

## Step 1: Minimal Stage Question

- **Man / Cleanroom Gowning ("人 · 洁净更衣")**: How does a worker deterministically don higher cleanroom apparel (`LabCoat -> CleanSuitC -> SterileSuitB`) when entering stricter rooms (`CleanroomGradeC` / `CleanroomGradeB`) and degown back to `LabCoat` upon entering `RoomZoneKind::OfficeRest`, folding exact integer dwell ticks (`+2t` per upgrade tier, `+1t` degown) into `PawnPather.step_ticks_left` without premature job arrival or breaking `S1–S15` Golden digests?
- **Man / Fatigue & Rest-Zone Hysteresis ("人 · 疲劳与休整滞回")**: How does opt-in `WorkerErgonomics` integrate piecewise integer fatigue per tick (work vs walk + suit heat penalty vs idle vs `OfficeRest` recovery), latch non-preemptive rest recovery at `>= rest_threshold_permille` until `<= resume_threshold_permille`, route idle resting workers to the nearest `OfficeRest` lounge, block new claims cleanly with `TaskBlockReason::WorkerFatigued`, and keep emergency Layer 0 cancellation unloads deadlock-free?

---

## Step 2: Reference Research (`RimWorld 1.7.5028 rev893`)

Audited files locked in `research/rimworld-1.7.5028.lock.json` (`50` method claims verified via `verify-rimworld-1.7-local.py`):
- `RimWorld/Need_Rest.cs` (`RimWorld.Need_Rest.NeedInterval:100-158`, SHA-256 `aeb60ad372cd...`): piecewise integrates rest level downward by `RestFallPerTick * RestFallRateFactor` while active and upward by rest rate multiplier while resting.
- `RimWorld/JobGiver_GetRest.cs` (`RimWorld.JobGiver_GetRest.TryGiveJob:96-130`, SHA-256 `7ea0555ec9ae...`): triggers rest-seeking when below `minCategory` until recovering past `maxLevelPercentage` hysteresis threshold, dispatching to reachable rest spots.
- `RimWorld/JobDriver_Wear.cs` (`RimWorld.JobDriver_Wear.MakeNewToils:69-108`, SHA-256 `f771e71a69fd...`): spends a deterministic `ToilCompleteMode.Delay` dwell before completing apparel equip/unequip.
- `RimWorld/Pawn_ApparelTracker.cs` (`RimWorld.Pawn_ApparelTracker.Wear:432-485`, SHA-256 `66d02ccaa5b9...`): replaces incompatible worn apparel tiers and stores active worn garment state on the pawn.

---

## Step 3: Independent Design & Architecture Impact

### Minimal Structural Invariants
1. **Opt-In Zero-Regression Ergonomics (`WorkerDef.ergonomics: Option<WorkerErgonomics>`)**:
   - All prior `S1–S15` presets keep `ergonomics: None`, `gown: CleanroomGown::LabCoat`, `fatigue_permille: 0`, `recovering_fatigue: false`, and `#[serde(default, skip_serializing_if = ...)]`, preserving 100% Golden trajectory digest invariance (`88/88`).
2. **Gowning Transitions & Unified Pather Dwell**:
   - `CleanroomGown` rank: `LabCoat (0) < CleanSuitC (1) < SterileSuitB (2)`.
   - `RoomZoneKind::required_gown()`: `CleanroomGradeB -> SterileSuitB`, `CleanroomGradeC -> CleanSuitC`, all others -> `LabCoat`.
   - Entering a room with `required_gown().rank() > w.gown.rank()` upgrades and adds `2 * (to_rank - from_rank)` dwell ticks (`+2t` per tier, `+4t` `LabCoat -> SterileSuitB`).
   - Entering `RoomZoneKind::OfficeRest` with `w.gown.rank() > 0` degowns to `LabCoat` and adds `+1t` dwell.
   - Moving through `ColdStorage4C` or lower-grade cleanrooms preserves the higher gown (`+0t`).
   - Combined step dwell in `PawnPather.step_ticks_left = (nav.cost_at(cell) + extra_gowning) - 1`; `WorldView` separates `airlock_ticks_left = step_ticks_left - gowning_ticks_left`.
3. **Non-Preemptive Hysteresis & Layer 0 Safety**:
   - Fatigue updates in `World::step_worker_ergonomics_tick` after `step_worker_tick` and before `arbitrate_work`.
   - Active `cur_job` is never mid-job preempted by fatigue; `recovering_fatigue` latches `true` only once `cur_job.is_none()` and `fatigue_permille >= rest_threshold_permille`, clearing stale `WaitQueue` entries and pathing to nearest open `OfficeRest` cell.
   - While `recovering_fatigue == true`, `is_available_for_work(now)` returns `false` across all normal dispatch/preempt/command gates (`RejectReason::WorkerFatigued` / `TaskBlockReason::WorkerFatigued`), whereas Layer 0 `dispatch_cancelling_unloads` (`require_on_duty_at: None`) still unloads cancelled station outputs so stations never deadlock.
   - Recovery in `OfficeRest` (or off-shift) applies `rest_room_recovery_per_tick_permille` until `fatigue_permille <= resume_threshold_permille`, flipping `recovering_fatigue = false` and immediately triggering `arbitrate_work(now)`.

### Architecture Impact Table
| Field / Concept | Single Writer (`R2`) | Layer / Boundary (`R1 / R3 / R4`) | Line Budget Check |
| --- | --- | --- | --- |
| `CleanroomGown`, `FatigueStage`, `RoomZoneKind::required_gown` | Immutable `catalog/{personnel,environment}.rs` | `catalog/` pure semantic enums, zero UI deps | `personnel.rs <= 90`, `environment.rs <= 110` |
| `WorkerState.{ergonomics, gown, gowning_ticks_left, fatigue_permille, recovering_fatigue}` | `crates/sim-core/src/worker.rs` (`RE_WORKER_ERGO_WRITE`) | World orchestrates via `world/ergo_exec.rs`; `WorldView` projects read-only | `worker.rs <= 270`, `ergo_exec.rs <= 240` |
| Gowning / fatigue diegetic art & HUD | `crates/sim-app` (`art/pawn_ergo.rs`, `hud/{colonist_bar,inspect_pane,drawer_tasks,presets}.rs`) | Read-only `WorldView` (`skip_serializing_if` preserves `S1–S15`) | All files `<= 600` lines, all fns `<= 100` lines |

---

## Step 4: Hand-Calculated Expected Timelines & Counterexamples

1. **Gowning Dwell**:
   - Entering `CleanroomGradeB` through a `3t` `Airlock` while wearing `LabCoat` sets `step_ticks_left = (3 + 4) - 1 = 6` (`gowning_ticks_left = 4`), then decrements cleanly on subsequent ticks before `arrived == true`.
   - Entering `OfficeRest` through a `1t` `StandardDoor` while wearing `SterileSuitB` sets `step_ticks_left = (1 + 1) - 1 = 1` (`gowning_ticks_left = 1`).
2. **Hysteresis Loop (`initial=520`, `work=26`, `suit_bonus=10`, `rest_thresh=750`, `resume_thresh=200`, `rest_rec=55`)**:
   - Operating inside `CleanroomGradeB` (`SterileSuitB`) accumulates `+36‰/t`, crossing `>= 750‰` during Order 1's sterile job, finishing safely without dropping samples, walking into `OfficeRest` (degowning `-1t`), recovering `-55‰/t` down to `<= 200‰`, then returning to `CleanroomGradeB` (`+4t` gowning) for remaining orders.
3. **Rejected Counterexamples**:
   - `idle_recovery_per_tick_permille == 0`, `rest_room_recovery < idle_recovery`, `resume_threshold >= rest_threshold`, or `rest_threshold > 1000` -> `ScenarioError::InvalidWorkerErgonomics`.
   - Snapshot tampering (`fatigue_permille = 1200` or `gown != LabCoat` when `ergonomics == None`) -> rejected by `World::from_snapshot`.

---

## Step 5: Verification Bounds

- Enforce `check-architecture.py --enforce` (`0` violations across `R1–R4`, including `RE_WORKER_ERGO_WRITE`), `verify-rimworld-1.7-local.py` (`50` method claims), `cargo fmt`, native & `wasm32` `cargo clippy -- -D warnings`, `s16_gowning_and_fatigue` (`5/5`), `golden_behavior` (`23×4 = 92` runs with `diffs=0` on all `88` prior runs), `WasmWorld::default_s16` parity (`9/9` web tests), and `s16_native_exe.png` visual verification.
