use super::*;
use super::super::pcb3d::parse;

/// A box of `w` x `l` x `h` from `at`, as triangles.
fn block(at: [f32; 3], w: f32, l: f32, h: f32) -> Vec<Tri3> {
    let v = |x: u8, y: u8, z: u8| [at[0] + x as f32 * w, at[1] + y as f32 * l, at[2] + z as f32 * h];
    let q = |a, b, c, d| [Tri3 { a, b, c, color: 0 }, Tri3 { a, b: c, c: d, color: 0 }];
    [q(v(0, 0, 0), v(0, 1, 0), v(1, 1, 0), v(1, 0, 0)), q(v(0, 0, 1), v(1, 0, 1), v(1, 1, 1), v(0, 1, 1)), q(v(0, 0, 0), v(1, 0, 0), v(1, 0, 1), v(0, 0, 1)),
        q(v(0, 1, 0), v(0, 1, 1), v(1, 1, 1), v(1, 1, 0)), q(v(0, 0, 0), v(0, 0, 1), v(0, 1, 1), v(0, 1, 0)), q(v(1, 0, 0), v(1, 1, 0), v(1, 1, 1), v(1, 0, 1))].into_iter().flatten().collect()
}
/// A footprint at (50, 40), 4 x 10 mm in its own frame with its middle at (1, 2), y down.
fn footprint(rot: f64, layer: &str, model: &str) -> Footprint {
    let (cu, fab) = (format!("{layer}.Cu"), format!("{layer}.Fab"));
    let t = format!("(kicad_pcb (version 20240108) (footprint \"Package_SO:SOIC-8\" (layer \"{cu}\") (at 50 40 {rot}) (property \"Reference\" \"U1\") (property \"Value\" \"X\") (fp_rect (start -1 -3) (end 3 7) (stroke (width 0.1) (type solid)) (fill none) (layer \"{fab}\")){model}))");
    parse::board(t.as_bytes()).unwrap().footprints.remove(0)
}
fn step(faces: usize) -> String { format!("ISO-10303-21;\nHEADER;\n{}END-ISO-10303-21;\n", "#1=ADVANCED_FACE('',(#2),#3,.T.);\n".repeat(faces)) }

