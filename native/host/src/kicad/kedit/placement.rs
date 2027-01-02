//! Whole-board placement. Solve against a clean snapshot off the async executor,
//! then bind the proposed poses to the live footprints before opening a commit.
use super::*;
use bp_placement::{Board, Pose, P, SolveObserver, SolveOptions, SolveOutcome, Spec};
use std::{collections::BTreeMap, time::Instant};

/// Positions come out on this grid, in mm, where the part is still legal there.
const GRID: f64 = 0.1;

type Anchors = BTreeMap<String, Vec<f64>>;

/// A part put at a board edge by name: the edge, and how far along it (mm from its left or top end; None: shared out evenly).
type Edges = BTreeMap<String, (usize, Option<f64>)>;
const EDGES: [&str; 4] = ["left", "right", "top", "bottom"];

/// `at`'s entries: poses as they are, and the parts that name an edge ("left", or ["left", 12]).
fn anchors(at: &Value) -> Result<(Anchors, Edges), String> {
    let bad = || "at is {REF: [x, y] or [x, y, degrees]} in mm on the board, or {REF: \"left\" | \"right\" | \"top\" | \"bottom\"} or {REF: [\"left\", mm along it]} for a part at an edge".to_string();
    let (mut poses, mut edges) = (Anchors::new(), Edges::new());
    for (name, v) in at.as_object().ok_or_else(bad)? {
        let edge = |v: &Value| EDGES.iter().position(|e| v == e);
        if let Some(e) = edge(v) {
            edges.insert(name.clone(), (e, None));
        } else if let Some(e) = edge(&v[0]) {
            if v.as_array().map_or(0, Vec::len) != 2 || !v[1].is_number() { return Err(bad()) }
            edges.insert(name.clone(), (e, v[1].as_f64()));
        } else {
            poses.insert(name.clone(), serde_json::from_value(v.clone()).map_err(|_| bad())?);
        }
    }
    Ok((poses, edges))
}

/// Space kept between the edge and a part that does not open toward it, and between parts on one edge, in mm.
const INSET: f64 = 1.5;

