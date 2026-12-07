//! Worker-local thought and the optional colony-wide matching adapter.
use super::work_selection::ClaimOutcome;
use super::*;
use crate::dispatch::{GreedyDispatchPolicy, ScoredWorkProposal, WorkerTurnOrder};

#[derive(Clone)]
struct WorkerDecision {
    option: ThinkOption,
    work: Option<ScoredWorkProposal>,
}

impl World {
    pub(super) fn think_context(&self, id: &WorkerId, now: SimTime) -> Option<ThinkContext> {
        let worker = self.workers.get(id)?;
        let projected = self.project_worker_needs(id, now);
        let (attendance, assignment, food, rest, joy, bladder) =
            if let (Some(colony), Some(day)) = (projected, &self.scenario.day_cycle) {
                let (_, hour, _, _, _) = calendar_at(now, day);
                (
                    colony.attendance,
                    colony.schedule[hour as usize],
                    colony.food(day.ms_per_game_hour),
                    colony.rest(day.ms_per_game_hour),
                    colony.joy(day.ms_per_game_hour),
                    colony.bladder(day.ms_per_game_hour),
                )
            } else {
                (
                    AttendanceState::OnDuty,
                    TimeAssignment::Work,
                    1000,
                    1000,
                    1000,
                    1000,
                )
            };
        Some(ThinkContext {
            attendance,
            time_assignment: assignment,
            active: worker.active,
            food,
            rest,
            joy,
            bladder,
            tuning: self.scenario.decision_tuning.clone(),
            return_requested: self
                .return_to_work_until
                .get(id)
                .is_some_and(|until| *until > now),
        })
    }

    fn personal_choice(
        &self,
        id: &WorkerId,
        context: &ThinkContext,
        giver: JobGiverKind,
    ) -> Option<ThinkOption> {
        if self.scenario.day_cycle.is_none() || context.priority(giver) == 0 {
            return None;
        }
        let activity = match context.option(giver) {
            ThinkOption::PunchIn => PersonalActivityKind::PunchIn,
            ThinkOption::PunchOut => PersonalActivityKind::PunchOut,
            ThinkOption::Personal(activity) => activity,
            ThinkOption::LabWork => return None,
        };
        if self.can_start_personal_option(id, activity) {
            return Some(context.option(giver));
        }
        // Recreation has a genuine alternative target. A missing/full lounge
        // does not make an outdoor stroll require a nonexistent chair.
        if giver == JobGiverKind::Recreation
            && self.can_start_personal_option(id, PersonalActivityKind::SlackWander)
        {
            return Some(ThinkOption::Personal(PersonalActivityKind::SlackWander));
        }
        None
    }

    /// Physical eligibility plus the same thought precedence used by all modes.
    /// A need without an executable job falls through; it is never an invisible
    /// mode-specific veto which can strand a worker indefinitely.
    pub(super) fn worker_ready_for_work(&self, id: &WorkerId, now: SimTime) -> bool {
        let Some(worker) = self.workers.get(id) else {
            return false;
        };
        if !worker.active
            || worker.assignment_id.is_some()
            || self.reservations.worker_tokens.contains_key(id)
        {
            return false;
        }
        let Some(context) = self.think_context(id, now) else {
            return false;
        };
        let selected = ThinkNode::pawn_root().try_issue(
            &context,
            &mut |giver| {
                if giver == JobGiverKind::Work {
                    (context.priority(giver) > 0).then_some(ThinkOption::LabWork)
                } else {
                    self.personal_choice(id, &context, giver)
                }
            },
            &mut Vec::new(),
        );
        selected == Some(ThinkOption::LabWork)
    }

    fn decide_worker(
        &self,
        id: &WorkerId,
        now: SimTime,
        boost: bool,
    ) -> (Option<WorkerDecision>, DecisionTrace) {
        let mut trace = DecisionTrace {
            checks: Vec::new(),
            selected: None,
            work_giver: None,
        };
        let Some(worker) = self.workers.get(id) else {
            return (None, trace);
        };
        if worker.assignment_id.is_some() || self.reservations.worker_tokens.contains_key(id) {
            return (None, trace);
        }
        let Some(context) = self.think_context(id, now) else {
            return (None, trace);
        };
        let mut giver_name = None;
        let result = ThinkNode::pawn_root().try_issue(
            &context,
            &mut |giver| {
                if context.priority(giver) == 0 {
                    return None;
                }
                if giver != JobGiverKind::Work {
                    return self
                        .personal_choice(id, &context, giver)
                        .map(|option| WorkerDecision { option, work: None });
                }
                let mode = self.effective_work_selection_mode(id);
                if mode == WorkSelectionMode::Managed && self.pending_directive(id).is_none() {
                    return None;
                }
                let (proposal, name) =
                    if mode == WorkSelectionMode::Greedy && self.pending_directive(id).is_none() {
                        let candidates = self.ready_work_candidates();
                        let proposals = self.scored_proposals(
                            std::slice::from_ref(id),
                            &candidates,
                            boost,
                            &mut BTreeMap::new(),
                        );
                        (
                            proposals.into_iter().min_by_key(|p| p.key.clone())?,
                            "central_match_proposal".into(),
                        )
                    } else {
                        self.work_for_worker(id, boost, &mut BTreeMap::new())?
                    };
                giver_name = Some(name);
                Some(WorkerDecision {
                    option: ThinkOption::LabWork,
                    work: Some(proposal),
                })
            },
            &mut trace.checks,
        );
        trace.selected = result.as_ref().map(|r| r.option);
        trace.work_giver = giver_name;
        (result, trace)
    }

