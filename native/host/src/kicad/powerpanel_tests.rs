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
    let d = data("/b.kicad_pcb", rows.clone(), vec![], vec![], &[], &Value::Null);
    assert_eq!(d["rows"].as_array().unwrap().iter().map(|r| r["net"].as_str().unwrap()).collect::<Vec<_>>(), ["cut", "hot", "fine", "plane"]);
    assert_eq!(d["badge"], json!({"n": 2, "tone": "bad"}));
    assert_eq!(data("", rows[..2].to_vec(), vec![], vec![], &[], &Value::Null)["badge"], json!({"n": 0, "tone": ""}));
}
#[test] fn power_the_panel_offers_what_there_is_to_see_and_asks_for_the_rest() {
    let pick = |v: &Value| starts(v, &[]).as_array().unwrap().iter().map(|s| format!("{} {} {}", s["id"].as_str().unwrap(), s["state"].as_str().unwrap(), s["case"].as_str().or(s["net"].as_str()).or(s["ask"].as_str()).unwrap_or("-"))).collect::<Vec<_>>();
    assert_eq!(pick(&json!({"rows": [], "cases": {"rows": []}, "thermal": null})), ["live ask live", "run ask run", "fault ask cases", "voltage ask nets", "current ask nets", "heat ask heat", "film ask heat"]);
    // the nets come before the cases: a net stands in, and the fault says it is on its way
    let mut v = json!({"rows": [{"net": "A", "status": "error"}, {"net": "VCC", "status": "computed"}], "cases": {"rows": [], "working": 2}, "thermal": {"status": "missing_data"}});
    assert_eq!(pick(&v), ["live ask live", "run working -", "fault working -", "voltage ready VCC", "current ready VCC", "heat ask heat", "film ask heat"]);
    v["cases"] = json!({"rows": [{"case": "Fine", "base": true}, {"case": "Open", "past": 0}, {"case": "Short", "past": 3}, {"case": "Reversed", "past": 3}]});
    v["thermal"] = json!({"status": "estimated", "hottest_c": 157.2, "risks": [{"ref": "U3"}]});
    assert_eq!(pick(&v), ["live ask live", "run ask run", "fault ready Short", "voltage ready Fine", "current ready Fine", "heat ready -", "film ready -"]);
    assert_eq!((&starts(&v, &[])[5]["c"], &starts(&v, &[])[5]["tone"]), (&json!(157.2), &json!("warn")));
    v["cases"]["rows"][3]["run"] = json!({"seconds": 2.0});
    assert_eq!(pick(&v)[1], "run ready Reversed");
    // the parts a hand works are known before any number is: the healthy circuit first
    let hand = |name: &str, fault: Value| json!({"case": name, "fault": fault, "live": {"acts": [{"ref": "SW1", "does": "press"}]}});
    let live = starts(&json!({"cases": {"rows": [], "working": 2}}), &[hand("Short", json!(["C1"])), hand("Fine", json!([]))])[0].clone();
    assert_eq!((&live["state"], &live["case"], &live["acts"][0]["ref"]), (&json!("ready"), &json!("Fine"), &json!("SW1")));
}
#[test] fn power_the_work_waits_for_its_turn_but_not_for_ever() {
    let (mut since, most) = (None, Duration::from_secs(60));
    assert!(held(&mut since, true, most) && held(&mut since, true, most), "while a board is being prepared");
    since = std::time::Instant::now().checked_sub(most);
    if since.is_some() { assert!(!held(&mut since, true, most) && !held(&mut since, true, most), "a preparation that hangs costs it once") }
    assert!(!held(&mut since, false, most) && since.is_none(), "and the next one is waited for again");
}
#[test] fn power_the_published_value_is_bounded() {
    let mut big = solved(0.5);
    big["warnings"] = json!(vec!["w".repeat(400); 9]);
    big["loads"] = json!((0..30).map(|i| json!({"pad": format!("U{i}.{}", "9".repeat(100)), "amps": 1.0, "drop_mv": i})).collect::<Vec<_>>());
    let rows: Vec<Value> = (0..MAX_NETS).map(|i| row(&q(&format!("{i}{}", "n".repeat(190))), &Ok(big.clone()))).collect();
    let d = data("/b.kicad_pcb", rows.clone(), vec![], vec![], &[], &Value::Null);
    assert!(d.to_string().len() <= MAX_BYTES); assert_eq!(d["more"], 0, "the rows are kept, their lists shortened");
    assert_eq!((d["rows"][0]["loads"].as_array().unwrap().len(), d["rows"][0]["more_loads"].as_u64()), (1, Some(29)));
    let huge: Vec<Value> = rows.into_iter().map(|mut r| { r["reason"] = json!("x".repeat(4000)); r }).collect();
    let d = data("", huge, vec![], vec![], &[], &Value::Null); let left = d["rows"].as_array().unwrap().len();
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
    let d = data("/b.kicad_pcb", vec![row(&q("over"), &Ok(solved(2.0)))], parts.clone(), vec![], &[], &Value::Null);
    assert_eq!(d["heat"]["rows"].as_array().unwrap().iter().map(|r| r["ref"].as_str().unwrap()).collect::<Vec<_>>(), ["U4", "U3", "U2", "U1", "U5"]);
    assert_eq!(d["badge"], json!({"n": 3, "tone": "warn"}), "one net and two parts");
    let long: Vec<Value> = (0..MAX_NETS).map(|i| { let mut r = hot(&format!("U{i}"), 60.0, "no"); r["watts_from"] = json!("\u{1}".repeat(160)); r["rth_from"] = r["watts_from"].clone(); r }).collect();
    let nets = (0..MAX_NETS).map(|i| { let mut r = row(&q(&format!("N{i}")), &Ok(solved(0.5))); r["reason"] = json!("x".repeat(4000)); r }).collect();
    let d = data("", nets, long, vec![], &[], &Value::Null); let left = d["heat"]["rows"].as_array().unwrap().len();
    assert!(d.to_string().len() <= MAX_BYTES && left > 0 && !d["rows"].as_array().unwrap().is_empty()); assert_eq!(d["heat"]["more"], MAX_NETS - left);
}
#[test] fn power_a_row_beside_another_version_says_what_changed() {
    let r = |drop: f64, loss: f64, load: f64| { let mut v = solved(load); v["loads"][1]["drop_mv"] = json!(drop); v["loss_w"] = json!(loss); row(&q("P"), &Ok(v)) };
    let c = |now: &Value, old: &Value| beside(now.clone(), old)["change"].clone();
    let old = r(9.0, 0.1, 0.5);
    assert_eq!(c(&r(12.0, 0.2, 0.75), &old), json!({"drop_mv": 3.0, "loss_w": 0.1, "load": 0.25, "tone": "warn"}));
    assert_eq!(c(&r(6.0, 0.1, 0.5), &old), json!({"drop_mv": -3.0, "loss_w": 0.0, "load": 0.0, "tone": "ok"}));
    assert_eq!(c(&r(6.0, 0.2, 0.5), &old)["tone"], "", "better in one, worse in another");
    assert_eq!(c(&r(9.001, 0.1, 0.5), &old), json!({"drop_mv": 0.0, "loss_w": 0.0, "load": 0.0, "tone": ""}), "under the digits shown");
    let b = beside(r(12.0, 0.2, 0.75), &old);
    assert_eq!((b["was"]["drop_mv"].as_f64(), b["loads"][0]["was_mv"].as_f64(), b["loads"][1]["was_mv"].as_f64()), (Some(9.0), Some(9.0), Some(3.0)), "each load by its pad");
    // a side without numbers has no difference, and says why
    let cut = row(&q("P"), &Err("no pad B.1".into()));
    for (now, old) in [(&old, &cut), (&cut, &old)] { let b = beside(now.clone(), old); assert!(b["change"].is_null()); assert_eq!(b["was"]["status"], old["status"]) }
    assert_eq!(beside(old.clone(), &cut)["was"]["reason"], "no pad B.1");
    let v = json!({"rev": "x", "label": "First", "at": 1});
    let rows = [beside(r(12.0, 0.2, 0.75), &old), beside(old.clone(), &old), beside(old.clone(), &cut)];
    assert_eq!(against(&v, &rows, true), json!({"rev": "x", "label": "First", "at": 1, "worse": 1, "better": 0}));
    assert!(against(&v, &[], false)["error"].is_string()); assert!(against(&Value::Null, &rows, true).is_null());
}
#[test] fn power_versions_are_the_commits_git_lists() {
    let (a, b) = ("a".repeat(40), "b".repeat(64));
    let v = read_versions(&format!("{a}\t1700000000\tWider\ttrack\nwarning: something\n{b}\t5\t{}\n--all\t5\tx\n", "é".repeat(300)));
    assert_eq!(v[0], json!({"rev": a, "at": 1700000000, "label": "Wider\ttrack"}));
    assert_eq!((v.len(), v[1]["label"].as_str().unwrap().chars().count()), (2, MAX_LABEL));
}
#[test] fn power_a_save_is_read_once_it_has_rested() {
    let mut s = Shown { seen: "1".into(), done: "1|[]".into(), ..Default::default() };
    assert!(!due(&mut s, "1"), "published already");
    assert!(!due(&mut s, "2"), "just saved"); assert!(due(&mut s, "2")); assert!(due(&mut s, "2"), "until it is published");
    s.done = "2|[]".into(); assert!(!due(&mut s, "2"));
    assert!(!due(&mut s, "") && !due(&mut s, ""), "no board");
}