/// Poses for the parts that name an edge. A part whose body reaches well past its pads on one side (a receptacle's mouth, a module's
/// antenna) turns that side to the edge and stands flush with it; any other lies along the edge, a little inside.
fn at_edges(bytes: &[u8], edges: &Edges, (a, b): (P, P)) -> Result<Anchors, String> {
    use super::super::sexpr;
    type Box4 = [f64; 4];
    let grow = |bx: &mut Option<Box4>, x: f64, y: f64| { let o = bx.get_or_insert([x, y, x, y]); *o = [o[0].min(x), o[1].min(y), o[2].max(x), o[3].max(y)] };
    let mut found: BTreeMap<String, (Box4, Box4)> = BTreeMap::new();
    for form in sexpr::forms(bytes).ok_or("incomplete file")? {
        if !form.starts_with(b"(footprint") { continue }
        let x = sexpr::parse(form);
        let Some(name) = x.all("property").find(|p| p.arg(0) == "Reference").map(|p| p.arg(1).to_string()).filter(|n| edges.contains_key(n)) else { continue };
        let num = |s: &sexpr::Sx, i: usize| s.arg(i).parse::<f64>().unwrap_or(0.);
        let (mut pads, mut body, mut yard) = (None, None, None);
        for p in x.all("pad") {
            let (at, size) = (p.get("at"), p.get("size")); let turned = (num(at, 2) - num(x.get("at"), 2)).rem_euclid(180.);
            let (mut w, mut h) = (num(size, 0) / 2., num(size, 1) / 2.); if (45. ..135.).contains(&turned) { std::mem::swap(&mut w, &mut h) }
            grow(&mut pads, num(at, 0) - w, num(at, 1) - h); grow(&mut pads, num(at, 0) + w, num(at, 1) + h);
        }
        for kind in ["fp_line", "fp_rect", "fp_poly", "fp_arc", "fp_circle"] { for g in x.all(kind) {
            let to = match g.attr("layer") { "F.Fab" | "B.Fab" => &mut body, "F.CrtYd" | "B.CrtYd" => &mut yard, _ => continue };
            if kind == "fp_circle" { let (c, e) = (g.get("center"), g.get("end")); let r = (num(e, 0) - num(c, 0)).hypot(num(e, 1) - num(c, 1)); grow(to, num(c, 0) - r, num(c, 1) - r); grow(to, num(c, 0) + r, num(c, 1) + r); continue }
            for k in ["start", "mid", "end"] { let q = g.get(k); if q.name() == k { grow(to, num(q, 0), num(q, 1)) } }
            for q in g.get("pts").all("xy") { grow(to, num(q, 0), num(q, 1)) }
        } }
        let body: Box4 = body.or(yard).or(pads).ok_or_else(|| format!("{name} has no body to put at an edge: give its [x, y, degrees]"))?;
        found.insert(name, (body, pads.unwrap_or(body)));
    }
    let mut out = Anchors::new();
    for edge in 0..4 {
        let mut row = vec![];
        for (name, (_, along)) in edges.iter().filter(|(_, e)| e.0 == edge) {
            let (body, pads) = found.get(name).ok_or_else(|| format!("no footprint {name} on the board"))?;
            // how far the body reaches past the pads on each side, and whether one side stands out
            let past = [pads[0] - body[0], body[2] - pads[2], pads[1] - body[1], body[3] - pads[3]];
            let mouth = (0..4).max_by(|i, j| past[*i].total_cmp(&past[*j])).unwrap();
            let opens = past[mouth] - past[mouth ^ 1] > 1.2;
            let (w, h) = (body[2] - body[0], body[3] - body[1]);
            let face = if opens { mouth } else if w >= h { 2 } else { 0 };
            // the turn that brings a side at the bottom to each edge (KiCad turns counter-clockwise, y down)
            let dir: [f64; 4] = [270., 90., 180., 0.]; let turn = (dir[edge] - dir[face]).rem_euclid(360.);
            let (sin, cos) = turn.to_radians().sin_cos(); let (sin, cos) = (sin.round(), cos.round());
            let at = |x: f64, y: f64| (x * cos + y * sin, -x * sin + y * cos);
            let (p, q) = (at(body[0], body[1]), at(body[2], body[3]));
            let bx = [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)];
            let inset = if opens { 0. } else { INSET };
            row.push((name, *along, bx, inset, turn));
        }
        let upright = edge < 2; let (from, to) = if upright { (a.1, b.1) } else { (a.0, b.0) };
        let span = |bx: &Box4| if upright { bx[3] - bx[1] } else { bx[2] - bx[0] };
        // those given no place share what is left between them evenly, in the order of their names
        let free = (to - from) - row.iter().filter(|r| r.1.is_none()).map(|r| span(&r.2)).sum::<f64>();
        let gap = free / (row.iter().filter(|r| r.1.is_none()).count() + 1) as f64; let mut next = from + gap;
        for (name, along, bx, inset, turn) in row {
            let mid = match along { Some(m) => from + m, None => { let m = next + span(&bx) / 2.; next += span(&bx) + gap; m } };
            let (x, y) = match edge { 0 => (a.0 + inset - bx[0], mid - (bx[1] + bx[3]) / 2.), 1 => (b.0 - inset - bx[2], mid - (bx[1] + bx[3]) / 2.),
                2 => (mid - (bx[0] + bx[2]) / 2., a.1 + inset - bx[1]), _ => (mid - (bx[0] + bx[2]) / 2., b.1 - inset - bx[3]) };
            let g = |v: f64| (v * 100.).round() / 100.;
            out.insert(name.clone(), vec![g(x), g(y), turn]);
        }
    }
    Ok(out)
}

