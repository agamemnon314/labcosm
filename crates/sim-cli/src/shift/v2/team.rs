//! JSON-lines transport. Only the trusted caller receives the sealed final trace.
use super::*;
use std::io::{self, Write};
fn send(data: &Value) -> Result<(), String> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{data}")
        .and_then(|_| stdout.flush())
        .map_err(|e| e.to_string())
}
pub(in crate::shift) fn run(args: &[String], raw: &str) -> Result<(), String> {
    if args.len() != 2 && !(args.len() == 4 && args[2] == "--practice") {
        return Err("team case and trusted trace required".into());
    }

    let mut session = sim_operations::Session::new(raw)?;
    if args.len() == 4 {
        // Only the trusted driver supplies a private prefix and fresh seed.
        let p: Value =
            serde_json::from_str(&fs::read_to_string(&args[3]).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        for cmd in p["prefix"].as_array().ok_or("practice prefix required")? {
            session.advance(cmd.clone())?;
        }
        if p["tick"] != session.tick() {
            return Err("practice cursor mismatch".into());
        }
        session = session.practice(p["seed"].as_u64().ok_or("practice seed required")?)?;
    }
    loop {
        let frame = session.observe();
        if session.finished() {
            fs::write(&args[1], session.trace().to_string()).map_err(|e| e.to_string())?;
            return send(&frame);
        }
        send(&frame)?;
        let mut line = String::new();
        io::stdin()
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        session.advance(serde_json::from_str(&line).map_err(|e| e.to_string())?)?;
    }
}