/// The projects shown are the process's, not a hub's: of two tests at once, one's watch would publish the other's panel on its own hub.
static ONE_HUB: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// The panel's value once `ok` holds of it.
async fn panel(hub: &Arc<Hub>, pro: &str, ok: impl Fn(&Value) -> bool) -> Value {
    let key = mgmt::data_key("power", pro); let mut last = Value::Null;
    for _ in 0..1200 {
        if let Some(v) = hub.info_now()[&key].as_str().and_then(|t| serde_json::from_str::<Value>(t).ok()) { if ok(&v) { return v } last = v; }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the panel never said it; last: {last}")
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)] async fn power_a_question_is_a_row_that_follows_the_board() {
    let _one = ONE_HUB.lock().await;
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
#[tokio::test(flavor = "multi_thread", worker_threads = 2)] async fn power_the_same_loads_on_an_earlier_version() {
    let _one = ONE_HUB.lock().await;
    let (home, d) = (crate::plat::tmp::dir("power-home"), crate::plat::tmp::dir("power-git"));
    let cfg = Cfg { home: home.to_path_buf(), version: "0".into(), commit: "c".into(), listen: "127.0.0.1:0".into(), os: "linux".into(), arch: "x64".into() };
    let hub = Hub::start(cfg, Arc::new(Canned { reply: json!({}) })).await.unwrap();
    let sub = d.join("hw [a]"); std::fs::create_dir(&sub).unwrap(); // the board is below the repository's top, in a folder git could take for a pattern
    let file = |n: &str| sub.join(n).to_string_lossy().into_owned();
    let top = d.to_string_lossy().into_owned();
    let who = [("GIT_AUTHOR_NAME", "t"), ("GIT_AUTHOR_EMAIL", "t@t"), ("GIT_COMMITTER_NAME", "t"), ("GIT_COMMITTER_EMAIL", "t@t")];
    let g = |a: &'static [&'static str]| { let top = top.clone(); async move { let r = git::proc("git", a, &top, &who).await; assert_eq!(r.code, 0, "{}", r.out) } };
    std::fs::write(file("b.kicad_pro"), "{}").unwrap(); std::fs::write(file("b.kicad_pcb"), pcb(1.0)).unwrap();
    g(&["init", "-q"]).await; g(&["add", "."]).await; g(&["commit", "-qm", "Wide track"]).await;
    std::fs::write(file("b.kicad_pcb"), pcb(0.0)).unwrap(); g(&["commit", "-qam", "No track"]).await;
    std::fs::write(d.join("other"), "x").unwrap(); g(&["add", "."]).await; g(&["commit", "-qm", "Not the board"]).await;
    std::fs::write(file("b.kicad_pcb"), pcb(0.5)).unwrap();
    hub.commit(&json!({"$":"ProjectCreated","id":"p1","title":"P","root":sub.to_string_lossy(),"at":1})).await.unwrap();
    let pro = embed::resolve_pro_apart(&file("b.kicad_pcb")).await.unwrap();
    start(&hub); mgmt::Panel::watch(&PowerPanel, &hub, &pro);
    let mut a = q("P"); a["path"] = json!(file("b.kicad_pcb"));
    assert!(tool(&hub, &a).await.0);
    let v = panel(&hub, &pro, |v| v["rows"][0]["net"] == "P").await;
    assert!(v["against"].is_null() && v["rows"][0]["was"].is_null(), "{v}");
    let list = v["versions"].as_array().unwrap().clone();
    assert_eq!(list.iter().map(|v| v["label"].as_str().unwrap()).collect::<Vec<_>>(), ["No track", "Wide track"], "the board's own commits");
    let compare = |rev: Value| { let (hub, pro) = (hub.clone(), pro.clone()); async move { PowerRpc.call(&hub, &Caller { gen: "g".into(), client: 1 }, &json!(1), "mgmt.power.compare", &json!({"project": pro, "rev": rev})).await.remove(0)["ok"] == true } };
    // the track half as wide as in the first version: twice the volts and the watts, for the same ampere
    assert!(compare(list[1]["rev"].clone()).await);
    let v = panel(&hub, &pro, |v| v["against"]["label"] == "Wide track").await; let r = &v["rows"][0];
    let n = |v: &Value| v.as_f64().unwrap();
    assert!((n(&r["drop_mv"]) / n(&r["was"]["drop_mv"]) - 2.0).abs() < 1e-4 && (n(&r["loss_w"]) / n(&r["was"]["loss_w"]) - 2.0).abs() < 1e-4, "{r}");
    assert!((n(&r["change"]["drop_mv"]) - n(&r["was"]["drop_mv"])).abs() < 1e-3); assert_eq!(r["loads"][0]["was_mv"], r["was"]["drop_mv"]);
    assert_eq!((n(&v["against"]["worse"]), n(&v["against"]["better"])), (1.0, 0.0));
    // a save moves this version's side only
    std::fs::write(file("b.kicad_pcb"), pcb(1.0)).unwrap();
    assert_eq!(panel(&hub, &pro, |v| v["rows"][0]["change"]["drop_mv"] == 0.0).await["rows"][0]["was"], r["was"]);
    // the version whose copper was cut has no number to compare
    assert!(compare(list[0]["rev"].clone()).await);
    let v = panel(&hub, &pro, |v| v["against"]["label"] == "No track").await;
    assert_eq!(v["rows"][0]["was"]["status"], "error"); assert!(v["rows"][0]["change"].is_null() && v["rows"][0]["status"] == "computed");
    // another net kept, or a part, leaves the version compared with as it was
    change(&home, &pro, Of::Parts, |mut l| { l.push(json!({"ref": "U1"})); l }).unwrap(); assert_eq!(all_kept(&home, &pro)["against"]["label"], "No track");
    for bad in [json!("HEAD"), json!("--all"), json!("c".repeat(40)), Value::Null] { assert!(!compare(bad).await) }
    assert!(compare(json!("")).await);
    assert!(panel(&hub, &pro, |v| v["against"].is_null()).await["rows"][0]["was"].is_null());
}
#[test] fn power_what_a_hand_can_touch_goes_by_heat_and_volts() {
    use cases::hand;
    // CENELEC Guide 29, table A.1, bare metal held for a minute: 51 C
    assert_eq!([hand(Some(30.0), Some(5.0)), hand(Some(48.0), Some(5.0)), hand(Some(51.0), Some(5.0)), hand(Some(90.0), Some(5.0))], ["ok", "near", "near", "hot"]);
    assert_eq!([hand(Some(30.0), Some(24.0)), hand(Some(30.0), Some(-61.0)), hand(Some(90.0), Some(230.0))], ["near", "volts", "volts"]);
    assert_eq!([hand(None, Some(5.0)), hand(Some(30.0), None), hand(Some(90.0), None)], ["unknown", "unknown", "hot"]);
}
