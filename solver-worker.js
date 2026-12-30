// Dedicated solver Web Worker wrapper for the DamaLab game bench.
// Loads the locally bundled solver_worker.js / solver_worker_bg.wasm pair.
// No network access is used at runtime.
"use strict";

importScripts("./solver_worker.js");

let ready = null;

function ensureReady() {
  if (ready === null) {
    const wasmUrl = new URL("./solver_worker_bg.wasm", self.location.href).href;
    ready = wasm_bindgen(wasmUrl);
  }
  return ready;
}

self.onmessage = async function (event) {
  let seq = 0;
  try {
    const job = JSON.parse(event.data);
    seq = job.seq || 0;
    await ensureReady();
    const reply = wasm_bindgen.solve_job(event.data);
    self.postMessage(reply);
  } catch (error) {
    const reply = JSON.stringify({
      seq: seq,
      result: { Err: "Web Worker solver failure: " + String(error) },
      solve_ms: null,
      bottle_checks: [],
    });
    self.postMessage(reply);
  }
};
