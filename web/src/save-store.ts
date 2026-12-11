type Slot = { id: string; name: string; millis: number; tick: number };
type IndexEntry = { id: string; millis: number; slot: Slot; problem: null };
const DB = "labcosm-savegames-v1";

function connect(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DB, 1);
    let blocked = false;
    request.onupgradeneeded = () => {
      request.result.createObjectStore("slots");
      request.result.createObjectStore("index", {keyPath: "id"});
    };
    request.onblocked = () => { blocked = true; reject(new Error("存档数据库被其他页面占用，请关闭旧页面后重试")); };
    request.onerror = () => reject(request.error);
    request.onsuccess = () => {
      const db = request.result;
      db.onversionchange = () => db.close();
      if (blocked) db.close(); else resolve(db);
    };
  });
}

async function transaction(op: string, id: string, data: string): Promise<string> {
  const db = await connect();
  try {
    return await new Promise<string>((resolve, reject) => {
      const readOnly = op === "list" || op === "read";
      const tx = db.transaction(["slots", "index"], readOnly ? "readonly" : "readwrite");
      const slots = tx.objectStore("slots");
      const index = tx.objectStore("index");
      let answer = "";
      let error: Error | undefined;
      tx.onabort = () => reject(error || tx.error || new Error("存档事务已中断"));
      tx.oncomplete = () => resolve(answer);
      if (op === "list") {
        const req = index.getAll();
        req.onsuccess = () => { answer = JSON.stringify(req.result); };
      } else if (op === "read") {
        const req = slots.get(id);
        req.onsuccess = () => {
          if (typeof req.result === "string") answer = req.result;
          else { error = new Error("存档内容已丢失，请选择其他槽"); tx.abort(); }
        };
      } else if (op === "delete") {
        slots.delete(id);
        index.delete(id);
      } else {
        const slot = (JSON.parse(data) as { slot: Slot }).slot;
        const entry: IndexEntry = {id, millis: slot.millis, slot, problem: null};
        if (op === "create") {
          slots.add(data, id);
          index.add(entry);
        } else if (op === "overwrite") {
          const existing = slots.getKey(id);
          existing.onsuccess = () => {
            if (existing.result === undefined) {
              error = new Error("要覆盖的存档已不存在，请另存"); tx.abort();
            } else {
              slots.put(data, id);
              index.put(entry);
            }
          };
        } else { error = new Error("未知存档操作"); tx.abort(); }
      }
    });
  } finally { db.close(); }
}

function pickFile(): Promise<string | undefined> {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".labcosm,application/json";
    input.hidden = true;
    document.body.appendChild(input);
    input.oncancel = () => { input.remove(); resolve(undefined); };
    input.onchange = () => {
      const file = input.files?.[0];
      input.remove();
      if (file) file.text().then(resolve, reject); else resolve(undefined);
    };
    try { input.click(); } catch (err) { input.remove(); reject(err); }
  });
}

async function saveIo(op: string, id: string, data: string): Promise<string | undefined> {
  if (op === "import") return pickFile();
  if (op === "export") {
    const url = URL.createObjectURL(new Blob([data], {type: "application/json"}));
    const link = document.createElement("a");
    link.href = url; link.download = "Labcosm.labcosm"; link.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    return "";
  }
  try { return await transaction(op, id, data); }
  catch (err) {
    const reason = err instanceof Error ? err.message : String(err);
    throw new Error("浏览器存档操作失败，可导出运行存档。" + reason);
  }
}

const beforeUnload = (event: BeforeUnloadEvent) => {
  event.preventDefault();
  event.returnValue = "";
};
Object.assign(globalThis, {
  labcosmSaveIo: saveIo,
  labcosmDirty: (dirty: boolean) => {
    if (dirty) window.addEventListener("beforeunload", beforeUnload);
    else window.removeEventListener("beforeunload", beforeUnload);
  },
});
