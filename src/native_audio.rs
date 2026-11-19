//! Persistent connection to PipeWire-Pulse using the native libpulse protocol.
use libpulse_binding as pulse;
use pulse::{
    callbacks::ListResult,
    context::{Context, FlagSet, State},
    mainloop::threaded::Mainloop,
};
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::mpsc,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;
struct KeepAwake {
    stream: Rc<RefCell<pulse::stream::Stream>>,
    sink: String,
    _lock: std::fs::File,
}
pub struct Client {
    context: Context,
    mainloop: Mainloop,
    keep_awake: Option<KeepAwake>,
}

impl Client {
    fn connect() -> Result<Self> {
        let mut mainloop = Mainloop::new().ok_or("Não foi possível iniciar o áudio")?;
        let mut context = Context::new(&mainloop, crate::identity::NAME)
            .ok_or("Contexto de áudio indisponível")?;
        let (tx, rx) = mpsc::channel();
        context.set_state_callback(Some(Box::new(move || {
            let _ = tx.send(());
        })));
        context
            .connect(None, FlagSet::NOAUTOSPAWN, None)
            .map_err(|e| format!("Erro de áudio: {e:?}"))?;
        mainloop
            .start()
            .map_err(|e| format!("Erro de áudio: {e:?}"))?;
        let mut client = Self {
            context,
            mainloop,
            keep_awake: None,
        };
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let state = client.locked(|c| c.get_state());
            match state {
                State::Ready => return Ok(client),
                State::Failed | State::Terminated => {
                    return Err("Conexão com PipeWire-Pulse encerrada".into());
                }
                _ => {
                    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .map_err(|_| "Tempo esgotado ao conectar ao áudio")?;
                }
            }
        }
    }
    fn locked<T>(&mut self, f: impl FnOnce(&mut Context) -> T) -> T {
        self.mainloop.lock();
        let result = f(&mut self.context);
        self.mainloop.unlock();
        result
    }
    fn sinks(&mut self) -> Result<String> {
        let (tx, rx) = mpsc::channel();
        let mut items: Vec<Value> = Vec::new();
        let mut op = self.locked(|c| c.introspect().get_sink_info_list(move |result| {
            match result {
                ListResult::Item(s) => {
                    let prop = |key| s.proplist.get_str(key).unwrap_or_default();
                    if prop("device.vendor.id") != "0x040b" || prop("device.product.id") != "0x0897" { return; }
                    let mut flags = Vec::new();
                    if s.flags.contains(pulse::def::SinkFlagSet::HW_VOLUME_CTRL) { flags.push("HW_VOLUME_CTRL"); }
                    if s.flags.contains(pulse::def::SinkFlagSet::HW_MUTE_CTRL) { flags.push("HW_MUTE_CTRL"); }
                    let volume: serde_json::Map<String, Value> = s.volume.get().iter().enumerate()
                        .map(|(i, v)| (i.to_string(), json!({"value": v.0}))).collect();
                    items.push(json!({ "index":s.index, "name":s.name, "driver":s.driver, "mute":s.mute,
                        "properties":{"device.vendor.id":prop("device.vendor.id"), "device.product.id":prop("device.product.id"), "alsa.card":prop("alsa.card")},
                        "flags":flags, "volume":volume }));
                }
                ListResult::End => { let _ = tx.send(Ok(serde_json::to_string(&items).unwrap())); }
                ListResult::Error => { let _ = tx.send(Err("Falha ao consultar saídas de áudio".into())); }
            }
        }));
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Tempo esgotado ao consultar saídas".into())
            .and_then(|r| r);
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        result
    }
    fn sources(&mut self) -> Result<String> {
        let (tx, rx) = mpsc::channel();
        let mut items: Vec<Value> = Vec::new();
        let mut op = self.locked(|c| c.introspect().get_source_info_list(move |result| {
            match result {
                ListResult::Item(source) => {
                    let prop = |key| source.proplist.get_str(key).unwrap_or_default();
                    if prop("device.vendor.id") != "0x040b" || prop("device.product.id") != "0x0897" || source.monitor_of_sink.is_some() { return; }
                    items.push(json!({"name":source.name, "driver":source.driver, "card":prop("alsa.card"),
                        "mute":source.mute, "volumes":source.volume.get().iter().map(|v| v.0).collect::<Vec<_>>() }));
                }
                ListResult::End => { let _ = tx.send(Ok(serde_json::to_string(&items).unwrap())); }
                ListResult::Error => { let _ = tx.send(Err("Falha ao consultar microfone".into())); }
            }
        }));
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Tempo esgotado ao consultar microfone".into())
            .and_then(|r| r);
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        result
    }
    fn microphone_volume(&mut self, name: &str, channels: u8, percent: f32) -> Result<()> {
        let mut volumes = pulse::volume::ChannelVolumes::default();
        volumes.set(
            channels,
            pulse::volume::Volume(
                (percent / 100.0 * pulse::volume::Volume::NORMAL.0 as f32).round() as u32,
            ),
        );
        let (tx, rx) = mpsc::channel();
        let mut op = self.locked(|c| {
            c.introspect().set_source_volume_by_name(
                name,
                &volumes,
                Some(Box::new(move |ok| {
                    let _ = tx.send(ok);
                })),
            )
        });
        let result = rx.recv_timeout(Duration::from_secs(5));
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        if result == Ok(true) {
            Ok(())
        } else {
            Err("Não foi possível ajustar o microfone".into())
        }
    }
    fn microphone_mute(&mut self, name: &str, muted: bool) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let mut op = self.locked(|c| {
            c.introspect().set_source_mute_by_name(
                name,
                muted,
                Some(Box::new(move |ok| {
                    let _ = tx.send(ok);
                })),
            )
        });
        let result = rx.recv_timeout(Duration::from_secs(5));
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        if result == Ok(true) {
            Ok(())
        } else {
            Err("Não foi possível silenciar o microfone".into())
        }
    }
    fn volume(&mut self, name: &str, percent: f32) -> Result<()> {
        let mut volumes = pulse::volume::ChannelVolumes::default();
        volumes.set(
            2,
            pulse::volume::Volume(
                (percent / 100.0 * pulse::volume::Volume::NORMAL.0 as f32).round() as u32,
            ),
        );
        let (tx, rx) = mpsc::channel();
        let mut op = self.locked(|c| {
            c.introspect().set_sink_volume_by_name(
                name,
                &volumes,
                Some(Box::new(move |ok| {
                    let _ = tx.send(ok);
                })),
            )
        });
        let result = rx.recv_timeout(Duration::from_secs(5));
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        if result == Ok(true) {
            Ok(())
        } else {
            Err("Não foi possível alterar o volume".into())
        }
    }
    fn mute(&mut self, name: &str, muted: bool) -> Result<()> {
        let (tx, rx) = mpsc::channel();
        let mut op = self.locked(|c| {
            c.introspect().set_sink_mute_by_name(
                name,
                muted,
                Some(Box::new(move |ok| {
                    let _ = tx.send(ok);
                })),
            )
        });
        let result = rx.recv_timeout(Duration::from_secs(5));
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        if result == Ok(true) {
            Ok(())
        } else {
            Err("Não foi possível alterar o mudo".into())
        }
    }
    fn subscribe(&mut self, notify: impl Fn() + Send + 'static) -> Result<()> {
        use pulse::context::subscribe::{Facility, InterestMaskSet};
        let (tx, rx) = mpsc::channel();
        let notify = std::sync::Arc::new(notify);
        let state_notify = notify.clone();
        self.locked(|c| c.set_state_callback(Some(Box::new(move || state_notify()))));
        self.locked(|c| {
            c.set_subscribe_callback(Some(Box::new(move |facility, _, _| {
                if matches!(
                    facility,
                    Some(
                        Facility::Sink
                            | Facility::Source
                            | Facility::SinkInput
                            | Facility::Server
                            | Facility::Card
                    )
                ) {
                    notify();
                }
            })))
        });
        let mut op = self.locked(|c| {
            c.subscribe(
                InterestMaskSet::SINK
                    | InterestMaskSet::SOURCE
                    | InterestMaskSet::SINK_INPUT
                    | InterestMaskSet::SERVER
                    | InterestMaskSet::CARD,
                move |ok| {
                    let _ = tx.send(ok);
                },
            )
        });
        let result = rx.recv_timeout(Duration::from_secs(5));
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        if result == Ok(true) {
            Ok(())
        } else {
            Err("Não foi possível assinar eventos de áudio".into())
        }
    }
    fn stop_keep_awake(&mut self) {
        self.mainloop.lock();
        if let Some(keep) = self.keep_awake.take() {
            let mut stream = keep.stream.borrow_mut();
            stream.set_write_callback(None);
            stream.set_state_callback(None);
            let _ = stream.disconnect();
            drop(stream);
            drop(keep);
        }
        self.mainloop.unlock();
    }
    fn keep_awake(&mut self, name: &str, enabled: bool) -> Result<()> {
        if !enabled {
            self.stop_keep_awake();
            return Ok(());
        }
        self.mainloop.lock();
        let already = self.keep_awake.as_ref().is_some_and(|k| {
            k.sink == name && k.stream.borrow().get_state() == pulse::stream::State::Ready
        });
        self.mainloop.unlock();
        if already {
            return Ok(());
        }
        self.stop_keep_awake();
        let directory = crate::preferences::lock_directory()?;
        std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let lock = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(directory.join("keep-awake.lock"))
            .map_err(|e| e.to_string())?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(()), // Another app/service owns the stream.
            Err(error) => return Err(format!("Falha ao reservar fluxo silencioso: {error}")),
        }
        let (tx, rx) = mpsc::channel();
        let spec = pulse::sample::Spec {
            format: pulse::sample::Format::S16le,
            channels: 2,
            rate: 48000,
        };
        let mut props =
            pulse::proplist::Proplist::new().ok_or("Propriedades de áudio indisponíveis")?;
        props
            .set_str("application.id", "local.headset-desk.keepawake")
            .map_err(|_| "Falha ao identificar fluxo")?;
        props
            .set_str("media.role", "production")
            .map_err(|_| "Falha ao definir função do fluxo")?;
        self.mainloop.lock();
        let created = pulse::stream::Stream::new_with_proplist(
            &mut self.context,
            "Headset Desk — fluxo silencioso para dispositivo compatível",
            &spec,
            None,
            &mut props,
        );
        let Some(created) = created else {
            self.mainloop.unlock();
            return Err("Não foi possível criar o fluxo silencioso".into());
        };
        let stream = Rc::new(RefCell::new(created));
        let weak = Rc::downgrade(&stream);
        stream
            .borrow_mut()
            .set_write_callback(Some(Box::new(move |requested| {
                const SILENCE: [u8; 16384] = [0; 16384];
                if let Some(stream) = weak.upgrade() {
                    let mut remaining = requested - requested % 4;
                    while remaining > 0 {
                        let size = remaining.min(SILENCE.len());
                        if stream
                            .borrow_mut()
                            .write_copy(&SILENCE[..size], 0, pulse::stream::SeekMode::Relative)
                            .is_err()
                        {
                            break;
                        }
                        remaining -= size;
                    }
                }
            })));
        stream
            .borrow_mut()
            .set_state_callback(Some(Box::new(move || {
                let _ = tx.send(());
            })));
        let attributes = pulse::def::BufferAttr {
            maxlength: 384000,
            tlength: 192000,
            prebuf: u32::MAX,
            minreq: 48000,
            fragsize: u32::MAX,
        };
        let result = stream.borrow_mut().connect_playback(
            Some(name),
            Some(&attributes),
            pulse::stream::FlagSet::DONT_MOVE,
            None,
            None,
        );
        self.keep_awake = Some(KeepAwake {
            stream: stream.clone(),
            sink: name.into(),
            _lock: lock,
        });
        drop(stream);
        self.mainloop.unlock();
        if let Err(error) = result {
            self.stop_keep_awake();
            return Err(format!("Falha ao conectar silêncio ao headset: {error:?}"));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.mainloop.lock();
            let state = self
                .keep_awake
                .as_ref()
                .unwrap()
                .stream
                .borrow()
                .get_state();
            self.mainloop.unlock();
            match state {
                pulse::stream::State::Ready => return Ok(()),
                pulse::stream::State::Failed | pulse::stream::State::Terminated => {
                    self.stop_keep_awake();
                    return Err("O fluxo silencioso foi encerrado".into());
                }
                _ => {
                    if rx
                        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                        .is_err()
                    {
                        self.stop_keep_awake();
                        return Err("Tempo esgotado ao iniciar fluxo silencioso".into());
                    }
                }
            }
        }
    }
    fn keep_awake_active(&mut self, sink: u32) -> Result<bool> {
        let (tx, rx) = mpsc::channel();
        let mut found = false;
        let mut op = self.locked(|c| {
            c.introspect()
                .get_sink_input_info_list(move |result| match result {
                    ListResult::Item(input) => {
                        if input.sink == sink
                            && !input.corked
                            && input
                                .proplist
                                .get_str("application.id")
                                .as_deref()
                                .is_some_and(|id| {
                                    matches!(
                                        id,
                                        "local.headset-desk.keepawake"
                                            | "local.havit-fuxi-h3.keepawake"
                                    )
                                })
                        {
                            found = true;
                        }
                    }
                    ListResult::End => {
                        let _ = tx.send(Ok(found));
                    }
                    ListResult::Error => {
                        let _ = tx.send(Err("Falha ao verificar fluxo silencioso".into()));
                    }
                })
        });
        let result = rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Tempo esgotado ao verificar fluxo".into())
            .and_then(|r| r);
        self.mainloop.lock();
        op.cancel();
        drop(op);
        self.mainloop.unlock();
        result
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.stop_keep_awake();
        self.locked(|c| {
            c.set_subscribe_callback(None);
            c.set_state_callback(None);
            c.disconnect();
        });
        self.mainloop.stop();
    }
}
thread_local! { static CLIENT: RefCell<Option<Client>> = const { RefCell::new(None) }; }
fn with<T>(f: impl FnOnce(&mut Client) -> Result<T>) -> Result<T> {
    CLIENT.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_mut().is_some_and(|c| {
            c.locked(|c| matches!(c.get_state(), State::Failed | State::Terminated))
        }) {
            *slot = None;
        }
        if slot.is_none() {
            *slot = Some(Client::connect()?);
        }
        f(slot.as_mut().unwrap())
    })
}
pub fn sinks() -> Result<String> {
    with(|c| c.sinks())
}
pub fn volume(name: &str, value: f32) -> Result<()> {
    with(|c| c.volume(name, value))
}
pub fn mute(name: &str, value: bool) -> Result<()> {
    with(|c| c.mute(name, value))
}
pub fn subscribe(notify: impl Fn() + Send + 'static) -> Result<()> {
    with(|c| c.subscribe(notify))
}
pub fn reset() {
    CLIENT.with(|c| {
        c.borrow_mut().take();
    });
}

