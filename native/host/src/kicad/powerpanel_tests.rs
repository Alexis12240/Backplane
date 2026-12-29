use super::*;
use crate::{hub::Cfg, presenter::Canned};

/// Pads A.1 and B.1 on net P, 100 mm apart on 1 oz copper, joined by a track `w` mm wide (none at 0), and a part U1 off to the side.
fn pcb(w: f64) -> String {
    let pad = |r: &str, x: f64| format!("(footprint \"x\" (layer \"F.Cu\") (at {x} 0) (property \"Reference\" \"{r}\") (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"P\")))");
    let track = if w > 0.0 { format!("(segment (start 0 0) (end 100 0) (width {w}) (layer \"F.Cu\") (net \"P\"))") } else { String::new() };
    format!("(kicad_pcb (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (setup (stackup (layer \"F.Cu\" (type \"copper\") (thickness 0.035)) (layer \"dielectric 1\" (type \"core\") (thickness 1.51)) (layer \"B.Cu\" (type \"copper\") (thickness 0.035)))) {} {} {track} (footprint \"x\" (layer \"F.Cu\") (at 50 50) (property \"Reference\" \"U1\")))", pad("A", 0.0), pad("B", 100.0))
}
fn q(net: &str) -> Value { json!({"net": net, "source": "A.1", "loads": [{"pad": "B.1", "amps": 1.0}], "copper_c": 20.0, "plating_um": 20.0}) }
fn solved(load: f64) -> Value {
    json!({"status": "computed", "loads": [{"pad": "B.1", "amps": 1.0, "drop_mv": 3.0}, {"pad": "C.1", "amps": 0.5, "drop_mv": 9.0}], "loss_w": 0.1, "warnings": [],
        "most_loaded": {"what": "track", "amps": load, "limit_amps": 1.0, "loss_w": 0.1}, "over_limit": u64::from(load > 1.0)})
}

