#![cfg(target_arch = "wasm32")]
#![forbid(unsafe_code)]

use openui_rune::{
    RenderSession, StreamId,
    kit::{self, Kit},
    render,
    rune::{App, AppHandle, AppSpec, CpuFirst, Cx, El, ScrollSpec, col},
};
use std::cell::OnceCell;
use wasm_bindgen::prelude::*;

#[derive(Default)]
struct Preview {
    session: RenderSession,
    stream: Option<StreamId>,
}

thread_local! {
    static APP: OnceCell<AppHandle<Preview>> = const { OnceCell::new() };
}

#[wasm_bindgen(inline_js = "
export function emit(name, json) {
    window.dispatchEvent(new CustomEvent(name, { detail: JSON.parse(json) }));
}
")]
extern "C" {
    fn emit(name: &str, json: &str);
}

fn publish(name: &str, detail: impl serde::Serialize) {
    emit(name, &serde_json::to_string(&detail).unwrap_throw());
}

fn view(preview: &Preview, _: &mut Cx<Preview>) -> El {
    let kit = Kit::neutral(false);
    let mut overlays = Vec::new();
    let response = render(preview, &kit, &mut overlays, |s| &s.session, |s| &mut s.session);
    let body = col()
        .w_full()
        .h_full()
        .fill(kit.c.page)
        .padding(16.)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(response);
    kit::root(body, overlays)
}

#[wasm_bindgen]
pub fn start() {
    let spec = AppSpec {
        poll: Some(|s: &mut Preview, _, _| {
            if let Some(issues) = s.session.take_diagnostics() {
                publish("rune-diagnostics", issues);
            }
            for event in s.session.drain_events() {
                publish("rune-action", event);
            }
            false
        }),
        ..AppSpec::new("OpenUI for Rune", (520., 540.), Preview::default, view)
    };
    let mut ready = false;
    let app = App::new(spec)
        .canvas_id("rune-canvas")
        // Inline GPU canvases require an adapter. Use Rune's software painter so
        // previews work even when WebGPU is unavailable or disabled.
        .cpu_first(CpuFirst::Only)
        .on_frame_drawn(move |_| {
            if !ready {
                ready = true;
                emit("rune-ready", "null");
            }
        });
    APP.with(|cell| cell.set(app.handle()).ok().expect_throw("Rune is already running"));
    app.run();
}

// AppHandle queues work in order, wakes Rune, and coalesces redraws between frames.
fn update(f: impl FnOnce(&mut Preview) + Send + 'static) {
    APP.with(|cell| {
        cell.get()
            .expect_throw("Call start() before sending OpenUI source")
            .update(move |s, _| f(s));
    });
}

#[wasm_bindgen]
pub fn replace(source: String) {
    update(move |s| {
        s.stream = None;
        s.session.replace(&source);
    });
}

#[wasm_bindgen]
pub fn begin() {
    update(|s| s.stream = Some(s.session.begin()));
}

#[wasm_bindgen]
pub fn push(chunk: String) {
    update(move |s| {
        if let Some(id) = s.stream {
            s.session.push(id, &chunk);
        }
    });
}

#[wasm_bindgen]
pub fn finish() {
    update(|s| {
        if let Some(id) = s.stream.take() {
            s.session.finish(id);
        }
    });
}
