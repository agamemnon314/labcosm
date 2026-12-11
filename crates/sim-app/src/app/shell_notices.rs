use super::SelectedTarget as Target;
use sim_core::{StationId, StorageCondition, WorldView};
use std::collections::{BTreeMap, VecDeque};

const MESSAGE_LIMIT: usize = 32;
const CHANGE_LIMIT: usize = 96;
pub(super) const EVENT_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Problem {
    Fault,
    Protection,
    Supply,
}
impl Problem {
    pub fn name(self) -> &'static str {
        match self {
            Self::Fault => "设备故障",
            Self::Protection => "房间保护中断",
            Self::Supply => "设备断供",
        }
    }
    pub fn priority(self) -> &'static str {
        match self {
            Self::Supply => "警告",
            _ => "严重",
        }
    }
}
pub(super) type AlertKey = (Problem, StationId);

#[derive(Clone, Debug)]
pub(super) struct Subject {
    pub generation: u64,
    pub target: Target,
    pub name: String,
}
impl Subject {
    pub fn new(generation: u64, target: Target, view: &WorldView) -> Self {
        let name = target.name(view).unwrap_or_else(|| "已离场对象".into());
        Self {
            generation,
            target,
            name,
        }
    }
    pub fn live(&self, generation: u64, view: &WorldView) -> bool {
        self.generation == generation && self.target.position(view, false).is_some()
    }
}
pub(super) struct Alert {
    pub subject: Subject,
    pub started: u64,
    pub changed: u64,
    pub detail: &'static str,
    pub acknowledged: bool,
}
#[derive(Clone)]
pub(super) struct Entry {
    pub kind: RecordType,
    pub tick: u64,
    pub text: String,
    pub subject: Option<Subject>,
    pub count: usize,
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum RecordTab {
    #[default]
    Alerts,
    History,
    Messages,
}
#[derive(Default, PartialEq, Eq, Clone, Copy)]
pub(super) enum RecordType {
    #[default]
    All,
    Physical,
    Alerts,
    Commands,
}
#[derive(Default)]
pub(super) struct Notices {
    pub generation: u64,
    pub active: BTreeMap<AlertKey, Alert>,
    pub changes: VecDeque<Entry>,
    pub messages: VecDeque<Entry>,
    pub cursor: usize,
    pub bound_tick: u64,
    pub brief: Option<(String, f64)>,
    pub tab: RecordTab,
    pub filter: RecordType,
    pub current_only: bool,
    pub recent_only: bool,
    pub history_requested: bool,
}
fn append(list: &mut VecDeque<Entry>, entry: Entry, max: usize) {
    if list.len() == max {
        list.pop_front();
    }
    list.push_back(entry);
}
impl Notices {
    pub fn bound(generation: u64, view: &WorldView) -> Self {
        let mut model = Self {
            generation,
            cursor: view.physical_events.len(),
            bound_tick: view.now_tick.0,
            ..Self::default()
        };
        model.conditions(view);
        model
    }
    pub fn update(&mut self, view: &WorldView, now: f64) {
        let events = &view.physical_events;
        let start = self.cursor.min(events.len());
        for event in &events[start..] {
            use sim_core::PhysicalEventKind as E;
            let tick = event.tick.0;
            match event.kind {
                E::EquipmentFault { station, .. } => self.see(
                    (Problem::Fault, station),
                    Target::Station(station),
                    "等待维修",
                    view,
                    tick,
                ),
                E::EquipmentServiced { station, .. } => {
                    self.end((Problem::Fault, station), view, tick)
                }
                E::SupplyChanged {
                    station,
                    available: true,
                } => self.end((Problem::Supply, station), view, tick),
                E::SupplyChanged {
                    station,
                    available: false,
                } => self.see(
                    (Problem::Supply, station),
                    Target::Station(station),
                    "现场供给已中断",
                    view,
                    tick,
                ),
                _ => {}
            }
            if matches!(
                event.kind,
                sim_core::PhysicalEventKind::EquipmentServiced { .. }
                    | sim_core::PhysicalEventKind::ProcessPhysicallyCompleted { .. }
                    | sim_core::PhysicalEventKind::BatchCompleted { .. }
            ) {
                let (text, subjects) = super::shell_event_text::event_text(event, view);
                let subject = subjects
                    .into_iter()
                    .next()
                    .map(|t| Subject::new(self.generation, t, view));
                self.message(RecordType::Physical, event.tick.0, text, subject, now);
            }
        }
        self.conditions(view);
        self.cursor = events.len();
    }
    fn conditions(&mut self, v: &WorldView) {
        let tick = v.now_tick.0;
        let mut live = std::collections::BTreeSet::new();
        for s in &v.stations {
            if s.service.fault {
                let key = (Problem::Fault, s.id);
                live.insert(key);
                self.see(
                    key,
                    Target::Station(s.id),
                    if s.service.job.is_some() {
                        "维修进行中"
                    } else {
                        "等待维修"
                    },
                    v,
                    tick,
                );
            }
            if s.supply_interrupted {
                let key = (Problem::Supply, s.id);
                live.insert(key);
                self.see(key, Target::Station(s.id), "现场供给已中断", v, tick);
            }
        }
        for r in &v.room_capabilities {
            if !r.supplied && r.reserve_left == 0 && r.effective == StorageCondition::Ambient {
                let key = (Problem::Protection, r.station);
                live.insert(key);
                self.see(
                    key,
                    Target::Room(r.room),
                    "保护机组不可用且无剩余储备",
                    v,
                    tick,
                );
            }
        }
        let ended: Vec<_> = self
            .active
            .keys()
            .filter(|k| !live.contains(k))
            .copied()
            .collect();
        for key in ended {
            self.end(key, v, tick);
        }
    }
    fn end(&mut self, key: AlertKey, v: &WorldView, tick: u64) {
        if let Some(a) = self.active.remove(&key) {
            let state = if a.subject.live(self.generation, v) {
                "已解除"
            } else {
                "对象已离场"
            };
            self.change(tick, &a.subject, key.0, state);
        }
    }
    fn see(
        &mut self,
        key: AlertKey,
        target: Target,
        detail: &'static str,
        v: &WorldView,
        tick: u64,
    ) {
        if let Some(a) = self.active.get_mut(&key) {
            if a.detail != detail {
                a.detail = detail;
                a.changed = tick;
                let subject = a.subject.clone();
                self.change(tick, &subject, key.0, detail);
            }
            return;
        }
        let subject = Subject::new(self.generation, target, v);
        self.change(tick, &subject, key.0, detail);
        self.active.insert(
            key,
            Alert {
                subject,
                started: tick,
                changed: tick,
                detail,
                acknowledged: false,
            },
        );
    }
    fn change(&mut self, tick: u64, subject: &Subject, problem: Problem, reason: &str) {
        let text = format!("{} · {} · {reason}", subject.name, problem.name());
        append(
            &mut self.changes,
            Entry {
                tick,
                text,
                kind: RecordType::Alerts,
                subject: Some(subject.clone()),
                count: 1,
            },
            CHANGE_LIMIT,
        );
    }
    pub fn message(
        &mut self,
        kind: RecordType,
        tick: u64,
        text: String,
        subject: Option<Subject>,
        now: f64,
    ) {
        self.brief = Some((text.clone(), now));
        if let Some(last) = self.messages.back_mut()
            && last.kind == kind
            && last.text == text
            && last.subject.as_ref().map(|s| &s.target) == subject.as_ref().map(|s| &s.target)
        {
            last.count = last.count.saturating_add(1);
            last.tick = tick;
            return;
        }
        append(
            &mut self.messages,
            Entry {
                tick,
                text,
                kind,
                subject,
                count: 1,
            },
            MESSAGE_LIMIT,
        );
    }
}