    pub fn explain_worker_decision(&self, id: &WorkerId) -> DecisionTrace {
        self.decide_worker(id, self.now_ms, self.cleaning_boost_active())
            .1
    }

    fn cleaning_boost_active(&self) -> bool {
        let rule = &self.standing_policies.dirty_cleaning_boost;
        rule.enabled
            && self
                .stations
                .values()
                .filter(|s| matches!(s.cleanliness, StationCleanliness::Dirty { .. }))
                .count()
                >= rule.trigger_dirty_count as usize
    }

    fn start_decision(
        &mut self,
        id: &WorkerId,
        decision: WorkerDecision,
        now: SimTime,
        source: &str,
    ) -> Result<bool, SimError> {
        if let Some(work) = decision.work {
            return Ok(matches!(
                self.claim_and_start(work.proposal, now, source)?,
                ClaimOutcome::Claimed(_)
            ));
        }
        let activity = match decision.option {
            ThinkOption::PunchIn => PersonalActivityKind::PunchIn,
            ThinkOption::PunchOut => PersonalActivityKind::PunchOut,
            ThinkOption::Personal(activity) => activity,
            ThinkOption::LabWork => return Ok(false),
        };
        self.try_start_personal_option(id, activity, now, source)
    }

    /// The constant branch checks urgent needs and shift changes for current
    /// jobs. Unsafe laboratory commitments defer interruption to a safe boundary.
    fn reconsider_current_jobs(&mut self, now: SimTime) -> Result<(), SimError> {
        let ids: Vec<_> = self
            .workers
            .values()
            .filter(|w| w.assignment_id.is_some())
            .map(|w| w.id.clone())
            .collect();
        for id in ids {
            if let Some(reason) = self.pending_job_interruptions.get(&id).copied() {
                if self.try_interrupt_job(&id, reason, now)? != InterruptOutcome::Deferred {
                    self.pending_job_interruptions.remove(&id);
                }
                continue;
            }
            let Some(context) = self.think_context(&id, now) else {
                continue;
            };
            let option = ThinkNode::pawn_root().try_issue(
                &context,
                &mut |giver| {
                    if context.priority(giver) < 9_400 {
                        return None;
                    }
                    self.personal_choice(&id, &context, giver)
                },
                &mut Vec::new(),
            );
            let Some(option) = option else {
                continue;
            };
            let desired = match option {
                ThinkOption::PunchOut => PersonalActivityKind::PunchOut,
                ThinkOption::PunchIn => PersonalActivityKind::PunchIn,
                ThinkOption::Personal(kind) => kind,
                ThinkOption::LabWork => continue,
            };
            let same_job = self.workers[&id].assignment_id.and_then(|a| self.assignments.get(&a))
                .is_some_and(|a| matches!(a.kind, WorkRequestKind::Personal { activity, .. } if activity == desired));
            if !same_job {
                self.try_interrupt_job(&id, JobCondition::InterruptOptional, now)?;
            }
        }
        Ok(())
    }

    pub(super) fn dispatch_phase(&mut self, now: SimTime, source: &str) -> Result<(), SimError> {
        self.flush_all_colony_needs(now);
        self.prune_work_intents(now);
        let boost = self.evaluate_standing_policies(now, source)?;
        self.reconsider_current_jobs(now)?;

        let ids: Vec<_> = self
            .workers
            .keys()
            .filter(|id| {
                self.effective_work_selection_mode(id) != WorkSelectionMode::Greedy
                    || self.pending_directive(id).is_some()
            })
            .cloned()
            .collect();
        for id in WorkerTurnOrder::worker_order(&ids, self.autonomy_cursor.as_ref()) {
            if let Some(decision) = self.decide_worker(&id, now, boost).0 {
                let lab = decision.work.is_some();
                if self.start_decision(&id, decision, now, source)? && lab {
                    self.autonomy_cursor = Some(id);
                }
            }
        }
        // The optional central policy sees only proposals which each pawn's
        // local tree permits. It cannot bypass needs, attendance, or job claims.
        loop {
            let ids: Vec<_> = self
                .workers
                .keys()
                .filter(|id| {
                    self.effective_work_selection_mode(id) == WorkSelectionMode::Greedy
                        && self.pending_directive(id).is_none()
                })
                .cloned()
                .collect();
            let mut proposals = Vec::new();
            for id in ids {
                if let Some(decision) = self.decide_worker(&id, now, boost).0 {
                    if let Some(work) = decision.work {
                        proposals.push(work);
                    } else {
                        self.start_decision(&id, decision, now, source)?;
                    }
                }
            }
            let Some(proposal) = GreedyDispatchPolicy::select(&proposals) else {
                break;
            };
            if !matches!(
                self.claim_and_start(proposal, now, source)?,
                ClaimOutcome::Claimed(_)
            ) {
                break;
            }
        }
        self.prune_work_intents(now);
        self.refresh_waiting_since(now);
        Ok(())
    }
}
