//! What to do about the heat (docs/kicad-advice.md): each part near its limit, each electrolytic capacitor that a warm neighbour ages and each
//! temperature sensor that one misleads, with the change that helps. What a change is worth is not a rule of thumb: the board is worked out
//! again with it made.
use super::*;
use super::bodies::Kind;

/// How near its limit a part may come before it is told of, K, and how much the least change worth telling is: assumed.
const NEAR: f64 = 10.0;
const WORTH: f64 = 3.0;
/// An electrolytic lives twice as long for each 10 K less, and under 40 °C no longer than there (Nippon Chemi-Con, technical note, 5-2).
const TWICE: f64 = 10.0;
const COOL: f64 = 40.0;
/// A sensor this much over the air misleads, K: at 90 % humidity one is 5 % of it (Sensirion, SHTxx design guide).
const MISLEADS: f64 = 1.0;
/// The squares of copper tried under a hot part, mm, and the most of the board one may take.
const SQUARES: [f64; 3] = [15.0, 25.0, 40.0];
const SHARE: f64 = 0.4;
/// Between two parts, mm; and the farthest that one is sent.
const BETWEEN: f64 = 0.5;
const FARTHEST: i32 = 60;
/// The most parts of each sort that are looked at, the worst first: each takes the board some times over.
const LOOKED: usize = 4;
const CELLS: f64 = 6_000.0;

/// Whether a part measures the air's temperature, by its value or its footprint.
pub fn senses(value: &str, print: &str) -> bool {
    let (v, p) = (value.to_ascii_uppercase(), print.to_ascii_lowercase());
    const NAMES: [&str; 22] = ["SHT1", "SHT2", "SHT3", "SHT4", "SHTC", "HDC1", "HDC2", "HDC3", "TMP1", "TMP2", "TMP3", "TMP4", "LM35", "LM75", "DS18", "BME2", "BME6", "AHT", "HTU2", "SI70", "MCP9", "STTS"];
    // an LM35 is a sensor, and an LM358 an amplifier
    NAMES.iter().any(|n| v.strip_prefix(n).is_some_and(|rest| *n != "LM35" || !rest.starts_with(|c: char| c.is_ascii_digit()))) || ["sensor_humidity", "sensor_temperature"].iter().any(|n| p.contains(n))
}
fn middle(p: &Part) -> Pt { [(p.base[0][0] + p.base[2][0]) / 2.0, (p.base[0][1] + p.base[2][1]) / 2.0] }
fn apart(a: &Part, b: &Part) -> f64 { let (a, b) = (middle(a), middle(b)); (a[0] - b[0]).hypot(a[1] - b[1]) }

/// The nearest place where the board under a part is at most `most` K over the air, on the board and clear of the others: how far to go there.
fn place(body: &Body, f: &Field, i: usize, most: f64) -> Option<Pt> {
    let p = &body.parts[i];
    let layer = if p.back { f.rise.len() - 1 } else { 0 };
    let under = spread(&p.base, 1.5);
    let others: Vec<[f64; 4]> = body.parts.iter().enumerate().filter(|o| o.0 != i && o.1.back == p.back).map(|o| sheet(o.1)).collect();
    let own = sheet(p);
    let mut ways: Vec<(i32, i32)> = (-FARTHEST..=FARTHEST).flat_map(|x| (-FARTHEST..=FARTHEST).map(move |y| (x, y))).filter(|(x, y)| (4..=FARTHEST * FARTHEST).contains(&(x * x + y * y))).collect();
    ways.sort_by_key(|(x, y)| (x * x + y * y, *x, *y));
    ways.into_iter().map(|(x, y)| [x as f64, y as f64]).find(|d| {
        let at = [own[0] + d[0], own[1] + d[1], own[2] + d[0], own[3] + d[1]];
        if others.iter().any(|o| at[0] < o[2] + BETWEEN && o[0] < at[2] + BETWEEN && at[1] < o[3] + BETWEEN && o[1] < at[3] + BETWEEN) { return false }
        let corners = [[at[0], at[1]], [at[2], at[1]], [at[2], at[3]], [at[0], at[3]]];
        if corners.iter().any(|c| f.cell(*c).is_none()) { return false }
        let t: Option<Vec<f64>> = under.iter().map(|q| f.cell([q[0] + d[0], q[1] + d[1]]).map(|c| f.rise[layer][c])).collect();
        t.is_some_and(|t| t.iter().sum::<f64>() / t.len() as f64 <= most)
    })
}

