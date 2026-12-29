//! Dedicated Web Worker entry point for the game-bench solver.
//!
//! Built for `wasm32-unknown-unknown` and bundled with wasm-bindgen as
//! `solver_worker.js` + `solver_worker_bg.wasm` (see `scripts/build-web.sh`).
//! On native targets this binary is a no-op; native builds use a thread.

use std::cell::RefCell;

use sim_view::bench::protocol::EngineJob;
use sim_view::bench::solver::{SolverEngine, run_job};

thread_local! {
    static ENGINE: RefCell<Option<Result<SolverEngine, String>>> = const { RefCell::new(None) };
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn solve_job_json(job_json: &str) -> Result<String, String> {
    let job: EngineJob =
        serde_json::from_str(job_json).map_err(|error| format!("invalid solver job: {error}"))?;
    ENGINE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(SolverEngine::load_embedded());
        }
        let engine = match slot.as_ref() {
            Some(Ok(engine)) => engine,
            Some(Err(error)) => return Err(error.clone()),
            None => return Err("solver engine was not initialised".to_owned()),
        };
        let reply = run_job(engine, &job);
        serde_json::to_string(&reply)
            .map_err(|error| format!("failed to serialize solver reply: {error}"))
    })
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn solve_job(job_json: &str) -> String {
    match solve_job_json(job_json) {
        Ok(reply) => reply,
        Err(error) => {
            let fallback = sim_view::bench::protocol::EngineReply {
                seq: 0,
                result: Err(error),
                solve_ms: None,
                bottle_checks: Vec::new(),
                solid_checks: Vec::new(),
            };
            serde_json::to_string(&fallback).unwrap_or_else(|_| {
                "{\"seq\":0,\"result\":{\"Err\":\"worker serialization failure\"},\"solve_ms\":null,\"bottle_checks\":[]}".to_owned()
            })
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    // Native builds use the std::thread worker. This binary exists so the same
    // solver-protocol code is compiled and tested for every supported host.
    if std::env::args().any(|argument| argument == "--check") {
        match SolverEngine::load_embedded() {
            Ok(engine) => println!("solver worker ready: {}", engine.pack_id()),
            Err(error) => {
                eprintln!("solver worker failed: {error}");
                std::process::exit(1);
            }
        }
    }
}
