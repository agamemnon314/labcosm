fn semantic(w: &World) -> String {
    let mut v = serde_json::to_value(w.view()).unwrap();
    fn walk(v: &mut serde_json::Value) {
        if let Some(o) = v.as_object_mut() {
            if let Some(b) = o.get_mut("active_batch").and_then(|b| b.as_object_mut()) {
                b.remove("id");
            }
            // Numeric process IDs share an allocator with batches from V6 onward.
            if let Some(p) = o.get_mut("process").and_then(|p| p.as_object_mut()) {
                p.remove("id");
            }
            // Existing scenarios had no learning curves or courses. Only the view projection is new.
            if let Some(training) = o.remove("training") {
                assert!(
                    training.get("courses").is_none()
                        && training.get("load_practice").is_none()
                        && training.get("check_practice").is_none()
                );
            }
            for e in o.values_mut() {
                walk(e);
            }
        } else if let Some(a) = v.as_array_mut() {
            for e in a {
                walk(e);
            }
        }
    }
    walk(&mut v);
    format!("{:016x}", fnv64_bytes(&serde_json::to_vec(&v).unwrap()))
}
