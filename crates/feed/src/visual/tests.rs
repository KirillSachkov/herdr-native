use super::*;
use serde_json::json;

fn make(v: Value) -> Scene {
    Spec::read(&v.to_string())
        .unwrap()
        .scene(&Scope::new())
        .unwrap()
}

#[test]
fn formulas_are_local_lazy_and_bounded() {
    let calc = |s: &str| Expr::parse(s).and_then(|e| e.eval(&Scope::new(), None));
    for (s, x) in [
        ("-2^2", -4.),
        ("2^3^2", 512.),
        ("1e2 * .5 + (-3 % 2)", 49.),
        ("true && 3 < 4 ? 1 : missing", 1.),
        ("min(1,2)+max(2,3)+abs(-4)", 8.),
        ("sqrt(4)+ln(e)+log(10)+log2(8)", 7.),
        ("round(sin(pi)+cos(0)+tan(0))", 1.),
        ("floor(1.5)+ceil(2.2)+pow(2,2)+sign(-2)", 7.),
        ("clamp(round(10.36,1),2,11)", 10.4),
        ("!false && ('a' != 'b' || no) ? 2^-1 : 0", 0.5),
    ] {
        assert_eq!(calc(s).unwrap().as_f64(), Some(x), "{s}")
    }
    for bad in [
        "eval('x')",
        "1;2",
        "global.name",
        "constructor()",
        "[1]",
        "unknown",
        "π +",
        "1 2",
        "(3",
        "x=5",
        &"1".repeat(501),
        &format!("{}1", "!".repeat(41)),
    ] {
        assert!(calc(bad).is_err(), "{bad}");
    }
    assert!(calc("1/0").unwrap().is_null());
    assert_eq!(
        calc(&format!("{}1", "+1".repeat(200))).unwrap().as_f64(),
        Some(210.)
    );
}