pub(super) fn guidance(op: &Value) -> Result<(Spec, Anchors, Edges), String> {
    let doc = op_doc("place_board").unwrap();
    for k in op.as_object().ok_or("expected a place_board op")?.keys() {
        if k != doc.name && k != "dry_run" {
            return Err(format!("unexpected key {k} beside place_board"));
        }
    }
    if op.get("dry_run").is_some_and(|v| !v.is_boolean()) {
        return Err("dry_run must be true or false".into());
    }
    let arg = &op[doc.name];
    for key in arg
        .as_object()
        .ok_or("place_board needs a guidance object")?
        .keys()
    {
        if !doc.arg.iter().any(|k| key == k.name) {
            return Err(format!(
                "unsupported place_board key {key}. See describe place_board"
            ));
        }
    }
    let mut arg = arg.clone();
    let (anchors, edges) = match arg.as_object_mut().and_then(|o| o.remove("at")) {
        Some(at) => anchors(&at)?,
        None => Default::default(),
    };
    let mut s: Spec = serde_json::from_value(arg).map_err(|e| e.to_string())?;
    s.fixed.extend(anchors.keys().chain(edges.keys()).cloned());
    s.fixed.sort();
    s.fixed.dedup();
    if s.fixed.is_empty() {
        return Err("give the anchors: at {REF: [x, y, degrees]} for those this call puts in place, fixed [REF] for those already there".into());
    }
    if s.near.is_empty()
        && s.decaps.is_empty()
        && s.pairs.is_empty()
        && !s.clusters.values().any(|c| c.parts.len() > 1)
    {
        return Err(
            "guide placement with same-net pad links (near, decaps, pairs) or functional clusters"
                .into(),
        );
    }
    Ok((s, anchors, edges))
}

struct Deadline(Instant);
impl SolveObserver for Deadline {
    fn poll(&self) -> Result<(), String> {
        if Instant::now() >= self.0 {
            Err("placement timed out".into())
        } else {
            Ok(())
        }
    }
    fn on_event(&self, _: &Board, _: bp_placement::SolveEvent<'_>) -> Result<(), String> {
        self.poll()
    }
}

struct Proposal {
    board: Board,
    poses: Vec<Pose>,
    /// Where each footprint is in the file: an anchor in `at` is read moved.
    was: Vec<(P, f64)>,
    report: Value,
}

fn solve(
    bytes: &[u8],
    (spec, mut anchors, edges): (Spec, Anchors, Edges),
    deadline: Instant,
) -> Result<Proposal, String> {
    if !edges.is_empty() {
        let bounds = bp_placement::read(bytes, Spec::default())?.bounds();
        anchors.extend(at_edges(bytes, &edges, bounds)?);
    }
    let board = bp_placement::read_at(bytes, spec, &anchors)?;
    let was = |b: &Board| b.footprints().map(|f| (f.xy, f.angle)).collect::<Vec<_>>();
    let was = if anchors.is_empty() {
        was(&board)
    } else {
        was(&bp_placement::read(bytes, Spec::default())?)
    };
    if !board.ignored_copper().is_empty() {
        return Err(format!("place_board needs an unrouted board before pours. Existing copper {:?}. Use local edits.", board.ignored_copper()));
    }
    let options = SolveOptions {
        threads: Some(2),
        ..Default::default()
    };
    let start = Instant::now();
    let mut poses = match board.solve_with(&options, Some(&Deadline(deadline))) {
        SolveOutcome::Solved { poses, .. } => poses,
        SolveOutcome::Unsat { certificate } => return Err(certificate.to_string()),
        SolveOutcome::Cancelled { reason } | SolveOutcome::Exhausted { reason, .. } => {
            return Err(reason)
        }
    };
    board.round(&mut poses, GRID);
    let ms = start.elapsed().as_millis();
    let score = board.score(&poses);
    if score["movable_conflicts"] != 0 {
        return Err(format!(
            "unresolved placement conflicts on movable parts ({})",
            score["movable_conflicts"]
        ));
    }
    let round = |v: &Value| json!((v.as_f64().unwrap_or(0.) * 100.).round() / 100.);
    let mut report = json!({
        "engine": "bp-placement", "solver_ms": ms, "footprints": board.part_count(),
        "fixed": board.footprints().filter(|f| f.fixed).count(),
        "hpwl_mm": round(&score["hpwl"]), "proximity_violations": score["proximity_violations"],
        "strict_geometry_pass": score["strict_geometry_pass"],
        "overlaps": score["overlaps"], "boundary": score["boundary"],
        "clearance_or_keepout": score["clearance_or_keepout"]
    });
    if !edges.is_empty() {
        // a mouth or an antenna at the edge it was put at is where it belongs
        if let Some(out) = report["boundary"].as_array_mut() { out.retain(|n| n.as_str().is_none_or(|n| !edges.contains_key(n))) }
        report["strict_geometry_pass"] = json!(["boundary", "overlaps", "clearance_or_keepout"].iter().all(|k| report[*k].as_array().is_some_and(Vec::is_empty)));
        report["at"] = json!(edges.keys().map(|n| (n.clone(), json!(anchors[n]))).collect::<serde_json::Map<_, _>>());
    }
    // Each capacitor's distance to its pin, and the links past their target, so
    // nothing has to be measured again to judge the result.
    if let Some(caps) = score["decaps"].as_object().filter(|c| !c.is_empty()) {
        report["decap_mean_mm"] = round(&score["decap_mean"]);
        report["decap_mm"] = caps
            .iter()
            .map(|(cap, d)| (cap.clone(), round(&d["mm"])))
            .collect::<serde_json::Map<_, _>>()
            .into();
    }
    if let Some(far) = score["far"].as_array().filter(|f| !f.is_empty()) {
        report["past_target"] = far
            .iter()
            .map(|l| json!({"from": l[0], "to": l[1], "mm": round(&l[2]), "target": l[3]}))
            .collect();
    }
    Ok(Proposal {
        board,
        poses,
        was,
        report,
    })
}