#[test] fn power_keeps_the_last_question_of_each_net() {
    let mut a = keep(Of::Nets, vec![], &q("P")); a = keep(Of::Nets, a, &q("GND"));
    let mut again = q("P"); again["source"] = json!("J1.1");
    a = keep(Of::Nets, a, &again);
    assert_eq!(a, [q("GND"), again]);
    for i in 0..MAX_NETS { a = keep(Of::Nets, a, &q(&format!("N{i}"))) }
    assert_eq!((a.len(), a[0]["net"].as_str()), (MAX_NETS, Some("N0")), "the oldest go");
    // a kept question is one the tool takes again
    let k = copper::ask(&q("P")).unwrap(); assert_eq!(kept(&k), q("P"));
}
#[test] fn power_a_row_leads_with_the_worst_load() {
    let r = row(&q("P"), &Ok(solved(0.5)));
    assert_eq!((r["drop_mv"].as_f64(), r["worst"].as_str(), r["load"].as_f64(), r["tone"].as_str()), (Some(9.0), Some("C.1"), Some(0.5), Some("")));
    assert_eq!(row(&q("P"), &Ok(solved(1.5)))["tone"], "warn");
    let n = row(&q("P"), &Ok(json!({"status": "not_computed", "reason": "a plane", "warnings": []})));
    assert_eq!((n["tone"].as_str(), n["reason"].as_str()), (Some("faint"), Some("a plane"))); assert!(n["drop_mv"].is_null() && n["loss_w"].is_null(), "no number");
    assert_eq!(row(&q("P"), &Err("cut".into()))["tone"], "bad");
}
#[test] fn power_what_needs_the_person_is_first_and_counted() {
    let rows = vec![row(&q("plane"), &Ok(json!({"status": "not_computed", "reason": "", "warnings": []}))), row(&q("fine"), &Ok(solved(0.2))), row(&q("hot"), &Ok(solved(2.0))), row(&q("cut"), &Err("cut".into()))];
    let d = data("/b.kicad_pcb", rows.clone(), vec![], vec![]);
    assert_eq!(d["rows"].as_array().unwrap().iter().map(|r| r["net"].as_str().unwrap()).collect::<Vec<_>>(), ["cut", "hot", "fine", "plane"]);
    assert_eq!(d["badge"], json!({"n": 2, "tone": "bad"}));
    assert_eq!(data("", rows[..2].to_vec(), vec![], vec![])["badge"], json!({"n": 0, "tone": ""}));
}
#[test] fn power_the_published_value_is_bounded() {
    let mut big = solved(0.5);
    big["warnings"] = json!(vec!["w".repeat(400); 9]);
    big["loads"] = json!((0..30).map(|i| json!({"pad": format!("U{i}.{}", "9".repeat(100)), "amps": 1.0, "drop_mv": i})).collect::<Vec<_>>());
    let rows: Vec<Value> = (0..MAX_NETS).map(|i| row(&q(&format!("{i}{}", "n".repeat(190))), &Ok(big.clone()))).collect();
    let d = data("/b.kicad_pcb", rows.clone(), vec![], vec![]);
    assert!(d.to_string().len() <= MAX_BYTES); assert_eq!(d["more"], 0, "the rows are kept, their lists shortened");
    assert_eq!((d["rows"][0]["loads"].as_array().unwrap().len(), d["rows"][0]["more_loads"].as_u64()), (1, Some(29)));
    let huge: Vec<Value> = rows.into_iter().map(|mut r| { r["reason"] = json!("x".repeat(4000)); r }).collect();
    let d = data("", huge, vec![], vec![]); let left = d["rows"].as_array().unwrap().len();
    assert!(d.to_string().len() <= MAX_BYTES && left > 0); assert_eq!(d["more"], MAX_NETS - left);
}
fn hot(part: &str, tj: f64, over: &str) -> Value { heat_row(&json!({"ref": part}), &Ok(json!({"status": "estimated", "junction_c": tj, "over_limit": over}))) }
#[test] fn power_a_part_without_a_number_says_which_and_asks_for_it() {
    let q = json!({"ref": "U1", "watts": 0.8});
    let b = extract::pcb(pcb(1.0).as_bytes()).unwrap();
    let r = heat_row(&q, &heat::ask(&q).and_then(|k| heat::answer(&b, &k)));
    assert_eq!((&r["status"], &r["tone"], &r["missing"], &r["watts"]), (&json!("missing_data"), &json!("faint"), &json!(["ambient", "resistance"]), &json!(0.8)));
    assert!(r["junction_c"].is_null(), "no number");
    let ask = r["ask"].as_str().unwrap(); assert!(ask.contains("ambient_c") && ask.contains("rth_k_w") && !ask.contains("(watts)"), "{ask}");
    let gone = json!({"ref": "U9"}); assert_eq!(heat_row(&gone, &heat::ask(&gone).and_then(|k| heat::answer(&b, &k)))["tone"], "bad");
    assert!(hot("U1", 60.0, "no")["ask"].is_null());
}
#[test] fn power_parts_over_their_limit_are_first_and_counted() {
    let missing = heat_row(&json!({"ref": "U5"}), &Ok(json!({"status": "missing_data", "missing": [{"id": "power"}]})));
    let parts = vec![missing, hot("U1", 60.0, "no"), hot("U2", 90.0, "unknown"), hot("U3", 80.0, "maybe"), hot("U4", 140.0, "yes")];
    let d = data("/b.kicad_pcb", vec![row(&q("over"), &Ok(solved(2.0)))], parts.clone(), vec![]);
    assert_eq!(d["heat"]["rows"].as_array().unwrap().iter().map(|r| r["ref"].as_str().unwrap()).collect::<Vec<_>>(), ["U4", "U3", "U2", "U1", "U5"]);
    assert_eq!(d["badge"], json!({"n": 3, "tone": "warn"}), "one net and two parts");
    let long: Vec<Value> = (0..MAX_NETS).map(|i| { let mut r = hot(&format!("U{i}"), 60.0, "no"); r["watts_from"] = json!("\u{1}".repeat(160)); r["rth_from"] = r["watts_from"].clone(); r }).collect();
    let nets = (0..MAX_NETS).map(|i| { let mut r = row(&q(&format!("N{i}")), &Ok(solved(0.5))); r["reason"] = json!("x".repeat(4000)); r }).collect();
    let d = data("", nets, long, vec![]); let left = d["heat"]["rows"].as_array().unwrap().len();
    assert!(d.to_string().len() <= MAX_BYTES && left > 0 && !d["rows"].as_array().unwrap().is_empty()); assert_eq!(d["heat"]["more"], MAX_NETS - left);
}
#[test] fn power_a_save_is_read_once_it_has_rested() {
    let mut s = Shown { at: 0, seen: "1".into(), done: "1|[]".into() };
    assert!(!due(&mut s, "1"), "published already");
    assert!(!due(&mut s, "2"), "just saved"); assert!(due(&mut s, "2")); assert!(due(&mut s, "2"), "until it is published");
    s.done = "2|[]".into(); assert!(!due(&mut s, "2"));
    assert!(!due(&mut s, "") && !due(&mut s, ""), "no board");
}

