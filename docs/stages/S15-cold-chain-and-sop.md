# Stage S15 Specification: Cold-Chain Sensitivity ("料") & Reusable `SopDef` / `BatchOrderDef` ("法")

> **Status**: Active (`S15` in Route A queue `S13 -> UI2 -> S14 -> S15 -> S16`)\
> **Reference Anchor**: Local `RimWorld 1.7.5028 rev893` (see [rimworld-1.7.5028.lock.json](../../research/rimworld-1.7.5028.lock.json))

---

## Step 1: Minimal Stage Question

- **Material ("料")**: How does cold-sensitive biological material (`StorageCondition::Cold4C` / `FrozenMinus80` with `max_ambient_exposure_ticks`) accumulate deterministic integer thermal exposure outside temperature-controlled storage/rooms/chambers without altering any non-thermal `S1–S14` trajectory, and how does irreversible compromise (`thermally_compromised`) block new claims while still allowing safe output unload and cancellation return?
- **Method ("法")**: How do reusable process templates (`SopDef` targeting `EquipmentArchetype`, explicit station pools, or unbound steps) cleanly separate **Blueprint + SOP Catalog + Batch Orders** (`ScenarioDef.sops` + `batch_orders`, plus runtime `Command::SubmitBatchOrder`), lowering identically into composite `TaskGraph` subgraphs?

---

## Step 2: Reference Research (`RimWorld 1.7.5028 rev893`)

Audited files locked in `research/rimworld-1.7.5028.lock.json` (`46` method claims verified via `verify-rimworld-1.7-local.py`):
- `RimWorld/CompRottable.cs` (`CompRottable.TickInterval:94-128`, `ShouldTakeRotDamage:130-137`, SHA-256 `a57a1c7d7adc...`): ticks `RotProgress` scaled by ambient temperature and shields items enclosed inside protective building holders.
- `Verse/GenTemperature.cs` (`GenTemperature.RotRateAtTemperature:459-470`, SHA-256 `5475258e7da5...`): returns `0` below safe temperature threshold and positive deterioration rate above it.
- `RimWorld/SpecialThingFilterWorker_Fresh.cs` (`SpecialThingFilterWorker_Fresh.Matches:7-19`, SHA-256 `602af1ded76b...`): rejects spoiled ingredients (`Stage != RotStage.Fresh`) from new recipe claims while leaving disposal/hauling unblocked.
- `RimWorld/BillUtility.cs` (`BillUtility.MakeNewBill:36-55`, SHA-256 `da291bfa920f...`) & `Verse/RecipeDef.cs` (`AvailableOnNow:398-401`, SHA-256 `fa34a8661c78...`): instantiates parameterized runtime work orders (`Bill`) from static reusable `RecipeDef` templates.

---

## Step 3: Independent Design & Architecture Impact

### Minimal Structural Invariants
1. **Temperature Regime Dominance (`StorageCondition::thermal_rank`)**: `Ambient (0) < Cold4C (1) < FrozenMinus80 (2)`.
   - Inside `SampleLocation::InsideStation`: **protected (`+0` exposure/tick)** (chamber shield).
   - At `StorageSlot`: effective condition is `slot.storage_condition.stricter(room_ambient_cond)`.
   - `CarriedBy` or `StationOutput`: effective condition is `room_ambient_cond` at the worker's or station's cell (`RoomZoneKind::ColdStorage4C => Cold4C`, otherwise `Ambient`).
   - Exposed (`+1` tick/tick) strictly when `!sample.storage_condition.is_satisfied_by(effective_condition)`.
2. **Monotonic Cold-Chain Failure**: Once `ambient_exposure_ticks >= max_ambient_exposure_ticks`, `Inventory::tick_sample_exposure` sets `thermally_compromised = true` irreversibly (Single Writer `RE_THERMAL_EXPOSURE_WRITE` in `crates/sim-core/src/material/inventory.rs`).
   - Blocks new `resolve_sample_pickup` claims with `TaskBlockReason::SampleThermallyCompromised`.
   - Never blocks routine `AwaitingUnload` or cancellation `SafeUnload*` jobs so stations never deadlock holding spoiled samples.
