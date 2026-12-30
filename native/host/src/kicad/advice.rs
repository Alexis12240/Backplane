//! What to change on the board, of all that the Power panel knows of it (docs/kicad-advice.md): copper that carries too much, parts past what they
//! stand, faults nothing stops, volts lost on the way, and the heat (thermal_advice.rs). Each says what is wrong, what to do, what it is worth
//! where that can be worked out, and by which source. Nothing is changed here: a press shows the place, and the agent can be asked to do it.
use super::copper;
use super::formal::extract::Pcb;
use super::thermal::advice::two;
use serde_json::{json, Value};

/// A fuse carries at most this share of its rating, and one under 30 A opens within two minutes at this many times it (Littelfuse, Fuseology).
const CARRIES: f64 = 0.75;
const OPENS: f64 = 2.0;
/// IEC 60127's ratings, A.
const RATINGS: [f64; 21] = [0.1, 0.125, 0.16, 0.2, 0.25, 0.315, 0.4, 0.5, 0.63, 0.8, 1.0, 1.25, 1.6, 2.0, 2.5, 3.15, 4.0, 5.0, 6.3, 8.0, 10.0];
/// What a part is chosen for over what it meets, and the share of a supply that may be lost on the way: assumed.
const ROOM: f64 = 1.25;
const LOST: f64 = 0.05;
/// The most the panel shows, and the characters of a name a person gave.
const SHOWN: usize = 12;
const NAME: usize = 40;

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> { v[k].as_array().into_iter().flatten() }
fn n(v: &Value, k: &str) -> f64 { v[k].as_f64().unwrap_or(0.0) }
fn short(t: &str) -> String { t.chars().take(NAME).collect() }

/// The fuse for a supply that gives `base` amps when all is well: the smallest rating that carries them, if a fault of `fault` amps opens it.
pub fn fuse(base: f64, fault: f64) -> Option<f64> { RATINGS.into_iter().find(|r| *r * CARRIES >= base).filter(|r| fault >= r * OPENS) }

