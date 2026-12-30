//! Estimated junction temperature of one part in steady state (docs/kicad-heat.md): `Tj = Ta + P·R`, from the air's temperature, the watts the
//! part turns into heat and its thermal resistance from junction to air as mounted. A number that was not given is named, never filled in:
//! without all three there is no temperature. Nothing here is measured, so every answer says what it assumes.
use super::formal::extract::{self, Pcb};
use serde_json::{json, Value};

/// The question. `rth_range`: the least and the most the resistance may be; `*_from`: where a number comes from, in a few words.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ask {
    pub part: String, pub ambient_c: Option<f64>, pub watts: Option<f64>, pub watts_from: String,
    pub rth_k_w: Option<f64>, pub rth_range: Option<(f64, f64)>, pub rth_from: String, pub limit_c: Option<f64>,
}
/// How the estimate stands against the limit: `Unknown` without a limit, `Maybe` when only the hot end of the range is over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Over { Unknown, No, Maybe, Yes }
impl Over { fn id(self) -> &'static str { match self { Over::Unknown => "unknown", Over::No => "no", Over::Maybe => "maybe", Over::Yes => "yes" } } }
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// °C at the junction, at the ends of the range when one was given
    Estimated { junction_c: f64, range_c: Option<(f64, f64)>, over: Over },
    /// ids of what was not given, of `NEEDS`
    Missing(Vec<&'static str>),
}
/// What an estimate needs: the id a client names it by, the argument that gives it, and where it is found.
pub const NEEDS: [(&str, &str, &str); 3] = [
    ("ambient", "ambient_c", "the temperature of the air around the board, °C: the hottest the product must work in"),
    ("power", "watts", "the watts the part turns into heat: measured, or worked out from its currents and voltages"),
    ("resistance", "rth_k_w", "the thermal resistance from junction to air (θJA), K/W: the datasheet's thermal table, for copper like this board's"),
];
/// Without a range the answer also has the junction with this many times the resistance: a datasheet's value may change by half between a board
/// with one copper layer and one with four (Texas Instruments SPRA953C, 1.2).
const NO_RANGE: f64 = 1.5;
/// The words kept of where a number comes from.
const FROM_MAX: usize = 160;

pub fn estimate(q: &Ask) -> Outcome {
    let (Some(ta), Some(p), Some(r)) = (q.ambient_c, q.watts, q.rth_k_w) else {
        let given = [q.ambient_c.is_some(), q.watts.is_some(), q.rth_k_w.is_some()];
        return Outcome::Missing(NEEDS.iter().zip(given).filter(|(_, g)| !g).map(|(n, _)| n.0).collect())
    };
    let at = |r: f64| ta + p * r;
    let (junction_c, range_c) = (at(r), q.rth_range.map(|(lo, hi)| (at(lo), at(hi))));
    let over = match q.limit_c {
        None => Over::Unknown,
        Some(l) if junction_c > l => Over::Yes,
        Some(l) if range_c.is_some_and(|(_, hi)| hi > l) => Over::Maybe,
        Some(_) => Over::No,
    };
    Outcome::Estimated { junction_c, range_c, over }
}

// ---- the tool

pub const TOOL: &str = "kicad_heat";

pub fn def() -> Value {
    json!({"name": TOOL, "description": "Estimated junction temperature of one part of the board in steady state: ambient_c + watts × rth_k_w. Without rth_range the answer also has `no_range`, the junction with half as much resistance again: say it too. Leave out any number you do not have: the answer is then `missing_data`, names what is missing and gives no temperature. Never fill one in by guessing; find it, or ask the person. Give everything again when you have it. An estimate, not a measurement: report it as one, with what it assumes. The junction only, not the case or the board; heat from the parts nearby is not counted.",
        "inputSchema": {"type": "object", "properties": {
            "path": {"type": "string", "description": "Absolute path of the board (.kicad_pcb)."},
            "ref": {"type": "string", "description": "The part's reference (\"U1\")."},
            "watts": {"type": "number", "description": "Watts the part itself turns into heat, not what it passes on: for a linear regulator (Vin - Vout) × I, for a converter its losses, for a processor its supply power less what its pins drive."},
            "watts_from": {"type": "string", "description": "Where the watts come from, in a few words (\"measured\", \"(5 V - 3.3 V) × 0.47 A\")."},
            "ambient_c": {"type": "number", "description": "Temperature of the air around the board, °C."},
            "rth_k_w": {"type": "number", "description": "Thermal resistance from junction to air as mounted, K/W (θJA; not θJC). A datasheet's value is for its own test board."},
            "rth_range": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "The least and the most rth_k_w may be on this board: the answer then has a range too."},
            "rth_from": {"type": "string", "description": "Where the resistance comes from (\"datasheet table 7, 2s2p board\")."},
            "limit_c": {"type": "number", "description": "The highest junction temperature the datasheet allows, °C: the answer then says whether the estimate is over it."},
            "keep": {"type": "boolean", "description": "Default true: the Power panel beside the design keeps this question as the part's row, also while a number is missing. false for a what-if."}},
            "required": ["path", "ref"]}})
}
pub fn ask(a: &Value) -> Result<Ask, String> {
    let num = |k: &str, lo: f64, hi: f64, what: &str| match &a[k] {
        Value::Null => Ok(None),
        v => match v.as_f64() { Some(x) if (lo..=hi).contains(&x) => Ok(Some(x)), _ => Err(format!("{k} is {what}, not {v}")) },
    };
    let from = |k: &str| a[k].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(FROM_MAX).collect::<String>();
    let rth = "a thermal resistance above zero, up to 10000 K/W";
    let rth_k_w = num("rth_k_w", 1e-3, 1e4, rth)?;
    let rth_range = match &a["rth_range"] {
        Value::Null => None,
        v => {
            let ends: Vec<f64> = v.as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            let [lo, hi] = ends[..] else { return Err(format!("rth_range is two resistances in K/W, the least and the most, not {v}")) };
            let Some(r) = rth_k_w else { return Err("rth_range needs rth_k_w, the resistance to use between its two ends".into()) };
            if !(lo >= 1e-3 && lo <= r && r <= hi && hi <= 1e4) { return Err(format!("rth_range {lo} to {hi} K/W does not hold rth_k_w {r}")) }
            Some((lo, hi))
        }
    };
    let part = a["ref"].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or("ref is missing: the part's reference, as U1")?.to_string();
    Ok(Ask { part, rth_k_w, rth_range, watts_from: from("watts_from"), rth_from: from("rth_from"), watts: num("watts", 0.0, 1e4, "the watts turned into heat, zero or more")?,
        ambient_c: num("ambient_c", -60.0, 200.0, "the air's temperature, -60 to 200 °C")?, limit_c: num("limit_c", -60.0, 500.0, "the junction's limit, -60 to 500 °C")? })
}
/// The question as `ask` takes it again, without what was not given.
pub fn kept(q: &Ask) -> Value {
    let mut v = json!({"ref": q.part});
    for (k, x) in [("ambient_c", q.ambient_c), ("watts", q.watts), ("rth_k_w", q.rth_k_w), ("limit_c", q.limit_c)] { if let Some(x) = x { v[k] = json!(x) } }
    for (k, x) in [("watts_from", &q.watts_from), ("rth_from", &q.rth_from)] { if !x.is_empty() { v[k] = json!(x) } }
    if let Some((lo, hi)) = q.rth_range { v["rth_range"] = json!([lo, hi]) }
    v
}
/// Hundredths of a degree: far finer than the estimate, so that sums can be checked.
fn round(c: f64) -> f64 { (c * 100.0).round() / 100.0 }

