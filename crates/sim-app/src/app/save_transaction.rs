use super::{
    save::{Revision, Slot},
    save_io::{self, Entry, Mailbox, Reply, Request},
    *,
};

pub(super) enum Operation {
    List,
    Read(String),
    Import,
    Write {
        slot: Slot,
        point: Revision,
        leave: bool,
    },
    Export,
    Delete(String),
}
impl Operation {
    pub fn cancellable(&self) -> bool {
        matches!(self, Self::List | Self::Read(_) | Self::Import)
    }
}
pub(super) struct Pending {
    ticket: u64,
    generation: u64,
    pub op: Operation,
}
#[derive(Clone)]
pub(super) enum Choice {
    Overwrite(Slot),
    Delete(String, String),
}

#[derive(Default)]
pub(super) struct Saves {
    mail: Mailbox,
    counter: u64,
    pub pending: Option<Pending>,
    pub rows: Vec<Entry>,
    pub initialized: bool,
    pub name: String,
    pub path: String,
    pub notice: String,
    pub choice: Option<Choice>,
    pub previous: Option<Page>,
    pub before_confirm: Option<Page>,
    pub writing: bool,
    #[cfg(target_arch = "wasm32")]
    pub dirty: bool,
}
impl Saves {
    pub(super) fn begin(&mut self, generation: u64, op: Operation) -> Result<u64, String> {
        if self.pending.is_some() {
            return Err("正在完成上一项存档操作，请稍候".into());
        }
        self.counter += 1;
        self.pending = Some(Pending {
            ticket: self.counter,
            generation,
            op,
        });
        Ok(self.counter)
    }
    fn take(&mut self, ticket: u64, generation: u64) -> Option<Operation> {
        if self.pending.as_ref()?.ticket != ticket {
            return None;
        }
        let finished = self.pending.take()?;
        (finished.generation == generation).then_some(finished.op)
    }
    pub fn cancel_read(&mut self) -> bool {
        if self.pending.as_ref().is_some_and(|p| p.op.cancellable()) {
            self.pending = None;
            return true;
        }
        false
    }
    fn sort(&mut self) {
        self.rows
            .sort_by(|a, b| (b.millis, &b.id).cmp(&(a.millis, &a.id)));
    }
}

impl PdLabApp {
    pub(super) fn io(&mut self, op: Operation, req: Request, ctx: &egui::Context) {
        match self.saves.begin(self.generation, op) {
            Ok(ticket) => {
                self.error = None;
                self.saves.notice.clear();
                self.saves.mail.submit(ticket, req, ctx);
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub(super) fn refresh_slots(&mut self, ctx: &egui::Context) {
        self.saves.initialized = true;
        self.io(Operation::List, Request::List, ctx);
    }
    pub(super) fn poll_saves(&mut self, ctx: &egui::Context, now: f64) {
        while let Ok(reply) = self.saves.mail.receiver.try_recv() {
            self.finish_save(reply, ctx, now);
        }
        if self.page == Page::Main && !self.saves.initialized {
            self.refresh_slots(ctx);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let dirty = self.active.as_ref().is_some_and(Session::is_dirty);
            if self.saves.dirty != dirty {
                self.saves.dirty = dirty;
                save_web::set_dirty(dirty);
            }
        }
    }
    pub(super) fn finish_save(&mut self, reply: Reply, ctx: &egui::Context, now: f64) {
        let Some(op) = self.saves.take(reply.ticket, self.generation) else {
            return;
        };
        let result = reply.result.and_then(|data| {
            let Some(data) = data else {
                self.saves.notice = "已取消文件选择".into();
                return Ok(());
            };
            match op {
                Operation::List => {
                    self.saves.rows = serde_json::from_str(&data)
                        .map_err(|e| format!("无法读取存档列表：{e}"))?;
                    self.saves.sort();
                }
                Operation::Read(_) | Operation::Import => {
                    let id = if let Operation::Read(ref id) = op {
                        Some(id.as_str())
                    } else {
                        None
                    };
                    let candidate = Session::from_save(&data, id, now)?;
                    if let Some(expected) =
                        id.and_then(|id| self.saves.rows.iter().find(|r| r.id == id))
                        && expected.slot.as_ref() != candidate.save.slot.as_ref()
                    {
                        return Err("存档列表与内容不符，请刷新列表再载入".into());
                    }
                    self.stage_candidate(Ok(candidate), false);
                }
                Operation::Write { slot, point, leave } => {
                    self.detach_candidate_slot(&slot.id);
                    self.saves.rows.retain(|e| e.id != slot.id);
                    self.saves.rows.push(Entry {
                        id: slot.id.clone(),
                        millis: slot.millis,
                        slot: Some(slot.clone()),
                        problem: None,
                    });
                    self.saves.sort();
                    let Some(s) = &mut self.active else {
                        return Ok(());
                    };
                    s.save.written = Some(point);
                    self.saves.notice = format!("已保存“{}” · 第 {} 拍", slot.name, slot.tick);
                    s.save.slot = Some(slot);
                    if s.is_dirty() {
                        self.saves.notice.push_str("；现场仍有新的未保存进展");
                    }
                    s.interaction.feedback = self.saves.notice.clone();
                    if leave && !s.is_dirty() {
                        self.discard(ctx);
                    }
                }
                Operation::Delete(id) => {
                    self.saves.rows.retain(|e| e.id != id);
                    self.detach_candidate_slot(&id);
                    if let Some(s) = &mut self.active {
                        s.detach_slot(&id);
                    }
                    self.saves.notice = "已删除存档".into();
                }
                Operation::Export => self.saves.notice = "已发起运行存档文件导出".into(),
            }
            Ok(())
        });
        if let Err(e) = result {
            self.error = Some(e);
            if self.page == Page::World {
                self.page = Page::Menu;
            }
        }
        ctx.request_repaint();
    }

    fn detach_candidate_slot(&mut self, id: &str) {
        if let Some(Destination::Install { candidate, .. }) = &mut self.pending {
            candidate.detach_slot(id);
        }
    }

    pub(super) fn capture_save(
        &mut self,
        existing: Option<Slot>,
        export: bool,
        ctx: &egui::Context,
    ) {
        let Some(s) = self.active.as_ref() else {
            return;
        };
        if self.saves.pending.is_some() {
            self.error = Some("正在完成存档操作，请稍候".into());
            return;
        }
        let overwrite = existing.is_some();
        let mut slot = existing.unwrap_or_else(|| Slot {
            id: save_io::new_id(self.saves.counter + 1),
            name: self.saves.name.trim().into(),
            millis: 0,
            tick: 0,
        });
        if export && slot.name.is_empty() {
            slot.name = s.name.clone();
        }
        slot.tick = s.world.now_tick().0;
        slot.millis = save_io::millis();
        let json = match s.capture(slot.clone()) {
            Ok(json) => json,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        if export {
            self.io(
                Operation::Export,
                Request::Export {
                    path: self.saves.path.clone(),
                    json,
                },
                ctx,
            );
        } else {
            let point = s.revision();
            let leave = self.saves.previous == Some(Page::Confirm) && self.pending.is_some();
            self.io(
                Operation::Write {
                    slot: slot.clone(),
                    point,
                    leave,
                },
                Request::Write {
                    id: slot.id,
                    json,
                    overwrite,
                },
                ctx,
            );
            if !leave && self.saves.previous == Some(Page::World) {
                self.page = Page::World;
            }
        }
    }
}
