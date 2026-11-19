//! An event-driven audio worker shared by the GUI and the independent service.
use crate::{audio, native_audio};
use alsa::{
    mixer::Mixer,
    poll::{self, Descriptors},
};
use std::{
    net::Shutdown,
    os::unix::{io::AsRawFd, net::UnixStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

type AudioResult = Result<audio::State, String>;
#[derive(Clone, Copy)]
pub enum Action {
    Poll,
    Enable,
    Volume(f32),
    Mute(bool),
    MicrophoneVolume(f32),
    MicrophoneMute(bool),
    KeepAwake(bool),
}
enum Work {
    Refresh,
    Action(Action, Sender<AudioResult>),
    Stop,
}
#[derive(Clone)]
struct Notify {
    tx: Sender<Work>,
    pending: Arc<AtomicBool>,
}
impl Notify {
    fn wake(&self) {
        if !self.pending.swap(true, Ordering::AcqRel) {
            let _ = self.tx.send(Work::Refresh);
        }
    }
}
struct Watcher {
    card: String,
    stop: UnixStream,
    thread: Option<thread::JoinHandle<()>>,
}
impl Watcher {
    fn new(card: &str, notify: Notify) -> Result<Self, String> {
        let mixer = Mixer::new(&format!("hw:{card}"), true).map_err(|e| e.to_string())?;
        let mut fds = mixer.get().map_err(|e| e.to_string())?;
        let (stop, wake) = UnixStream::pair().map_err(|e| e.to_string())?;
        let stop_index = fds.len();
        fds.push(poll::pollfd {
            fd: wake.as_raw_fd(),
            events: poll::Flags::IN.bits(),
            revents: 0,
        });
        let thread = thread::spawn(move || {
            let _wake = wake;
            loop {
                match poll::poll(&mut fds, -1) {
                    Ok(_) => {}
                    Err(e) if e.errno() == 4 => continue, // EINTR
                    Err(_) => {
                        notify.wake();
                        break;
                    }
                }
                if fds[stop_index].revents != 0 {
                    break;
                }
                let failed = mixer
                    .revents(&fds[..stop_index])
                    .map(|f| f.intersects(poll::Flags::HUP | poll::Flags::ERR | poll::Flags::NVAL))
                    .unwrap_or(true);
                if failed || mixer.handle_events().is_err() {
                    notify.wake();
                    break;
                }
                notify.wake();
            }
        });
        Ok(Self {
            card: card.into(),
            stop,
            thread: Some(thread),
        })
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        let _ = self.stop.shutdown(Shutdown::Both);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub struct Backend {
    tx: Sender<Work>,
    pub events: Receiver<AudioResult>,
}
impl Backend {
    pub fn start(ctx: Option<eframe::egui::Context>) -> Self {
        let (tx, rx) = mpsc::channel();
        let (events, receiver) = mpsc::channel();
        let notify = Notify {
            tx: tx.clone(),
            pending: Arc::new(AtomicBool::new(false)),
        };
        thread::spawn(move || {
            let mut subscribed = false;
            let mut keep_awake_owner = ctx.is_none() || !crate::service::active();
            let mut watcher: Option<Watcher> = None;
            notify.wake();
            loop {
                let work = if subscribed {
                    rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(Duration::from_secs(5))
                };
                let (action, reply) = match work {
                    Ok(Work::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Ok(Work::Action(action, reply)) => (action, Some(reply)),
                    _ => (Action::Poll, None),
                };
                notify.pending.store(false, Ordering::Release);
                let result = (|| {
                    if !subscribed {
                        let wake = notify.clone();
                        native_audio::subscribe(move || wake.wake())?;
                        subscribed = true;
                    }
                    if let Action::KeepAwake(enabled) = action {
                        crate::preferences::set_keep_awake(enabled)?;
                        let service_active = crate::service::active();
                        keep_awake_owner = ctx.is_none() || !service_active;
                        if ctx.is_some() && service_active {
                            crate::service::restart()?;
                        }
                    }
                    let mut state = match action {
                        Action::Poll | Action::KeepAwake(_) => audio::maintain(),
                        Action::Enable => audio::enable(),
                        Action::Volume(value) => audio::volume(value),
                        Action::Mute(value) => audio::mute(value),
                        Action::MicrophoneVolume(value) => audio::microphone_volume(value),
                        Action::MicrophoneMute(value) => audio::microphone_mute(value),
                    }?;
                    if state.software {
                        if watcher.as_ref().is_none_or(|w| {
                            w.card != state.card
                                || w.thread.as_ref().is_none_or(|t| t.is_finished())
                        }) {
                            watcher = Some(Watcher::new(&state.card, notify.clone())?);
                        }
                    } else {
                        watcher = None;
                    }
                    native_audio::keep_awake(
                        &state.name,
                        state.keep_awake && state.software && keep_awake_owner,
                    )?;
                    state.keep_awake_active = if state.keep_awake {
                        native_audio::keep_awake_active(state.sink_index)?
                    } else {
                        false
                    };
                    Ok(state)
                })();
                if result.is_err() {
                    watcher = None;
                    native_audio::stop_keep_awake();
                    if !native_audio::connected() {
                        subscribed = false;
                        native_audio::reset();
                    }
                }
                if let Some(reply) = reply {
                    let _ = reply.send(result.clone());
                }
                let _ = events.send(result);
                if let Some(ctx) = &ctx {
                    ctx.request_repaint();
                }
            }
            drop(watcher);
            native_audio::reset();
        });
        Self {
            tx,
            events: receiver,
        }
    }
    pub fn request(&self, action: Action, reply: Sender<AudioResult>) {
        let _ = self.tx.send(Work::Action(action, reply));
    }
}
impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.tx.send(Work::Stop);
    }
}

pub fn daemon() -> Result<(), String> {
    let backend = Backend::start(None);
    let mut previous = String::new();
    while let Ok(event) = backend.events.recv() {
        let message = match event {
            Ok(s) if s.software => {
                "Proteção estéreo ativa; aguardando eventos ALSA/PipeWire.".into()
            }
            Ok(_) => "Mixer por software desativado; hardware preservado.".into(),
            Err(error) => error,
        };
        if message != previous {
            eprintln!("{message}");
            previous = message;
        }
    }
    Err("Monitor de áudio encerrado inesperadamente".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requer serviço/headset e HEADSET_DESK_LIVE_AUDIO_TEST=1"]
    fn live_keep_awake_with_service() {
        assert!(crate::identity::live_tests_enabled());
        assert!(crate::service::active());
        let before = crate::preferences::keep_awake();
        let backend = Backend::start(Some(eframe::egui::Context::default()));
        let run = |enabled| -> Result<audio::State, String> {
            let (send, receive) = mpsc::channel();
            backend.request(Action::KeepAwake(enabled), send);
            receive
                .recv_timeout(Duration::from_secs(15))
                .map_err(|e| e.to_string())?
        };
        let result = (|| -> Result<(), String> {
            run(true)?;
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            loop {
                let state = audio::inspect()?;
                if native_audio::keep_awake_active(state.sink_index)? {
                    break;
                }
                if std::time::Instant::now() > deadline {
                    return Err("Serviço não iniciou o fluxo silencioso".into());
                }
                thread::sleep(Duration::from_millis(30));
            }
            run(false)?;
            let state = audio::inspect()?;
            if native_audio::keep_awake_active(state.sink_index)? {
                return Err("Fluxo não encerrou ao desativar".into());
            }
            Ok(())
        })();
        let restored = run(before);
        result.expect("ativar/desativar pelo mesmo caminho da interface");
        restored.expect("restaurar preferência anterior");
    }
}