/// A change, and what it does: `say` what is wrong, `do` what helps, both sentences of the catalog (kicad.said.advice.*).
fn told(id: &str, p: &Part, bad: bool, say: String, todo: String, source: &str) -> Value {
    json!({"id": format!("{id}:{}", p.name), "kind": id, "ref": p.name, "at": middle(p).map(milli), "tone": if bad { "bad" } else { "warn" }, "say": say, "do": todo, "source": source})
}

pub fn advise(file: &[u8], b: &Pcb, ask: &Ask) -> Result<Vec<Value>, String> {
    let Some(air) = ask.ambient_c else { return Ok(vec![]) };
    if ask.parts.iter().all(|p| p.1 <= 0.0) { return Ok(vec![]) }
    let senses: Vec<String> = parse::board(file)?.footprints.iter().filter(|f| senses(&f.value, &f.name)).map(|f| f.reference.clone()).collect();
    let (body, spots) = stand(file, b, ask, &mut vec![])?;
    advise_on(body, &spots, ask, air, &senses)
}

fn advise_on(mut body: Body, spots: &[Spot], ask: &Ask, air: f64, sensors: &[String]) -> Result<Vec<Value>, String> {
    let area = geom::area(&geom::even_odd(&body.edge));
    let pitch = (area / CELLS).sqrt().clamp(FINEST, 4.0);
    let still = Air::Still { c: air, times: 1.0 };
    let f = solve(&body, spots, still, pitch)?;
    let mut out = vec![];
    // what makes the most of its own heat and comes near its limit
    let mut hot: Vec<(usize, f64, f64)> = (0..body.parts.len()).filter(|i| body.parts[*i].watts > 0.0).filter_map(|i| { let (l, _) = limit(ask, &body.parts[i])?; let c = air + f.part(i); (c > l - NEAR && l > air).then_some((i, c, l)) }).collect();
    hot.sort_by(|a, b| (b.1 - b.2).total_cmp(&(a.1 - a.2)));
    for (i, c, l) in hot.into_iter().take(LOOKED) {
        let (name, watts, at) = (body.parts[i].name.clone(), body.parts[i].watts, middle(&body.parts[i]));
        let last = body.copper.len() - 1;
        let (mut todo, mut source) = (None, "Worked out again on this board with the change made");
        for side in SQUARES.into_iter().filter(|s| s * s <= area * SHARE) {
            let h = side / 2.0;
            let square: Ring = vec![[at[0] - h, at[1] - h], [at[0] + h, at[1] - h], [at[0] + h, at[1] + h], [at[0] - h, at[1] + h]];
            for k in [0, last] { body.copper[k].push(square.clone()) }
            let now = solve(&body, spots, still, pitch).map(|f| air + f.part(i));
            for k in [last, 0] { body.copper[k].pop(); }
            let now = now?;
            if now <= l - NEAR.min((c - l).abs() + WORTH) && c - now >= WORTH { todo = Some(format!("Give it {side:.0} × {side:.0} mm of copper on both faces: it would stay near {now:.0} °C")); break }
        }
        if todo.is_none() && body.parts[i].kind == Kind::Power { source = "(limit less 10 °C, less the air) over its watts"; todo = Some(format!("Put a heat sink on it: at most {} K/W from its inside to the air", two((l - NEAR - air) / watts))) }
        if todo.is_none() {
            // the rise goes up a little less than the watts do
            let mut w = watts;
            for _ in 0..5 {
                body.parts[i].watts = w;
                let now = solve(&body, spots, still, pitch).map(|f| f.part(i));
                let now = match now { Ok(t) => t, Err(e) => { body.parts[i].watts = watts; return Err(e) } };
                if now <= l - NEAR - air { todo = Some(format!("Lower its power from {} to {} W: it would stay near {:.0} °C", two(watts), two(w), air + now)); break }
                w = down(w * ((l - NEAR - air) / now).powf(1.1) * 0.99);
                if w < watts * 0.05 { break }
            }
            body.parts[i].watts = watts;
        }
        let Some(todo) = todo else { continue };
        out.push(told("cool", &body.parts[i], c > l, format!("{name} gets to {c:.0} °C and its limit is {l:.0} °C"), todo, source));
    }
    // what others warm: who does the most, by its watts and how near it is
    let warms = |body: &Body, i: usize| -> Option<(String, f64)> {
        let p = &body.parts[i];
        body.parts.iter().enumerate().filter(|o| o.0 != i && o.1.watts > 0.05).map(|o| (o.1, apart(o.1, p))).max_by(|a, b| (a.0.watts / (a.1 + 5.0)).total_cmp(&(b.0.watts / (b.1 + 5.0)))).map(|(o, d)| (o.name.clone(), d))
    };
    let moved = |body: &mut Body, i: usize, by: Pt| -> Result<f64, String> {
        let kept = body.parts[i].clone();
        slide(&mut body.parts[i], by);
        let t = solve(body, spots, still, pitch).map(|f| f.part(i));
        body.parts[i] = kept;
        t
    };
    let under = |body: &Body, i: usize| -> f64 { let p = &body.parts[i]; let r = &f.rise[if p.back { f.rise.len() - 1 } else { 0 }]; let t: Vec<f64> = spread(&p.base, 1.5).into_iter().filter_map(|q| f.cell(q)).map(|c| r[c]).collect(); t.iter().sum::<f64>() / t.len().max(1) as f64 };
    let mut old: Vec<(usize, f64)> = (0..body.parts.len()).filter(|i| body.parts[*i].kind == Kind::Electrolytic && !sensors.contains(&body.parts[*i].name)).map(|i| (i, air + f.part(i))).filter(|p| p.1 >= COOL + TWICE && body.parts[p.0].watts < 0.05).collect();
    old.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, c) in old.into_iter().take(LOOKED) {
        let Some((by, d)) = warms(&body, i) else { continue };
        let name = body.parts[i].name.clone();
        let say = format!("{name} is at {c:.0} °C because of {by}, {d:.0} mm away");
        let goal = under(&body, i) - TWICE * 1.2;
        let to = if goal > 0.0 { place(&body, &f, i, goal) } else { None };
        let then = match to { Some(by) => Some((by, air + moved(&mut body, i, by)?)), None => None };
        let life = |t: f64| 2f64.powf((c.max(COOL) - t.max(COOL)) / TWICE);
        let over = limit(ask, &body.parts[i]).is_some_and(|l| c > l.0);
        let todo = match then {
            Some((by, t)) if life(t) >= 1.7 => { let at = middle(&body.parts[i]); format!("Move it {:.0} mm, to ({:.1}, {:.1}): it would stay near {t:.0} °C and last about {} times as long", by[0].hypot(by[1]), at[0] + by[0], at[1] + by[1], two(life(t))) }
            _ if over => "Use one for 105 °C".into(),
            _ => continue,
        };
        out.push(told("age", &body.parts[i], over, say, todo, "Nippon Chemi-Con, technical note 5-2"));
    }
    let mut reads: Vec<(usize, f64)> = (0..body.parts.len()).filter(|i| sensors.contains(&body.parts[*i].name)).map(|i| (i, f.part(i))).filter(|p| p.1 >= MISLEADS).collect();
    reads.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (i, k) in reads.into_iter().take(LOOKED) {
        let Some((by, d)) = warms(&body, i) else { continue };
        let name = body.parts[i].name.clone();
        let say = format!("{name} would read {k:.1} °C too high because of {by}, {d:.0} mm away");
        let to = [MISLEADS * 0.5, k * 0.4, k * 0.55].into_iter().find_map(|most| place(&body, &f, i, most));
        let then = match to { Some(by) => Some((by, moved(&mut body, i, by)?)), None => None };
        let todo = match then {
            Some((by, t)) if t <= k * 0.6 => { let at = middle(&body.parts[i]); format!("Move it {:.0} mm, to ({:.1}, {:.1}): it would read {t:.1} °C too high", by[0].hypot(by[1]), at[0] + by[0], at[1] + by[1]) }
            _ => format!("Cut a slot in the board between it and {by}, and keep the copper planes away from it"),
        };
        out.push(told("sense", &body.parts[i], false, say, todo, "Sensirion SHTxx design guide; TI SNOA967"));
    }
    Ok(out)
}
fn slide(p: &mut Part, by: Pt) { for q in &mut p.base { q[0] += by[0]; q[1] += by[1] } for w in &mut p.ways { w.at[0] += by[0]; w.at[1] += by[1] } }
/// Two digits that say something; and the same, never more than there is.
pub fn two(v: f64) -> String { let d = (1 - v.abs().max(1e-9).log10().floor() as i32).clamp(0, 6) as usize; let t = format!("{v:.d$}"); if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t } }
fn down(v: f64) -> f64 { let by = 10f64.powi(1 - v.max(1e-9).log10().floor() as i32); (v * by).floor() / by }
#[cfg(test)]
pub fn advise_for_test(body: Body, ask: &Ask, sensors: &[String]) -> Vec<Value> { let air = ask.ambient_c.unwrap(); advise_on(body, &[], ask, air, sensors).unwrap() }
