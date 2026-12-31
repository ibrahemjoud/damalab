//! Off-thread solver client.
//!
//! Native targets use a dedicated standard thread. WebAssembly uses a
//! dedicated Web Worker with its own solver module, so no shared memory or
//! cross-origin isolation is required.

#[cfg(any(target_arch = "wasm32", test))]
use std::collections::VecDeque;

use super::protocol::{EngineJob, EngineReply};

/// One queued item from the Web Worker. Keeping replies and transport errors
/// in one FIFO queue preserves the order in which the browser delivered them.
#[cfg(any(target_arch = "wasm32", test))]
enum IncomingItem {
    Text(String),
    TransportError(String),
}

/// Target-independent FIFO buffer used by the Web Worker backend. Keeping the
/// queue outside the wasm-only bindings allows host tests to exercise FIFO
/// ordering and transport-error delivery.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Default)]
struct IncomingQueue {
    items: VecDeque<IncomingItem>,
}

#[cfg(any(target_arch = "wasm32", test))]
impl IncomingQueue {
    fn push_text(&mut self, text: String) {
        self.items.push_back(IncomingItem::Text(text));
    }

    fn push_transport_error(&mut self, error: String) {
        self.items.push_back(IncomingItem::TransportError(error));
    }

    fn next_event(&mut self) -> Option<ClientEvent> {
        match self.items.pop_front()? {
            IncomingItem::TransportError(error) => Some(ClientEvent::TransportError(error)),
            IncomingItem::Text(text) => match serde_json::from_str::<EngineReply>(&text) {
                Ok(reply) => Some(ClientEvent::Reply(Box::new(reply))),
                Err(error) => Some(ClientEvent::TransportError(format!(
                    "invalid solver worker reply: {error}"
                ))),
            },
        }
    }
}

/// Event delivered by the solver worker.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientEvent {
    /// A normal solver reply (which may itself contain an engine error).
    Reply(Box<EngineReply>),
    /// The worker transport or startup failed.
    TransportError(String),
}

/// UI-side handle to the solver worker.
#[cfg(not(target_arch = "wasm32"))]
pub struct SolverClient {
    jobs: std::sync::mpsc::Sender<EngineJob>,
    replies: std::sync::mpsc::Receiver<EngineReply>,
}

#[cfg(not(target_arch = "wasm32"))]
impl SolverClient {
    /// Spawn the native solver thread and wait until the engine is loaded.
    pub fn spawn() -> Result<Self, String> {
        use std::sync::mpsc;
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let (job_tx, job_rx) = mpsc::channel::<EngineJob>();
        let (reply_tx, reply_rx) = mpsc::channel::<EngineReply>();
        std::thread::Builder::new()
            .name("damalab-solver".to_owned())
            .spawn(move || {
                let engine = match super::solver::SolverEngine::load_embedded() {
                    Ok(engine) => {
                        let _ = ready_tx.send(Ok(()));
                        engine
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error));
                        return;
                    }
                };
                while let Ok(job) = job_rx.recv() {
                    let reply = super::solver::run_job(&engine, &job);
                    if reply_tx.send(reply).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| format!("failed to spawn solver thread: {error}"))?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                jobs: job_tx,
                replies: reply_rx,
            }),
            Ok(Err(error)) => Err(error),
            Err(_) => Err("solver thread stopped before reporting readiness".to_owned()),
        }
    }

    /// Submit one job. The caller must keep at most one job in flight.
    pub fn submit(&self, job: EngineJob) -> Result<(), String> {
        self.jobs
            .send(job)
            .map_err(|_| "solver thread is not running".to_owned())
    }

    /// Poll for a worker event without blocking.
    #[must_use]
    pub fn try_recv(&self) -> Option<ClientEvent> {
        match self.replies.try_recv() {
            Ok(reply) => Some(ClientEvent::Reply(Box::new(reply))),
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(ClientEvent::TransportError(
                "solver thread stopped unexpectedly".to_owned(),
            )),
        }
    }
}

/// UI-side handle to the dedicated Web Worker.
#[cfg(target_arch = "wasm32")]
pub struct SolverClient {
    worker: web_sys::Worker,
    incoming: std::rc::Rc<std::cell::RefCell<IncomingQueue>>,
    _on_message: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::MessageEvent)>,
    _on_error: wasm_bindgen::closure::Closure<dyn FnMut(web_sys::ErrorEvent)>,
}