impl Proposal {
    /// The moved footprints, and how many references found no free place.
    fn updates(&self, mut live: Vec<(Value, Value)>) -> Result<(Vec<Value>, usize), String> {
        if live.len() != self.board.part_count() {
            return Err("live footprint count differs from the saved board".into());
        }
        live.sort_by(|a, b| text3(&a.0["reference_field"]).cmp(text3(&b.0["reference_field"])));
        let mut updates = vec![];
        let mut parts = vec![];
        for ((mut raw, _), ((input, &pose), &(was, turned))) in live
            .into_iter()
            .zip(self.board.footprints().zip(&self.poses).zip(&self.was))
        {
            let name = input.name;
            let layer = if input.bottom { "BL_B_Cu" } else { "BL_F_Cu" };
            let angle = raw["orientation"]["value_degrees"].as_f64().unwrap_or(0.);
            let delta = (angle - turned + 180.).rem_euclid(360.) - 180.;
            if name != text3(&raw["reference_field"])
                || input.uuid.is_empty()
                || raw["id"]["value"] != input.uuid
                || raw["layer"] != layer
                || !close(mm(&raw["position"]["x_nm"]), was.0)
                || !close(mm(&raw["position"]["y_nm"]), was.1)
                || !close(delta, 0.)
            {
                return Err(format!(
                    "live footprint {name} differs from the saved board. Refresh and retry"
                ));
            }
            let rot = (pose.angle(input.angle) + 180.).rem_euclid(360.) - 180.;
            parts.extend(reftext::part(&raw, (pose.xy.0, pose.xy.1), rot));
            let anchored = input.xy != was || input.angle != turned;
            if pose == Pose::new(input.xy, 0) && !anchored {
                continue;
            }
            if input.fixed && !anchored || raw["locked"] == "LS_LOCKED" || pose.flip {
                return Err(format!(
                    "refusing to move an anchor, locked part or change sides ({name})"
                ));
            }
            apply("footprint", &mut raw, &json!({"at": pose.xy, "rot": rot}))?;
            updates.push(raw);
        }
        let (a, b) = self.board.bounds();
        let left = reftext::tidy(&parts, &mut updates, [a.0, a.1, b.0, b.1]);
        Ok((updates, left))
    }
}