/// The track or via that carries the most over what it may.
fn wide(b: &Pcb, net: &str, item: &Value) -> Option<Value> {
    let (amps, limit) = (n(item, "amps"), n(item, "limit_amps"));
    if limit <= 0.0 || amps <= limit { return None }
    let (say, todo, at) = match copper::remedy(b, s(item, "what"), amps, limit)? {
        copper::Remedy::Wider { layer, now, then, at } => (format!("{net} carries {} A in a track of {} mm on {layer}, which stands {} A", two(amps), two(now), two(limit)), format!("Make that track {} mm wide", two(then)), at),
        copper::Remedy::Vias { count, at } => (format!("{net} carries {} A through one via, which stands {} A", two(amps), two(limit)), format!("Put {count} vias side by side there"), at),
    };
    Some(json!({"id": format!("wide:{net}"), "kind": "wide", "net": net, "at": at, "tone": "bad", "say": say, "do": todo, "source": "IPC-2221, IPC-2152"}))
}
/// The volts a net loses on its way to a load, when that is much of what it is at.
fn lost(row: &Value, base: Option<&Value>) -> Option<Value> {
    let (net, mv, volts) = (s(row, "net"), n(row, "drop_mv"), base?["nets"].as_array()?.iter().find(|x| x["net"] == row["net"])?["volts"].as_f64()?.abs());
    if volts <= 0.0 || mv / 1000.0 <= volts * LOST { return None }
    Some(json!({"id": format!("lost:{net}"), "kind": "lost", "net": net, "tone": "warn", "say": format!("{net} loses {} V of its {} V on the way to {}", two(mv / 1000.0), two(volts), s(row, "worst")), "do": format!("Make its tracks about {} times as wide, or bring the supply nearer", two((mv / 1000.0 / (volts * LOST) * 10.0).ceil() / 10.0)), "source": "5 % of the supply at most: assumed"}))
}
/// What a case takes past its limit: volts a part does not stand, and amps, in the circuit as it should be.
fn rate(case: &Value) -> Vec<Value> {
    let name = short(s(case, "case"));
    list(case, "limits").filter(|l| l["over"] == true && (l["unit"] == "V" || case["base"] == true && l["unit"] == "A")).filter_map(|l| {
        let (part, unit, v) = (s(l, "what"), s(l, "unit"), n(l, "value"));
        let (say, todo) = match (l["most"].as_f64().filter(|m| v > *m), l["least"].as_f64()) {
            (Some(m), _) => (format!("{part} meets {} {unit} in «{name}» and its limit is {} {unit}", two(v), two(m)), format!("Use one for {} {unit} or more", two((v * ROOM * 10.0).ceil() / 10.0))),
            (None, Some(m)) => (format!("{part} meets {} {unit} in «{name}» and its limit is {} {unit}", two(v), two(m)), "Put a diode before it, so that a reversed supply does not reach it".to_string()),
            _ => return None,
        };
        Some(json!({"id": format!("rate:{part}:{unit}"), "kind": "rate", "ref": part, "case": case["case"], "tone": "bad", "say": say, "do": todo, "source": s(l, "source")}))
    }).collect()
}
/// A fault that takes parts or copper past the amps they stand, with nothing to stop it.
fn stop(case: &Value, base: Option<&Value>) -> Option<Value> {
    if case["base"] == true { return None }
    let past: Vec<&str> = list(case, "limits").filter(|l| l["over"] == true && l["unit"] == "A").map(|l| s(l, "what")).collect();
    if past.is_empty() && case["copper_over"].as_u64().unwrap_or(0) == 0 { return None }
    // what gives the power: the part that takes in the least
    let gives = |c: &Value| list(c, "parts").min_by(|a, b| n(a, "watts").total_cmp(&n(b, "watts"))).filter(|p| n(p, "watts") < 0.0).map(|p| (s(p, "ref").to_string(), n(p, "amps")));
    let (from, fault) = gives(case)?;
    if list(case, "parts").any(|p| { let r = s(p, "ref"); r.starts_with('F') && r[1..].chars().all(|c| c.is_ascii_digit()) && n(p, "amps") > 0.0 }) { return None }
    let well = base.and_then(|b| list(b, "parts").find(|p| s(p, "ref") == from).map(|p| n(p, "amps"))).unwrap_or(0.0);
    let name = short(s(case, "case"));
    let say = if past.is_empty() { format!("In «{name}», {} A flow and the copper does not stand them", two(fault)) } else { format!("In «{name}», {} A flow and go past the limit of {}", two(fault), past.join(", ")) };
    let todo = match (well > 0.0).then(|| fuse(well, fault)).flatten() {
        Some(a) => format!("Put a fuse of {a} A after {from}: it carries the {} A of every day, and this fault is {} times its rating", two(well), two(fault / a)),
        None => format!("Limit the current that {from} gives: a fuse would not open in time"),
    };
    Some(json!({"id": format!("stop:{from}"), "kind": "stop", "ref": from, "case": case["case"], "amps": fault, "tone": "bad", "say": say, "do": todo, "source": "Littelfuse, Fuseology Design Guide"}))
}

/// All there is to say, the worst first; one of each, of the worst fault. `nets` and `cases` are the panel's rows, `heat` what the heat asks for.
pub fn rows(b: &Pcb, nets: &[Value], cases: &[Value], heat: Vec<Value>) -> Value {
    let base = cases.iter().find(|c| c["base"] == true && c["stale"] != true);
    let now: Vec<&Value> = cases.iter().filter(|c| c["stale"] != true).collect();
    let mut all: Vec<Value> = nets.iter().filter(|r| r["over"].as_u64().unwrap_or(0) > 0).filter_map(|r| wide(b, s(r, "net"), &r["most_loaded"])).collect();
    all.extend(base.into_iter().filter_map(|c| wide(b, s(&c["copper"], "net"), &c["copper"])));
    all.extend(now.iter().flat_map(|c| rate(c)));
    let mut faults: Vec<Value> = now.iter().filter_map(|c| stop(c, base)).collect();
    faults.sort_by(|a, b| n(b, "amps").total_cmp(&n(a, "amps")));
    all.extend(faults);
    all.extend(heat);
    all.extend(nets.iter().filter(|r| r["status"] == "computed").filter_map(|r| lost(r, base)));
    let mut seen = std::collections::HashSet::new();
    all.retain(|a| seen.insert(s(a, "id").to_string()));
    all.sort_by_key(|a| a["tone"] != "bad");
    let more = all.len().saturating_sub(SHOWN);
    all.truncate(SHOWN);
    for a in &mut all {
        a["ask"] = json!(format!("The Power panel says: {}. {}. Check that against the datasheets and make the change on this board and its schematic, moving as little else as you can. Then work the panel's numbers out again and tell me what they were and what they are now. Ask me before you change a part for another.", s(a, "say"), s(a, "do")));
    }
    json!({"rows": all, "more": more})
}
#[cfg(test)]
#[path = "advice_tests.rs"]
mod tests;