#[test] fn faces_are_counted_in_the_file() {
    assert_eq!(faces(step(6).as_bytes()), Some(6));
    assert_eq!(faces(b"#VRML V2.0 utf8\nIndexedFaceSet { coordIndex [0,1,2,-1, 2,3,0,-1] } x coordIndex [ 4 5 6 -1 ]"), Some(3));
    assert_eq!(faces(b"solid"), None);
    assert!(plain(6, 2) && plain(8, 2) && !plain(10, 2), "a box and not a disc capacitor on its leads");
    assert!(plain(20, 48) && !plain(147, 8), "a body with no leads and not a SOIC-8");
}
#[test] fn a_part_is_a_part() {
    let mut f = footprint(0.0, "F", "");
    assert!(real(&f));
    for r in ["TP1", "H2", "REF**", "", "U"] { f.reference = r.into(); assert!(!real(&f), "{r}") }
    f.reference = "J1".into(); assert!(real(&f)); f.dnp = true; assert!(!real(&f));
    f.dnp = false; f.unplaced = true; assert!(!real(&f));
}
#[test] fn grades_and_offers() {
    let d = crate::plat::tmp::dir("partmodels");
    let (lib, own) = (d.join("lib"), d.join("proj"));
    for (p, n) in [("lib/Package_SO.3dshapes/SOIC-8.step", 147), ("lib/Package_SO.3dshapes/BOX.step", 6), ("lib/Other.3dshapes/MOVED.step", 80), ("proj/3dmodels/ti_LM358DR2G.step", 300), ("lib/Connector.3dshapes/JST_SM02B-SRSS-TB_1x02.step", 90), ("proj/x.step", 40)] {
        std::fs::create_dir_all(d.join(p).parent().unwrap()).unwrap(); std::fs::write(d.join(p), format!("{}{p}", step(n))).unwrap();
    }
    let env = Env::empty().with("KICAD8_3DMODEL_DIR", &lib.to_string_lossy());
    let none = HashMap::new();
    let look = Look { dir: &own, env: &env, embedded: &none };
    let files = project_files(&own);
    assert_eq!(files.len(), 2);
    let m = |p: &str| format!("(model \"{p}\" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))");
    for (model, mpn, want, offered) in [
        ("", "", Grade::None, Some("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8.step")),
        ("${KICAD8_3DMODEL_DIR}/Gone.3dshapes/MOVED.wrl", "", Grade::Missing, Some("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8.step")),
        ("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/BOX.step", "", Grade::Simple, Some("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8.step")),
        ("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8.step", "", Grade::Generic, None),
        ("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8.step", "LM358-DR2G", Grade::Generic, Some("${KIPRJMOD}/3dmodels/ti_LM358DR2G.step")),
        ("${KIPRJMOD}/3dmodels/ti_LM358DR2G.step", "LM358DR2G", Grade::Own, None),
        ("${KIPRJMOD}/lost/MOVED.step", "", Grade::Missing, Some("${KICAD8_3DMODEL_DIR}/Package_SO.3dshapes/SOIC-8.step")),
    ] {
        let f = footprint(0.0, "F", &if model.is_empty() { String::new() } else { m(model) });
        let (g, n) = grade(&f, 8, &look);
        assert_eq!(g, want, "{model}");
        assert_eq!(offer(&f, mpn, g, n, 8, &look, &files, "KICAD8_3DMODEL_DIR").map(|o| o.path).as_deref(), offered, "{model} {mpn}");
    }
    // a footprint from elsewhere: the part number finds the library's, whose place on it is not known
    let mut f = footprint(0.0, "F", &m("${KIPRJMOD}/lost/x.step").replace("0 0 0", "1 2 3"));
    f.name = "easyeda:CONN-SMD".into();
    let o = offer(&f, "SM02B-SRSS-TB", Grade::Missing, None, 2, &look, &files, "KICAD8_3DMODEL_DIR").unwrap();
    assert_eq!((o.path.as_str(), o.seated), ("${KICAD8_3DMODEL_DIR}/Connector.3dshapes/JST_SM02B-SRSS-TB_1x02.step", false));
    assert_eq!(seat(&f, "${KICAD8_3DMODEL_DIR}/Any.3dshapes/x.step", &look).unwrap().offset[0], 1.0, "the missing file's own name: where it was to be");
    f.name = "Connector:JST_SM02B-SRSS-TB_1x02".into();
    assert_eq!(seat(&f, &o.path, &look).unwrap().offset[0], 0.0, "the footprint's own name: at its origin");
}
#[test] fn a_model_is_seated_on_its_footprint_however_it_was_drawn() {
    for (rot, side) in [(0.0, "F"), (90.0, "F"), (30.0, "F"), (0.0, "B"), (90.0, "B")] {
        let f = footprint(rot, side, "");
        let spot = target(&f, &[]).unwrap();
        // the outline's own size and place, whatever the part's angle and side
        let t = spot.0;
        assert!((t[2] - t[0] - 4.0).abs() < 1e-4 && (t[3] - t[1] - 10.0).abs() < 1e-4, "{rot} {side} {t:?}");
        if side == "F" { assert!(((t[0] + t[2]) / 2.0 - 1.0).abs() < 1e-4 && ((t[1] + t[3]) / 2.0 + 2.0).abs() < 1e-4, "{rot} {t:?}") }
        // up along z, along y, along x; lying along or across; away from its origin
        for (w, l, h) in [(4.0, 10.0, 1.5), (10.0, 4.0, 1.5), (4.0, 1.5, 10.0), (10.0, 1.5, 4.0), (1.5, 10.0, 4.0), (1.5, 4.0, 10.0)] {
            let ts = block([7.0, -3.0, 5.0], w, l, h);
            let (m, fit) = fit(&ts, "x", spot, false).unwrap();
            assert!(fit.ok && (fit.model[2] - 1.5).abs() < 1e-4, "{w} {l} {h}: {fit:?}");
            let (lo, hi) = bounds(&ts, &m);
            assert!((lo[0] - t[0]).abs() < 1e-3 && (hi[1] - t[3]).abs() < 1e-3 && lo[2].abs() < 1e-3, "{lo:?} {hi:?} {t:?}");
            // four quarters are none, and each keeps the middle
            let mut q = m.clone();
            for _ in 0..4 { q = quarter(&q, spot); let (a, b) = bounds(&ts, &q); assert!(((a[0] + b[0]) - (t[0] + t[2])).abs() < 1e-3 && ((a[1] + b[1]) - (t[1] + t[3])).abs() < 1e-3) }
            assert!((0..3).all(|k| (q.offset[k] - m.offset[k]).abs() < 1e-3 && (q.rotate[k] - m.rotate[k]).abs() < 1e-6));
        }
    }
}
#[test] fn a_part_is_found_on_the_board() {
    let (at, half) = place(&footprint(0.0, "F", ""), &[]);
    assert!((at[0] - 51.0).abs() < 0.1 && (at[1] + 42.0).abs() < 0.1 && (half - 5.4).abs() < 0.1, "{at:?} {half}");
}
#[test] fn another_package_is_said_and_pins_stay_through_the_board() {
    let spot = target(&footprint(0.0, "F", ""), &[]).unwrap();
    assert!(!fit(&block([0.0; 3], 6.0, 16.0, 2.0), "x", spot, false).unwrap().1.ok);
    let ts = block([0.0, 0.0, -3.0], 4.0, 10.0, 11.0);
    assert_eq!(fit(&ts, "x", spot, true).unwrap().0.offset[2], 0.0, "through the board as drawn");
    assert_eq!(fit(&ts, "x", spot, false).unwrap().0.offset[2], 3.0, "on the board");
    // with its leads the model reaches over the pads: between the body and the pads is as it should be
    let pads = [vec![[47.0, 37.0], [47.0, 47.0]], vec![[55.0, 37.0], [55.0, 47.0]]];
    let spot = target(&footprint(0.0, "F", ""), &pads).unwrap();
    assert!(fit(&block([0.0; 3], 6.0, 10.0, 1.5), "x", spot, false).unwrap().1.ok);
}