impl Run<'_> {
    async fn placement_clean(&self) -> Result<(), String> {
        let state = self
            .c
            .call(
                &format!("{C}GetDocumentModifiedState"),
                json!({"document": self.doc}),
            )
            .await?;
        if state["state"] != "DMS_UNMODIFIED" {
            return Err(
                "place_board needs a clean saved board. Resolve any unsaved changes first".into(),
            );
        }
        Ok(())
    }

    pub(super) async fn place_board(&mut self, op: &Value) -> Result<Value, String> {
        let spec = guidance(op)?;
        self.placement_clean().await?;
        let path = self.c.routed(&self.path);
        let pro = super::super::ipc::pro_of(&path);
        let selection = || {
            super::super::coedit::person_now(&pro).unwrap_or_default()["selected"]["items"].clone()
        };
        let selected = selection();
        let bytes = self
            .c
            .saved_board(&self.path)
            .await
            .map_err(|e| format!("read saved board: {e}"))?;
        let deadline = self.deadline;
        let (bytes, proposal) = tokio::task::spawn_blocking(move || {
            let result = solve(&bytes, spec, deadline);
            (bytes, result)
        })
        .await
        .map_err(|e| format!("placement worker failed: {e}"))?;
        let proposal = proposal?;
        // Also check the editor in case its clean document predates an external file change.
        let copper = self
            .c
            .call(
                &format!("{C}GetItems"),
                json!({
                    "header": self.header(&Value::Null),
                    "types": ["KOT_PCB_TRACE", "KOT_PCB_ARC", "KOT_PCB_VIA", "KOT_PCB_ZONE"]
                }),
            )
            .await?;
        if copper["status"].as_str().is_some_and(|s| s != "IRS_OK")
            || copper["items"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|item| item["type"] != "ZT_RULE_AREA")
        {
            return Err("cannot verify an unrouted live board without pours".into());
        }
        let live = self.items("footprint").await?;
        let (updates, crowded) = proposal.updates(live)?;
        let mut out = proposal.report;
        let dry = op["dry_run"] == true;
        out["dry_run"] = json!(dry);
        out["moves"] = json!(updates.len());
        if crowded > 0 {
            out["references_without_room"] = json!(crowded);
        }
        if self
            .c
            .saved_board(&self.path)
            .await
            .map_err(|e| e.to_string())?
            != bytes
        {
            return Err("saved board changed during placement. Refresh and retry".into());
        }
        self.placement_clean().await?;
        if dry {
            out["proposed"] = json!(updates
                .iter()
                .map(|r| row("footprint", r, false))
                .collect::<Vec<_>>());
        } else if !updates.is_empty() {
            if selection() != selected {
                return Err("the person's selection changed during placement. Check their selection before retrying".into());
            }
            // Standalone op. Require one result per move before committing the batch.
            let items: Vec<_> = updates
                .into_iter()
                .map(|r| slim("footprint", r, false))
                .collect();
            self.begin_update().await?;
            let response = self
                .c
                .call(
                    &format!("{C}UpdateItems"),
                    json!({
                        "header": self.header(&Value::Null), "items": items
                    }),
                )
                .await?;
            if let Some(bad) = status_bad(&response, "updated_items") {
                return Err(bad);
            }
            let replies = response["updated_items"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            if response["status"].as_str().is_some_and(|s| s != "IRS_OK")
                || replies.len() != items.len()
            {
                return Err(format!(
                    "KiCad confirmed {} of {} requested moves",
                    replies.len(),
                    items.len()
                ));
            }
            let deferred = replies
                .iter()
                .filter(|r| r["status"]["code"] == "ISC_DEFERRED")
                .count();
            if deferred > 0 {
                self.deferred += deferred;
                out["deferred"] = json!(deferred);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // In-memory snapshots only. A connector is fixed by the model, an IC by
    // KiCad. Both passives start off the board, on opposite faces.
    const BOARD: &str = r#"(kicad_pcb
        (gr_rect (start 0 0)(end 30 20)(layer "Edge.Cuts"))
        (footprint "ic"(uuid "U1")(at 10 10)(layer "F.Cu")(locked yes)(property "Reference" "U1")
          (pad "4" smd rect (at 0 0)(size 1 1)(net "V")))
        (footprint "plug"(uuid "J1")(at 2 10)(layer "F.Cu")(property "Reference" "J1")
          (pad "1" smd rect (at 0 0)(size 1 1)(net "V")))
        (footprint "cap"(uuid "C1")(at 45 10)(layer "F.Cu")(property "Reference" "C1")
          (pad "1" smd rect (at 0 0)(size 0.4 0.4)(net "V")))
        (footprint "r"(uuid "R1")(at 46 10)(layer "B.Cu")(property "Reference" "R1")
          (pad "1" smd rect (at 0 0)(size 0.4 0.4)(net "V"))))"#;

    fn op() -> Value {
        json!({"place_board":{"fixed":["J1"], "decaps":{"C1.1":"U1.4"},
            "near":[["R1.1","J1.1",2.5,2]],"clearance":0.02,"nets":{"V":[0.2,0.5]}}})
    }

    #[test]
    fn guided_placement_requires_anchors_and_guidance_and_refuses_routing() {
        for bad in [
            json!({"place_board":{"fixed":["J1"]}}),
            json!({"place_board":{"near":[["R1.1","J1.1",2,1]]}}),
            json!({"place_board":{"fixed":["J1"],"decaps":{"C1.1":"U1.4"},"allow_flip":true}}),
            json!({"place_board":op()["place_board"],"dry_run":"true"}),
            json!({"place_board":op()["place_board"],"preview":true}),
        ] {
            assert!(batch::validate_ops(&[bad], true, "").is_err());
        }
        assert!(batch::validate_ops(&[op()], false, "").is_err());
        assert!(batch::validate_ops(&[op(), json!({"move":"U1","to":[0,0]})], true, "").is_err());
        for copper in [
            "(segment (start 1 1))",
            "(arc (start 1 1))",
            "(via (at 1 1))",
            "(zone (layer \"F.Cu\"))",
        ] {
            let text = BOARD.replace("(gr_rect", &format!("{copper} (gr_rect"));
            let error = solve(text.as_bytes(), guidance(&op()).unwrap(), Instant::now())
                .err()
                .unwrap();
            assert!(error.contains("unrouted"), "{error}");
        }
    }

    /// A receptacle turns its mouth to the edge it names and stands flush with it; a plain part lies along the edge, a little inside.
    #[test]
    fn a_part_named_to_an_edge_faces_it() {
        let fp = |r: &str, body: &str| format!(r#"(footprint "x"(uuid "{r}")(at 60 60 90)(layer "F.Cu")(property "Reference" "{r}")
            (fp_rect {body} (layer "F.Fab"))(pad "1" smd rect (at -1 0 90)(size 1 1)(net "V"))(pad "2" smd rect (at 1 0 90)(size 1 1)(net "V")))"#);
        let board = format!(r#"(kicad_pcb (gr_rect (start 100 100)(end 140 130)(layer "Edge.Cuts")) {} {} {})"#,
            fp("J1", "(start -3 -1) (end 3 5)"), fp("J2", "(start -3 -1) (end 3 1)"), fp("U1", "(start -3 -6) (end 3 1)"));
        let at = |v: Value| { let (_, e) = anchors(&v).unwrap(); at_edges(board.as_bytes(), &e, (P(100., 100.), P(140., 130.))).unwrap() };
        assert_eq!(at(json!({"J1": "left"}))["J1"], [105., 115., 270.]);
        assert_eq!(at(json!({"J1": "bottom"}))["J1"], [120., 125., 0.]);
        assert_eq!(at(json!({"U1": "right"}))["U1"], [134., 115., 270.]);
        assert_eq!(at(json!({"J2": ["top", 10]}))["J2"], [110., 102.5, 0.]);
        assert_eq!(at(json!({"J2": "left"}))["J2"], [102.5, 115., 90.]);
        let two = at(json!({"J1": "left", "J2": "left"}));
        assert!(two["J1"][1] < two["J2"][1] && two["J1"][1] > 103. && two["J2"][1] < 127., "{two:?}");
    }

    /// The anchors go in with the rest: J1 moves and turns, C1 follows it.
    #[test]
    fn guided_placement_puts_the_anchors_in_place_too() {
        let a = json!({"place_board":{"at":{"J1":[5,4,90]},"fixed":["U1"],"decaps":{"C1.1":"J1.1"}}});
        assert!(guidance(&json!({"place_board":{"at":{"J1":"west"},"decaps":{"C1.1":"J1.1"}}})).is_err());
        assert!(guidance(&json!({"place_board":{"at":{"J1":["left"]},"decaps":{"C1.1":"J1.1"}}})).is_err());
        let editor = Editor::default();
        let out = editor.run_op(a, false);
        // (the stand-in confirms two moves; three are asked for)
        assert!(out.unwrap_err().contains("2 of 3"));
        let log = editor.log.lock().unwrap();
        let items = &log.iter().find(|(cmd, _)| cmd == "UpdateItems").unwrap().1["items"];
        let j1 = items.as_array().unwrap().iter().find(|i| i["id"]["value"] == "J1").unwrap();
        assert_eq!(xy(&j1["position"]), json!([5.0, 4.0]));
        assert_eq!(j1["orientation"]["value_degrees"], 90.0);
        let c1 = items.as_array().unwrap().iter().find(|i| i["id"]["value"] == "C1").unwrap();
        let at = xy(&c1["position"]);
        let (x, y) = (at[0].as_f64().unwrap(), at[1].as_f64().unwrap());
        assert!((x - 5.).hypot(y - 4.) < 2., "{at}");
        for v in [x, y] {
            assert!((v * 10. - (v * 10.).round()).abs() < 1e-6, "{at}");
        }
        // KiCad's own lock still holds against an anchor asked for elsewhere.
        let locked = json!({"place_board":{"at":{"U1":[12,12]},"fixed":["J1"],"decaps":{"C1.1":"U1.4"}}});
        assert!(Editor::default().run_op(locked, false).unwrap_err().contains("locked"));
    }

    #[derive(Default)]
    struct Editor {
        issue: &'static str,
        log: Mutex<Vec<(String, Value)>>,
    }

    impl Call for Editor {
        fn saved_board<'a>(&'a self, _: &'a str) -> BoardRead<'a> {
            Box::pin(async move {
                let mut bytes = BOARD.as_bytes().to_vec();
                if self.issue == "file" && self.called("GetItems") {
                    bytes.push(b' ');
                }
                Ok(bytes)
            })
        }
        fn call<'a>(&'a self, ty: &'a str, msg: Value) -> Fut<'a> {
            Box::pin(async move {
                let cmd = ty.rsplit('.').next().unwrap();
                let stale = self.called("GetItems");
                self.log.lock().unwrap().push((cmd.into(), msg.clone()));
                Ok(match cmd {
                    "GetOpenDocuments" => {
                        json!({"documents":[{"type":"DOCTYPE_PCB","board_filename":"b.kicad_pcb","project":{"name":"b","path":"/p"}}]})
                    }
                    "GetDocumentModifiedState" if self.issue == "dirty" && stale => {
                        json!({"state":"DMS_MODIFIED"})
                    }
                    "GetDocumentModifiedState" => json!({"state":"DMS_UNMODIFIED"}),
                    "GetItems" if msg["types"][0] == "KOT_PCB_FOOTPRINT" => {
                        let fp = |r: &str, x: f64| {
                            json!({
                                "@type": format!("{BT}FootprintInstance"),"id":{"value":r},
                                "position": to_xy(x,10.), "layer": if r=="R1" {"BL_B_Cu"} else {"BL_F_Cu"},
                                "reference_field":{"text":{"text":{"text":r}}},
                                "locked":if r=="U1" || (self.issue=="locked" && r=="C1") {"LS_LOCKED"} else {"LS_UNLOCKED"}
                            })
                        };
                        let mut cap = fp("C1", 45.);
                        if self.issue == "identity" {
                            cap["id"]["value"] = json!("changed");
                        }
                        if self.issue == "pose" {
                            cap["position"] = to_xy(44., 10.);
                        }
                        json!({"items":[fp("U1",10.),fp("J1",2.),cap,fp("R1",46.)]})
                    }
                    "GetItems" if self.issue == "routed" => json!({"items":[{"net":{"name":"V"}}]}),
                    "GetItems" => json!({"items":[]}),
                    "BeginCommit" => json!({"id":{"value":"edit"}}),
                    "UpdateItems" if self.issue == "partial" => {
                        json!({"updated_items":[{"status":{"code":"ISC_OK"}}]})
                    }
                    "UpdateItems" => {
                        json!({"updated_items":[{"status":{"code":"ISC_OK"}},{"status":{"code":"ISC_OK"}}]})
                    }
                    "EndCommit" | "SaveDocument" => json!({}),
                    _ => return Err(format!("unexpected command {cmd}")),
                })
            })
        }
    }

    impl Editor {
        fn called(&self, cmd: &str) -> bool {
            self.log.lock().unwrap().iter().any(|(name, _)| name == cmd)
        }
        fn run(&self, dry: bool) -> Result<Value, String> {
            self.run_op(op(), dry)
        }
        fn run_op(&self, mut op: Value, dry: bool) -> Result<Value, String> {
            op["dry_run"] = json!(dry);
            let a = json!({"ops":[op]});
            assert_eq!(writes(&a["ops"]), !dry);
            tokio::runtime::Builder::new_current_thread()
                .enable_time()
                .build()
                .unwrap()
                .block_on(run(self, "/p/b.kicad_pcb", &a))
        }
    }

    #[test]
    fn guided_placement_previews_and_commits_only_movable_parts_once() {
        let preview = Editor::default();
        let out = preview.run(true).unwrap();
        let result = &out["results"][0];
        assert_eq!(result["moves"], 2);
        assert_eq!(result["fixed"], 2);
        assert_eq!(result["strict_geometry_pass"], true);
        assert!(!preview.called("BeginCommit") && !preview.called("SaveDocument"));
        let apply = Editor::default();
        let applied = apply.run(false).unwrap();
        assert_eq!(applied["results"][0]["engine"], "bp-placement");
        let log = apply.log.lock().unwrap();
        let writes: Vec<_> = log
            .iter()
            .filter(|(cmd, _)| !cmd.starts_with("Get"))
            .map(|(cmd, _)| cmd.as_str())
            .collect();
        assert_eq!(
            writes,
            ["BeginCommit", "UpdateItems", "EndCommit", "SaveDocument"]
        );
        let items = &log.iter().find(|(cmd, _)| cmd == "UpdateItems").unwrap().1["items"];
        assert_eq!(items.as_array().unwrap().len(), 2);
        for (i, (name, layer)) in [("C1", "BL_F_Cu"), ("R1", "BL_B_Cu")]
            .into_iter()
            .enumerate()
        {
            assert_eq!(items[i]["id"]["value"], name);
            assert_eq!(items[i]["layer"], layer);
            assert_eq!(xy(&items[i]["position"]), result["proposed"][i]["at"]);
        }
    }

    #[test]
    fn guided_placement_rejects_stale_or_locked_inputs_and_rolls_back_partial_updates() {
        for issue in [
            "pose", "identity", "locked", "file", "dirty", "routed", "partial",
        ] {
            let editor = Editor {
                issue,
                ..Default::default()
            };
            let error = editor.run(false).unwrap_err();
            assert!(!editor.called("SaveDocument"), "{issue}: {error}");
            assert_eq!(
                editor.called("BeginCommit"),
                issue == "partial",
                "{issue}: {error}"
            );
            if issue == "partial" {
                assert!(editor
                    .log
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|(cmd, msg)| cmd == "EndCommit" && msg["action"] == "CMA_DROP"));
            }
        }
    }
}