/// The panel's value once `ok` holds of it.
async fn panel(hub: &Arc<Hub>, pro: &str, ok: impl Fn(&Value) -> bool) -> Value {
    let key = mgmt::data_key("power", pro); let mut last = Value::Null;
    for _ in 0..400 {
        if let Some(v) = hub.info_now()[&key].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()) { if ok(&v) { return v } last = v; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the panel never said it; last: {last}")
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)] async fn power_a_question_is_a_row_that_follows_the_board() {
    let (home, d) = (crate::plat::tmp::dir("power-home"), crate::plat::tmp::dir("power-proj"));
    let cfg = Cfg { home: home.to_path_buf(), version: "0".into(), commit: "c".into(), listen: "127.0.0.1:0".into(), os: "linux".into(), arch: "x64".into() };
    let hub = Hub::start(cfg, Arc::new(Canned { reply: json!({}) })).await.unwrap();
    let file = |n: &str| d.join(n).to_string_lossy().into_owned();
    std::fs::write(file("b.kicad_pcb"), pcb(1.0)).unwrap(); std::fs::write(file("b.kicad_pro"), "{}").unwrap();
    hub.commit(&json!({"$":"ProjectCreated","id":"p1","title":"P","root":d.to_string_lossy(),"at":1})).await.unwrap();
    let pro = embed::resolve_pro_apart(&file("b.kicad_pcb")).await.unwrap();
    start(&hub); mgmt::Panel::watch(&PowerPanel, &hub, &pro);
    assert_eq!(panel(&hub, &pro, |_| true).await["rows"], json!([]), "nothing asked yet");

    let mut a = q("P"); a["path"] = json!(file("b.kicad_pcb"));
    let mut what_if = a.clone(); what_if["keep"] = json!(false);
    let (ok, v) = tool(&hub, &what_if).await; assert!(ok && v["panel"].is_null(), "{v}"); assert!(load(&home, &pro, Of::Nets).is_empty());
    let mut wrong = a.clone(); wrong["net"] = json!("NO"); assert!(!tool(&hub, &wrong).await.0); assert!(load(&home, &pro, Of::Nets).is_empty(), "an error is not kept");
    let (ok, v) = tool(&hub, &a).await; assert!(ok, "{v}"); assert!(v["panel"].is_string());
    let first = panel(&hub, &pro, |v| v["rows"][0]["net"] == "P").await;
    assert_eq!(first["rows"][0]["drop_mv"], v["loads"][0]["drop_mv"], "the tool's own number");

    // a part asked about is a row beside the net's, also with a number missing, and goes on its own
    let heat = json!({"path": file("b.kicad_pcb"), "ref": "U1", "watts": 0.8, "ambient_c": 30});
    let (ok, v) = heat_tool(&hub, &heat).await; assert!(ok && v["panel"].is_string(), "{v}");
    let two = panel(&hub, &pro, |v| v["heat"]["rows"][0]["status"] == "missing_data").await; assert_eq!(two["rows"], first["rows"], "the nets are kept");
    let mut all = heat.clone(); all["rth_k_w"] = json!(45); assert!(heat_tool(&hub, &all).await.0);
    let done = panel(&hub, &pro, |v| v["heat"]["rows"][0]["status"] == "estimated").await["heat"]["rows"].clone();
    assert_eq!((done.as_array().unwrap().len(), done[0]["junction_c"].as_f64()), (1, Some(66.0)));
    // the net's loss warms the whole board, whose map needs no net; U1 has no pad on this board, so its watts are named as left out
    let warm = panel(&hub, &pro, |v| v["thermal"]["status"] == "estimated").await["thermal"].clone();
    let lost = first["rows"][0]["loss_w"].as_f64().unwrap();
    assert!((warm["in_w"].as_f64().unwrap() - lost).abs() < 2e-3 && warm["left_out"] == json!(["U1"]) && warm["balance_pct"].as_f64().unwrap() < 1.0, "{warm}");
    let m = PowerRpc.call(&hub, &Caller { gen: "g".into(), client: 1 }, &json!(1), "mgmt.power.map", &json!({"project": pro, "kind": "temperature"})).await.remove(0)["result"].clone();
    assert_eq!((m["net"].as_str(), m["kind"].as_str(), &m["peak"]), (Some(""), Some("temperature"), &warm["hottest_c"]), "{m}");
    let film = PowerRpc.call(&hub, &Caller { gen: "g".into(), client: 1 }, &json!(1), "mgmt.power.film", &json!({"project": pro})).await.remove(0)["result"].clone();
    assert_eq!((film["status"].as_str(), film["at"][0].as_f64(), film["hottest"][0].as_f64()), (Some("estimated"), Some(0.0), Some(30.0)), "{film}");
    let one = |m: &'static str| { let (hub, pro) = (hub.clone(), pro.clone()); async move { PowerRpc.call(&hub, &Caller { gen: "g".into(), client: 1 }, &json!(1), m, &json!({"project": pro, "ref": "U1"})).await.remove(0) } };
    let lit = one("mgmt.power.show").await; assert!(lit["result"]["probe"].as_str().is_some_and(|p| p.contains("ref=U1")), "{lit}");
    assert_eq!(one("mgmt.power.forget").await["ok"], true);
    let first = panel(&hub, &pro, |v| v["heat"]["rows"] == json!([])).await; assert_eq!(first["rows"].as_array().unwrap().len(), 1);
    assert_eq!(first["thermal"], json!({"status": "missing_data", "missing": ["ambient"]}), "no part says how hot the air is");

    // a half-written board changes nothing; the track half as wide loses twice the volts; cut, the row says so
    let drop = first["rows"][0]["drop_mv"].as_f64().unwrap();
    std::fs::write(file("b.kicad_pcb"), &pcb(0.5)[..200]).unwrap(); tokio::time::sleep(LOOK * 3).await;
    assert_eq!(panel(&hub, &pro, |_| true).await, first);
    std::fs::write(file("b.kicad_pcb"), pcb(0.5)).unwrap();
    let call = |m: &'static str, p: Value| { let hub = hub.clone(); async move { PowerRpc.call(&hub, &Caller { gen: "g".into(), client: 1 }, &json!(1), m, &p).await.remove(0) } };
    let thin = panel(&hub, &pro, |v| v["rows"][0]["drop_mv"].as_f64().is_some_and(|x| x > drop * 1.5)).await;
    assert!((thin["rows"][0]["drop_mv"].as_f64().unwrap() / drop - 2.0).abs() < 1e-4, "{thin}");
    // its maps are of the board as saved, and come with the numbers
    for (kind, peak) in [("voltage", thin["rows"][0]["drop_mv"].as_f64().unwrap() / 1000.0), ("current", 1.0 / (0.5 * 0.035))] {
        let m = call("mgmt.power.map", json!({"project": pro, "net": "P", "kind": kind})).await["result"].clone();
        assert!((m["peak"].as_f64().unwrap() / peak - 1.0).abs() < 1e-3, "{m}"); assert_eq!((m["net"].as_str(), m["kind"].as_str(), m["layers"][0]["name"].as_str()), (Some("P"), Some(kind), Some("F.Cu")));
    }
    assert_eq!(call("mgmt.power.map", json!({"project": pro, "net": "P", "kind": "heat"})).await["ok"], false);
    std::fs::write(file("b.kicad_pcb"), pcb(0.0)).unwrap();
    assert_eq!(panel(&hub, &pro, |v| v["rows"][0]["status"] == "error").await["badge"]["tone"], "bad");

    assert_eq!(call("mgmt.power.map", json!({"project": pro, "net": "P", "kind": "voltage"})).await["ok"], false, "a cut net has none");

    // a press lights the net in the viewers: the board probe names it
    let lit = call("mgmt.power.show", json!({"project": pro, "net": "P"})).await;
    assert_eq!(lit["ok"], true, "{lit}");
    let probe = lit["result"]["probe"].as_str().unwrap().to_string(); assert!(probe.contains("net=P"), "{probe}");
    assert_eq!(hub.setting(&xprobe::probe_keys(&[d.to_string_lossy().into_owned()], &file("b.kicad_pcb"))[0]).await, Some(probe), "the viewers' probe is set");
    assert_eq!(call("mgmt.power.show", json!({"project": "/nowhere/x.kicad_pro", "net": "P"})).await["ok"], false);
    assert_eq!(call("mgmt.power.forget", json!({"project": pro, "net": "P"})).await["ok"], true);
    assert_eq!(panel(&hub, &pro, |v| v["rows"] == json!([])).await["badge"]["n"], 0);
}

#[test] fn power_a_question_worked_out_on_this_board_is_not_asked_again() {
    let q = json!({"net": "P", "source": "J1.1", "loads": [{"pad": "U1.4", "amps": 1.0}], "copper_c": 20.0, "plating_um": 20.0});
    let had: Made = [(q.to_string(), Answered { net: "P".into(), row: json!({"net": "P"}), maps: None, spots: Arc::default() })].into();
    let again = answers("/no/board", &[q.clone()], &had).expect("the board is not read for it");
    assert_eq!(again[&q.to_string()].row, json!({"net": "P"}));
    assert!(answers("/no/board", &[], &had).unwrap().is_empty(), "a question dropped is let go");
    let mut other = q; other["loads"][0]["amps"] = json!(2.0);
    assert!(answers("/no/board", &[other], &had).is_none(), "other amps are another question");
}
