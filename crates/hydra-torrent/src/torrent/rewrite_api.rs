//! A child of `torrent` (the Node addon's module), so it can drive the
//! private `Engine`: Hydra's stand-in for the addon's `torrent_initialize`,
//! `torrent_request` and `torrent_shutdown` entry points.

use super::*;

/// The control thread and its request channel.
pub struct Torrent {
    sender: mpsc::Sender<Command>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Torrent {
    /// torrent_initialize: start the session.
    pub fn start(options: Options) -> std::result::Result<Torrent, String> {
        let (sender, receiver) = mpsc::channel();
        let (ready, initialized) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("hydra-torrent".into())
            .spawn(move || match Engine::new(options) {
                Ok(mut engine) => {
                    let _ = ready.send(Ok(()));
                    engine.run(receiver);
                    engine.close();
                }
                Err(error) => {
                    let _ = ready.send(Err(error));
                }
            })
            .map_err(|e| e.to_string())?;
        initialized
            .recv()
            .map_err(|_| "torrent_shutdown".to_string())??;
        Ok(Torrent {
            sender,
            thread: Some(thread),
        })
    }

    /// torrent_request: `method` with JSON `params`; the engine's result or error code.
    pub fn request(&self, method: &str, params: Value) -> std::result::Result<Value, String> {
        if !params.is_object() && !params.is_null() {
            return Err("invalid_params".into());
        }
        let (reply, result) = oneshot::channel();
        self.sender
            .send(Command::Request(Request {
                method: method.to_string(),
                params,
                reply,
            }))
            .map_err(|_| "torrent_shutdown".to_string())?;
        result
            .blocking_recv()
            .map_err(|_| "torrent_shutdown".to_string())?
    }

    /// torrent_shutdown: stop and wait until the session is destroyed.
    pub fn shutdown(mut self) {
        let _ = self.sender.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