pub fn answer(b: &Pcb, q: &Ask) -> Result<Value, String> {
    if !b.refs.contains(&q.part) { return Err(format!("no part {} on the board", q.part)) }
    let mut v = kept(q);
    match estimate(q) {
        Outcome::Missing(ids) => {
            v["status"] = json!("missing_data");
            v["missing"] = NEEDS.iter().filter(|n| ids.contains(&n.0)).map(|(id, arg, what)| json!({"id": id, "argument": arg, "what": what})).collect();
        }
        Outcome::Estimated { junction_c, range_c, over } => {
            v["status"] = json!("estimated");
            v["junction_c"] = json!(round(junction_c));
            if let Some((lo, hi)) = range_c { v["junction_range_c"] = json!([round(lo), round(hi)]) }
            v["over_limit"] = json!(over.id());
            if let (None, Some(r)) = (q.rth_range, q.rth_k_w) {
                let c = estimate(&Ask { rth_k_w: Some(r * NO_RANGE), ..q.clone() });
                if let Outcome::Estimated { junction_c, over, .. } = c { v["no_range"] = json!({"rth_k_w": r * NO_RANGE, "junction_c": round(junction_c), "over_limit": over == Over::Yes}) }
            }
            let mut assumed = vec!["steady state: the watts have run long enough for the temperature to settle", "the thermal resistance given holds for this part on this board, in this air", "no heat from the parts nearby, and none carried away through a heatsink or enclosure unless the resistance counts it"];
            if q.watts_from.is_empty() { assumed.push("the watts, whose source was not given") }
            if q.rth_from.is_empty() { assumed.push("the thermal resistance, whose source was not given") }
            v["assumed"] = json!(assumed);
        }
    }
    Ok(v)
}
/// The MCP tool.
pub async fn tool(a: &Value) -> (bool, Value) {
    let path = super::canonical::route(a["path"].as_str().unwrap_or(""));
    if !crate::plat::fs::is_abs(&path) || !path.ends_with(".kicad_pcb") { return (false, json!({"error": "path must be the absolute path of a board (.kicad_pcb)"})) }
    let a = a.clone();
    let r = tokio::task::spawn_blocking(move || -> Result<Value, String> {
        let q = ask(&a)?;
        let b = std::fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
        answer(&extract::pcb(&b).ok_or("not a finished .kicad_pcb")?, &q)
    }).await.unwrap_or_else(|_| Err("the board could not be read".into()));
    match r { Ok(v) => (true, v), Err(e) => (false, json!({"error": e})) }
}

#[cfg(test)]
#[path = "heat_tests.rs"]
mod tests;
