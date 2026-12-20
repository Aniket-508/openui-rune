//! cargo test --release --test performance -- --ignored --nocapture --test-threads=1
#![cfg(feature = "native")]
use openui_rune::{ComponentDef, Library, RenderSession, kit, render, rune};
use std::{hint::black_box, time::Instant};

fn measure(label: &str, repeats: u32, mut run: impl FnMut()) {
    run();
    let mut samples = [std::time::Duration::ZERO; 5];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..repeats {
            run();
        }
        *sample = start.elapsed() / repeats;
    }
    samples.sort();
    println!("{label}: {:?}", samples[2]);
}

#[test]
#[ignore = "release timings, not a pass/fail threshold"]
fn registration() {
    let def = |i| ComponentDef::new(format!("Label{i}"), "Static label");
    measure("50 individual registrations", 1, || {
        let mut library = Library::default();
        for i in 0..50 {
            library
                .register(def(i), |_, _| rune::text("Static"))
                .unwrap();
        }
        black_box(library);
    });
    measure("50 registrations in one builder", 1, || {
        let mut builder = Library::builder();
        for i in 0..50 {
            builder
                .register(def(i), |_, _| rune::text("Static"))
                .unwrap();
        }
        black_box(builder.build());
    });
}

#[test]
#[ignore = "release timings, not a pass/fail threshold"]
fn stream_batches() {
    let names = (0..200).map(|i| format!("t{i}")).collect::<Vec<_>>();
    let mut source = format!("root = Stack([{}])\n", names.join(","));
    for (i, name) in names.iter().enumerate() {
        source.push_str(&format!("{name} = TextContent(\"Row {i}\")\n"));
    }
    let tokens: Vec<_> = source
        .as_bytes()
        .chunks(64)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    let mut s = RenderSession::default();
    for size in [1, 8] {
        measure(&format!("{size} × 64 bytes per batch"), 1, || {
            let id = s.begin();
            for batch in tokens.chunks(size) {
                assert!(s.push_many(id, batch));
            }
            assert!(s.finish(id));
        });
        assert!(s.diagnostics().is_empty());
    }
}

#[test]
#[ignore = "release timings, not a pass/fail threshold"]
fn table_redraw() {
    let k = kit::Kit::neutral(false);
    for rows in [8, 4000] {
        let mut s = RenderSession::default();
        assert!(s.replace(&format!(
            "root = Stack([Table([Col(\"A\", data), Col(\"B\", data), Col(\"C\", data)])])\ndata = [{}]",
            vec!["\"Example\""; rows].join(",")
        )));
        assert!(s.diagnostics().is_empty());
        measure(&format!("{rows} rows, warm view construction"), 30, || {
            black_box(render(&s, &k, &mut Vec::new(), |s| s, |s| s));
        });
    }
}