3. **Deterministic SOP Instantiation (`SopDef` -> `TaskGraphDef`)**:
   - `SopFacilityTarget::Archetype` resolves deterministically across scenario stations sorted by `StationId` (`1` -> `Station`, `>1` -> `CandidateStations`).
   - `BatchOrderDef` generates a composite `TaskNodeDef::Composite` root plus indexed child `TaskNodeDef::Atomic` nodes (`priority + order.priority_offset`), reusing 100% of GPR/STN/batch/coop scheduling without duplicating execution state.

### Architecture Impact Table
| Field / Concept | Single Writer (`R2`) | Layer / Boundary (`R1 / R3 / R4`) | Line Budget Check |
| --- | --- | --- | --- |
| `SampleState.{ambient_exposure_ticks, thermally_compromised}` | `crates/sim-core/src/material/inventory.rs` (`tick_sample_exposure`) | Enforced by `RE_THERMAL_EXPOSURE_WRITE`; projected read-only on `SampleView` | `inventory.rs <= 300`, `material/mod.rs <= 200` |
| `SopDef` / `BatchOrderDef` / `BatchOrderRecord` | `crates/sim-core/src/task/sop.rs` & `world/sop_thermal_exec.rs` | `task/sop.rs` validates & lowers pure data (`no crate::world`, `R3`); `world` owns runtime `Command::SubmitBatchOrder` | `task/sop.rs <= 330`, `world/sop_thermal_exec.rs <= 220` |
| Cold-chain visual badges & SOP HUD | `crates/sim-app` (`art/containers.rs`, `art/stations/common.rs`, `hud/drawer_*`) | Read-only `WorldView` + `Command::SubmitBatchOrder` | All modified files `<= 600` lines & fns `<= 100` lines |

---

## Step 4: Hand-Calculated Expected Timelines & Counterexamples

1. **Cold Room Carry (`Cold4C` vs `FrozenMinus80`)**:
   - In `RM1` (`ColdStorage4C`, `4°C`): carrying a `Cold4C` sample inside `RM1` incurs `+0/tick`, whereas carrying a `FrozenMinus80` cryo-vial through `RM1` (`4°C < -80°C`) or through ambient cleanrooms/airlocks incurs `+1/tick`; once loaded `InsideStation`, exposure freezes at `+0/tick`.
2. **Threshold Compromise & Non-Deadlock Unload**:
   - If `max_ambient_exposure_ticks = Some(3)` and a `FrozenMinus80` sample waits 3 ticks at ambient `StationOutput`, `thermally_compromised` flips `true`, `S1` output unload STILL completes back to `home_slot` to free `S1`, and any subsequent sample claim reports `TaskBlockReason::SampleThermallyCompromised`.
3. **Rejected Counterexamples**:
   - `max_ambient_exposure_ticks: Some(0)` or setting `max_ambient_exposure_ticks` on `StorageCondition::Ambient` -> rejected (`ScenarioError::InvalidAmbientExposure`).
   - `SopDef` referencing an `EquipmentArchetype` absent from the facility blueprint, wrong `order.samples.len() != sop.sample_slots`, or duplicate `BatchOrderId` -> rejected cleanly without mutating world state.

---

## Step 5: Verification Bounds

- Verify `check-architecture.py --enforce` (`0` violations across `R1–R4`), `verify-rimworld-1.7-local.py` (`46` method claims), `cargo fmt`, native & `wasm32` `cargo clippy -- -D warnings`, `s15_cold_chain_and_sop` (5 integration tests), `golden_behavior` (`22×4 = 88` runs with `diffs=0` on all `84` prior runs), `sim-cli` vs `sim-wasm` web parity (`WasmWorld::default_s15`), and `s15_native_exe.png` smoke render.