#[cfg(target_arch = "wasm32")]
impl SolverClient {
    /// Create the dedicated Web Worker. The worker script loads its own
    /// embedded-pack WebAssembly module; nothing is fetched from the network.
    pub fn spawn() -> Result<Self, String> {
        use std::cell::RefCell;
        use std::rc::Rc;
        use wasm_bindgen::JsCast;
        use wasm_bindgen::closure::Closure;

        let worker = web_sys::Worker::new("./solver-worker.js")
            .map_err(|error| format!("failed to start solver Web Worker: {error:?}"))?;
        let incoming = Rc::new(RefCell::new(IncomingQueue::default()));
        let sink = Rc::clone(&incoming);
        let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::wrap(Box::new(
            move |event: web_sys::MessageEvent| {
                if let Some(text) = event.data().as_string() {
                    sink.borrow_mut().push_text(text);
                }
            },
        ));
        worker.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
        let error_sink = Rc::clone(&incoming);
        let on_error = Closure::<dyn FnMut(web_sys::ErrorEvent)>::wrap(Box::new(
            move |event: web_sys::ErrorEvent| {
                error_sink
                    .borrow_mut()
                    .push_transport_error(format!("solver worker error: {}", event.message()));
            },
        ));
        worker.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        Ok(Self {
            worker,
            incoming,
            _on_message: on_message,
            _on_error: on_error,
        })
    }

    /// Post one job to the worker.
    pub fn submit(&self, job: EngineJob) -> Result<(), String> {
        let text = serde_json::to_string(&job)
            .map_err(|error| format!("failed to serialize solver job: {error}"))?;
        self.worker
            .post_message(&wasm_bindgen::JsValue::from_str(&text))
            .map_err(|error| format!("failed to post solver job: {error:?}"))
    }

    /// Poll for a worker event without blocking.
    #[must_use]
    pub fn try_recv(&self) -> Option<ClientEvent> {
        self.incoming.borrow_mut().next_event()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::bench::data::{GAME_PACK_KEY, GameData};
    use crate::bench::session::initial_engine_input;
    use std::time::{Duration, Instant};

    fn reply_json(seq: u64) -> String {
        serde_json::to_string(&EngineReply {
            seq,
            result: Err("synthetic".to_owned()),
            solve_ms: None,
            bottle_checks: Vec::new(),
            solid_checks: Vec::new(),
        })
        .unwrap()
    }

    #[test]
    fn incoming_queue_is_fifo_and_surfaces_transport_errors() {
        let mut queue = IncomingQueue::default();
        queue.push_text(reply_json(1));
        queue.push_transport_error("worker failed to start".to_owned());
        queue.push_text(reply_json(2));

        match queue.next_event().unwrap() {
            ClientEvent::Reply(reply) => assert_eq!(reply.seq, 1),
            ClientEvent::TransportError(error) => panic!("unexpected error: {error}"),
        }
        match queue.next_event().unwrap() {
            ClientEvent::TransportError(error) => assert_eq!(error, "worker failed to start"),
            ClientEvent::Reply(reply) => panic!("unexpected reply {}", reply.seq),
        }
        match queue.next_event().unwrap() {
            ClientEvent::Reply(reply) => assert_eq!(reply.seq, 2),
            ClientEvent::TransportError(error) => panic!("unexpected error: {error}"),
        }
        assert!(queue.next_event().is_none());
    }

    #[test]
    fn invalid_worker_reply_becomes_transport_error() {
        let mut queue = IncomingQueue::default();
        queue.push_text("not json".to_owned());
        match queue.next_event().unwrap() {
            ClientEvent::TransportError(error) => {
                assert!(error.contains("invalid solver worker reply"));
            }
            ClientEvent::Reply(_) => panic!("invalid reply must not become a reply"),
        }
    }

    #[test]
    fn native_worker_solves_bootstrap_off_thread() {
        let client = SolverClient::spawn().unwrap();
        let data = GameData::load_embedded().unwrap();
        let input = initial_engine_input(&data).unwrap();
        client
            .submit(EngineJob {
                seq: 7,
                pack_key: GAME_PACK_KEY.to_owned(),
                input,
                check_bottles: true,
            })
            .unwrap();
        let started = Instant::now();
        let event = loop {
            if let Some(event) = client.try_recv() {
                break event;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "worker did not reply within 20 s"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        match event {
            ClientEvent::Reply(reply) => {
                assert_eq!(reply.seq, 7);
                let science = reply.result.unwrap();
                assert!(science.ph.is_some());
                assert_eq!(reply.bottle_checks.len(), data.bottles.len());
                let locked = reply
                    .bottle_checks
                    .iter()
                    .filter(|(_, outcome)| outcome.is_err())
                    .count();
                assert_eq!(locked, 1);
                let solve_ms = reply.solve_ms.unwrap();
                assert!(solve_ms.is_finite() && solve_ms >= 0.0);
            }
            ClientEvent::TransportError(error) => panic!("worker transport failed: {error}"),
        }
    }
}