#[test]
fn input_ranges_choices_and_ordered_names_recount_the_whole_drawing() {
    let spec=Spec::read(r#"{"title":"{a} {unknown} { a: 1 }","inputs":[{"id":"цена","min":0,"max":1,"value":2},{"id":"ok","value":false},{"id":"tier","options":["A","B"],"value":"X"},{"id":"2x"},{"id":"q"}],"let":{"z":"=цена*2","a":"=z+q"},"body":[{"type":"text","text":"{a} {tier}"},{"type":"stats","items":[{"value":"=a*3"}],"if":"ok"}]}"#).unwrap();
    assert_eq!(spec.inputs.len(), 4);
    assert!(matches!(
        spec.inputs[0].control,
        Control::Slider { step: 0.01, .. }
    ));
    assert!(matches!(
        spec.inputs[3].control,
        Control::Slider { step: 1., .. }
    ));
    let first = spec.scene(&Scope::new()).unwrap();
    assert_eq!(first.title, "2 {unknown} { a: 1 }");
    assert_eq!(first.body.len(), 1);
    assert_eq!(first.body[0].data["text"], "2 A");
    let next = spec
        .scene(&Scope::from([
            ("цена".into(), 0.5.into()),
            ("ok".into(), true.into()),
            ("tier".into(), "B".into()),
        ]))
        .unwrap();
    assert_eq!(next.body[0].data["text"], "1 B");
    assert_eq!(next.body[1].id, 2);
    assert_eq!(next.body[1].data["items"][0]["value"].as_f64(), Some(3.));
}

#[test]
fn errors_stay_in_their_block_and_recursion_stops() {
    for s in ["[]", "{}", "{", &"1".repeat(MAX + 1)] {
        assert!(Spec::read(s).is_err())
    }
    let s = make(
        json!([{"type":"absent"},null,{"type":"stats","items":[{"value":"=q"}]},{"type":"text","text":"ok"}]),
    );
    assert!(s.body[..3].iter().all(|b| b.data["type"] == "fault"));
    assert_eq!(s.body[3].data["text"], "ok");
    let mut v = json!({"type":"text","text":"yes"});
    assert!(
        Spec::read(&Value::Array(vec![v.clone(); 81]).to_string())
            .unwrap()
            .scene(&Scope::new())
            .is_err()
    );
    for _ in 0..3 {
        v = json!({"type":"columns","items":[v]})
    }
    let s = make(v);
    assert_eq!(s.body[0].nested[0][0].nested[0][0].data["type"], "fault");
}

#[test]
fn charts_keep_gaps_irregular_axes_and_a_copy_of_all_points() {
    let s = make(
        json!({"type":"chart","inputs":[{"id":"k","value":3}],"x":{"from":0,"to":4,"step":2},"series":[{"name":"a|b","values":"=x*k+i"},{"values":[1,null,"3"]}]}),
    );
    let b = &s.body[0];
    let d = b.chart.as_ref().unwrap();
    assert_eq!(d.labels, ["0", "2", "4"]);
    assert_eq!(d.series[0].values, [Some(0.), Some(7.), Some(14.)]);
    assert_eq!(d.series[1].values, [Some(1.), None, Some(3.)]);
    let copy = chart::markdown(&d.table(&b.data));
    assert!(copy.contains(r"a\|b") && copy.contains("| 2 | 7 |  |"));
    for (x, n) in [
        (json!({"to":1e9,"step":1}), 400),
        (json!({"to":0.3,"step":0.1}), 4),
        (json!({"from":80,"to":2}), 51),
    ] {
        let d = make(json!({"type":"chart","x":x,"series":[{"values":"=x"}]}));
        assert_eq!(d.body[0].chart.as_ref().unwrap().labels.len(), n);
    }
    let s = make(
        json!({"type":"chart","kind":"scatter","series":[{"values":[[2,3,"a"],[3,null],{"x":7,"y":1}]}]}),
    );
    assert_eq!(s.body[0].chart.as_ref().unwrap().dots.len(), 2);
}

#[test]
fn amounts_ticks_and_units_follow_the_window() {
    use chart::Scale;
    assert_eq!(
        Scale::new([3., 97.], false).ticks,
        [0., 20., 40., 60., 80., 100.]
    );
    assert!(Scale::new([1001., 1009.], false).ticks[0] > 900.);
    assert_eq!(Scale::new([1., 4.], true).ticks[0], 0.);
    for v in [0., 1e308, 1e-310, 5.] {
        assert!(Scale::new([v], false).at(v).is_finite())
    }
    for (v, unit, s) in [
        (1234567.8, "", "1,234,568"),
        (12.345, "", "12.35"),
        (0.01234, "", "0.0123"),
        (-3., "%", "−3 %"),
        (-20., "$", "−$20"),
    ] {
        assert_eq!(format_number(v, unit, false), s)
    }
    assert_eq!(format_number(12500., "", true), "12.5K");
    crate::lang::speak("ru");
    assert_eq!(format_number(12500., "", true), "12,5 тыс.");
    assert_eq!(format_number(10000., "", false), "10\u{a0}000");
    crate::lang::speak("en");
}

#[test]
fn bounded_expansion_and_both_fences_for_a_stream() {
    use crate::{Words, words::Of};
    for mark in ["~~~", "````"] {
        let full =
            format!("    {mark}visual\n    {{\"text\": \"Чай\",\"type\":\"text\"}}\n    {mark}");
        let mut words = Words::default();
        for c in full.chars() {
            words.push(&c.to_string())
        }
        assert_eq!(words.pieces().len(), 1);
        let piece = words.pieces()[0];
        assert_eq!(piece.of, Some(Of::Visual { closed: true }));
        assert_eq!(
            Spec::read(words.text(piece))
                .unwrap()
                .scene(&Scope::new())
                .unwrap()
                .body[0]
                .data["text"],
            "Чай"
        );
    }
    let scene = make(
        json!([{"type":"chart","x":{"from":0,"to":399,"step":1,"unit":"x".repeat(9000)},"series":[{"values":"=x"}]},{"type":"text","text":"done"}]),
    );
    assert_eq!(scene.body[0].data["type"], "fault");
    assert_eq!(scene.body[1].data["text"], "done");
}