pub fn connected() -> bool {
    CLIENT.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .is_some_and(|c| c.locked(|c| c.get_state() == State::Ready))
    })
}

pub fn keep_awake(name: &str, enabled: bool) -> Result<()> {
    with(|c| c.keep_awake(name, enabled))
}
pub fn keep_awake_active(sink: u32) -> Result<bool> {
    with(|c| c.keep_awake_active(sink))
}

pub fn stop_keep_awake() {
    CLIENT.with(|slot| {
        if let Some(client) = slot.borrow_mut().as_mut() {
            client.stop_keep_awake();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requer headset conectado e HEADSET_DESK_LIVE_AUDIO_TEST=1"]
    fn live_silent_keep_awake() {
        assert!(crate::identity::live_tests_enabled());
        let before = crate::audio::inspect().unwrap();
        assert!(before.software);
        struct Cleanup;
        impl Drop for Cleanup {
            fn drop(&mut self) {
                stop_keep_awake();
            }
        }
        let _cleanup = Cleanup;
        keep_awake(&before.name, true).unwrap();
        std::thread::sleep(Duration::from_millis(1200));
        assert!(keep_awake_active(before.sink_index).unwrap());
        with(|c| {
            c.mainloop.lock();
            let target = c
                .keep_awake
                .as_ref()
                .unwrap()
                .stream
                .borrow()
                .get_device_name()
                .map(|n| n.into_owned());
            c.mainloop.unlock();
            assert_eq!(target.as_deref(), Some(before.name.as_str()));
            Ok(())
        })
        .unwrap();
        let after = crate::audio::inspect().unwrap();
        assert_eq!(before.volume, after.volume);
        assert_eq!(before.muted, after.muted);
        keep_awake(&before.name, false).unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while keep_awake_active(before.sink_index).unwrap() {
            assert!(
                Instant::now() < deadline,
                "O servidor não removeu o fluxo silencioso"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

pub fn sources() -> Result<String> {
    with(|c| c.sources())
}
pub fn microphone_volume(name: &str, channels: u8, percent: f32) -> Result<()> {
    with(|c| c.microphone_volume(name, channels, percent))
}
pub fn microphone_mute(name: &str, muted: bool) -> Result<()> {
    with(|c| c.microphone_mute(name, muted))
}
