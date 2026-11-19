use alsa::mixer::{Mixer, Selem, SelemChannelId};
use serde_json::Value;
use std::{
    env, fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

type Result<T> = std::result::Result<T, String>;
const MARKER: &str = "Managed by headset-desk";

#[derive(Clone, Debug)]
pub struct Microphone {
    pub name: String,
    pub channels: u8,
    pub volume: f32,
    pub muted: bool,
}
#[derive(Clone, Debug)]
pub struct State {
    pub name: String,
    pub sink_index: u32,
    pub keep_awake: bool,
    pub keep_awake_active: bool,
    pub card: String,
    pub volume: f32,
    pub muted: bool,
    pub software: bool,
    pub microphone: Option<Microphone>,
}

fn command(program: &str, args: &[&str]) -> Result<String> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Não foi possível executar {program}: {e}"))?;
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let out = thread::spawn(move || {
        let mut s = String::new();
        let _ = stdout.read_to_string(&mut s);
        s
    });
    let err = thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < Duration::from_secs(8) => {
                thread::sleep(Duration::from_millis(30))
            }
            other => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{program}: tempo esgotado ou erro ao aguardar: {other:?}"
                ));
            }
        }
    };
    let output = out.join().unwrap_or_default();
    let error = err.join().unwrap_or_default();
    if status.success() {
        Ok(output)
    } else {
        Err(format!("{program}: {}", error.trim()))
    }
}

fn parse_sinks(data: &str) -> Result<State> {
    let list: Value =
        serde_json::from_str(data).map_err(|e| format!("Resposta de áudio inválida: {e}"))?;
    let matches: Vec<_> = list
        .as_array()
        .ok_or("Lista de saídas inválida")?
        .iter()
        .filter(|sink| {
            let p = &sink["properties"];
            p["device.vendor.id"] == "0x040b"
                && p["device.product.id"] == "0x0897"
                && sink["driver"] == "PipeWire"
        })
        .collect();
    if matches.len() != 1 {
        return Err(
            "Conecte um único dongle compatível (USB 040b:0897) com saída PipeWire ativa.".into(),
        );
    }
    let sink = matches[0];
    let card = sink["properties"]["alsa.card"]
        .as_str()
        .ok_or("Placa ALSA não identificada")?;
    if card.is_empty() || !card.bytes().all(|b| b.is_ascii_digit()) {
        return Err("Índice ALSA inválido".into());
    }
    let path = fs::canonicalize(format!("/sys/class/sound/card{card}/device"))
        .map_err(|e| e.to_string())?;
    if !path.ancestors().any(crate::is_headset) {
        return Err("A placa ALSA não corresponde ao dongle 040b:0897".into());
    }
    let channels = sink["volume"].as_object().ok_or("Volume indisponível")?;
    let values: Vec<_> = channels
        .values()
        .filter_map(|v| v["value"].as_u64())
        .collect();
    if values.len() != 2 {
        return Err("Esperada uma saída estéreo com dois canais".into());
    }
    let hardware = sink["flags"]
        .as_array()
        .ok_or("Flags da saída indisponíveis")?
        .iter()
        .any(|v| v == "HW_VOLUME_CTRL" || v == "HW_MUTE_CTRL");
    Ok(State {
        microphone: None,
        sink_index: sink["index"].as_u64().ok_or("Índice de saída ausente")? as u32,
        keep_awake: crate::preferences::keep_awake(),
        keep_awake_active: false,
        name: sink["name"].as_str().ok_or("Nome da saída ausente")?.into(),
        card: card.into(),
        volume: (*values.iter().max().unwrap() as f32 / 65536.0 * 100.0).clamp(0.0, 100.0),
        muted: sink["mute"]
            .as_bool()
            .ok_or("Estado de mudo indisponível")?,
        software: !hardware,
    })
}

pub fn inspect() -> Result<State> {
    let mut state = parse_sinks(&crate::native_audio::sinks()?)?;
    state.microphone = crate::native_audio::sources()
        .ok()
        .and_then(|data| parse_microphone(&data, &state.card));
    Ok(state)
}

fn parse_microphone(data: &str, card: &str) -> Option<Microphone> {
    let sources: Value = serde_json::from_str(data).ok()?;
    let matches: Vec<_> = sources
        .as_array()?
        .iter()
        .filter(|source| source["card"] == card && source["driver"] == "PipeWire")
        .collect();
    if matches.len() != 1 {
        return None;
    }
    let source = matches[0];
    let levels: Vec<_> = source["volumes"]
        .as_array()?
        .iter()
        .map(Value::as_u64)
        .collect::<Option<_>>()?;
    if levels.is_empty() || levels.len() > 32 {
        return None;
    }
    Some(Microphone {
        name: source["name"].as_str()?.into(),
        channels: levels.len() as u8,
        volume: (*levels.iter().max()? as f32 / 65536.0 * 100.0).clamp(0.0, 100.0),
        muted: source["mute"].as_bool()?,
    })
}
pub fn microphone_volume(percent: f32) -> Result<State> {
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return Err("Microfone deve estar entre 0 e 100%".into());
    }
    let state = inspect()?;
    let microphone = state
        .microphone
        .as_ref()
        .ok_or("Microfone do dispositivo compatível indisponível")?;
    crate::native_audio::microphone_volume(&microphone.name, microphone.channels, percent)?;
    maintain()
}
pub fn microphone_mute(muted: bool) -> Result<State> {
    let state = inspect()?;
    let microphone = state
        .microphone
        .as_ref()
        .ok_or("Microfone do dispositivo compatível indisponível")?;
    crate::native_audio::microphone_mute(&microphone.name, muted)?;
    maintain()
}

fn pin_hardware(state: &State) -> Result<()> {
    // Revalidate the physical device before every hardware write (card numbers can change).
    let path = fs::canonicalize(format!("/sys/class/sound/card{}/device", state.card))
        .map_err(|e| e.to_string())?;
    if !path.ancestors().any(crate::is_headset) || !state.software {
        return Err("Mixer por software não confirmado; hardware preservado".into());
    }
    let mixer = Mixer::new(&format!("hw:{}", state.card), false).map_err(|e| e.to_string())?;
    let mut count = 0;
    for elem in mixer.iter().filter_map(Selem::new) {
        if elem.get_id().get_name().map_err(|e| e.to_string())? != "PCM"
            || !elem.has_playback_volume()
        {
            continue;
        }
        count += 1;
        let (_, max) = elem.get_playback_volume_range();
        let channels: Vec<_> = SelemChannelId::all()
            .iter()
            .copied()
            .filter(|&c| elem.has_playback_channel(c))
            .collect();
        for channel in &channels {
            if elem
                .get_playback_volume(*channel)
                .map_err(|e| e.to_string())?
                != max
            {
                elem.set_playback_volume(*channel, max)
                    .map_err(|e| e.to_string())?;
            }
        }
        for channel in &channels {
            if elem
                .get_playback_volume(*channel)
                .map_err(|e| e.to_string())?
                != max
            {
                return Err("O headset não confirmou o volume PCM máximo".into());
            }
        }
    }
    if count == 0 {
        return Err("Nenhum controle PCM de reprodução foi encontrado".into());
    }
    Ok(())
}

pub fn maintain() -> Result<State> {
    let state = inspect()?;
    if state.software {
        pin_hardware(&state)?;
    }
    Ok(state)
}

pub fn volume(percent: f32) -> Result<State> {
    if !percent.is_finite() || !(0.0..=100.0).contains(&percent) {
        return Err("Volume deve estar entre 0 e 100%".into());
    }
    let state = inspect()?;
    if !state.software {
        return Err("Ative a correção antes de ajustar o volume".into());
    }
    crate::native_audio::volume(&state.name, percent)?;
    maintain()
}

pub fn mute(muted: bool) -> Result<State> {
    let state = inspect()?;
    if !state.software {
        return Err("Ative a correção antes de usar mudo".into());
    }
    crate::native_audio::mute(&state.name, muted)?;
    maintain()
}

fn config(version: &str) -> Result<(&'static str, String)> {
    let version = version
        .lines()
        .find_map(|line| line.split_whitespace().find(|word| word.starts_with("0.")))
        .ok_or("Versão do WirePlumber não reconhecida")?;
    let minor = version
        .split('.')
        .nth(1)
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or("Versão inválida")?;
    if minor == 4 {
        Ok((
            "main.lua.d/99-headset-desk.lua",
            format!(
                r#"-- {MARKER}
table.insert(alsa_monitor.rules, {{
  matches = {{ {{
    {{ "device.vendor.id", "equals", "0x040b" }},
    {{ "device.product.id", "equals", "0x0897" }},
  }} }},
  apply_properties = {{
    ["api.alsa.soft-mixer"] = true,
    ["api.alsa.ignore-dB"] = true,
  }},
}})
"#
            ),
        ))
    } else if minor >= 5 {
        Ok((
            "wireplumber.conf.d/99-headset-desk.conf",
            format!(
                r#"# {MARKER}
monitor.alsa.rules = [ {{
  matches = [ {{ device.vendor.id = "0x040b" device.product.id = "0x0897" }} ]
  actions = {{ update-props = {{ api.alsa.soft-mixer = true api.alsa.ignore-dB = true }} }}
}} ]
"#
            ),
        ))
    } else {
        Err("WirePlumber 0.4 ou mais recente é necessário".into())
    }
}

fn rule_path(root: &std::path::Path, relative: &str, content: &str) -> Result<PathBuf> {
    let new = root.join(relative);
    if new.exists() {
        return Ok(new);
    }
    // Keep a recognized pre-rename rule in place instead of creating a duplicate.
    let legacy = root.join(relative.replace("headset-desk", "havit-fuxi-h3"));
    if legacy.exists() {
        let expected = content.replace("Managed by headset-desk", "Managed by havit-fuxi-h3");
        if fs::read_to_string(&legacy).map_err(|e| e.to_string())? != expected {
            return Err(format!(
                "Regra legada personalizada preservada; revise antes de ativar: {}",
                legacy.display()
            ));
        }
        return Ok(legacy);
    }
    Ok(new)
}

pub fn enable() -> Result<State> {
    let before = inspect()?;
    let (relative, content) = config(&command("wireplumber", &["--version"])?)?;
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|p| PathBuf::from(p).join(".config")))
        .ok_or("Diretório de configuração do usuário indisponível")?;
    let path = rule_path(&base.join("wireplumber"), relative, &content)?;
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let content = if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("99-havit-fuxi-h3."))
    {
        content.replace("Managed by headset-desk", "Managed by havit-fuxi-h3")
    } else {
        content
    };
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            file.write_all(content.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if fs::read_to_string(&path).map_err(|e| e.to_string())? != content {
                return Err(format!("Arquivo existente preservado: {}", path.display()));
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    command("systemctl", &["--user", "restart", "wireplumber"]).map_err(|e| {
        format!(
            "Configuração salva em {}. Reinicie o WirePlumber: {e}",
            path.display()
        )
    })?;
    let start = Instant::now();
    let mut last_error = String::new();
    while start.elapsed() < Duration::from_secs(12) {
        match inspect() {
            Ok(state) if state.software => {
                // Mute in software before raising hardware levels, then restore the user's state.
                crate::native_audio::mute(&state.name, true)?;
                pin_hardware(&state)?;
                crate::native_audio::volume(&state.name, before.volume)?;
                crate::native_audio::mute(&state.name, before.muted)?;
                return maintain();
            }
            Ok(_) => last_error = "A saída ainda usa volume de hardware".into(),
            Err(e) => last_error = e,
        }
        thread::sleep(Duration::from_millis(300));
    }
    Err(format!(
        "Configuração salva, mas a correção não foi confirmada: {last_error}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_rules_are_reused_only_when_unchanged() {
        let root = std::env::temp_dir().join(format!("headset-desk-rules-{}", std::process::id()));
        let (relative, content) = config("wireplumber 0.5.8").unwrap();
        let legacy = root.join(relative.replace("headset-desk", "havit-fuxi-h3"));
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(
            &legacy,
            content.replace("Managed by headset-desk", "Managed by havit-fuxi-h3"),
        )
        .unwrap();
        assert_eq!(rule_path(&root, relative, &content).unwrap(), legacy);
        fs::write(&legacy, "custom rule").unwrap();
        assert!(rule_path(&root, relative, &content).is_err());
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "custom rule");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn microphone_selection_requires_a_unique_source_on_the_same_card() {
        let source = r#"{"name":"fuxi_input","card":"1","driver":"PipeWire","mute":false,"volumes":[32768]}"#;
        let parsed = parse_microphone(&format!("[{source}]"), "1").unwrap();
        assert_eq!(parsed.channels, 1);
        assert_eq!(parsed.volume, 50.0);
        assert!(parse_microphone(&format!("[{source}]"), "2").is_none());
        assert!(parse_microphone(&format!("[{source},{source}]"), "1").is_none());
        assert!(parse_microphone("[]", "1").is_none());
        assert!(microphone_volume(f32::NAN).is_err());
        assert!(microphone_volume(101.0).is_err());
    }
    #[test]
    #[ignore = "Requer headset e HEADSET_DESK_LIVE_AUDIO_TEST=1; restaura os controles"]
    fn live_microphone_controls() {
        assert!(crate::identity::live_tests_enabled());
        let before = inspect().unwrap();
        let mic = before
            .microphone
            .clone()
            .expect("Microfone Fuxi-H3 disponível");
        let result = (|| -> Result<()> {
            let changed = microphone_volume(50.0)?;
            if (changed.microphone.ok_or("Microfone ausente")?.volume - 50.0).abs() > 1.0 {
                return Err("Volume não confirmado".into());
            }
            let changed = microphone_mute(true)?;
            if !changed.microphone.ok_or("Microfone ausente")?.muted {
                return Err("Mudo não confirmado".into());
            }
            if changed.volume != before.volume || changed.muted != before.muted {
                return Err("Controle do microfone alterou a saída".into());
            }
            Ok(())
        })();
        let restored_volume = microphone_volume(mic.volume);
        let restored_mute = microphone_mute(mic.muted);
        result.expect("controles do microfone");
        restored_volume.expect("restaurar ganho");
        restored_mute.expect("restaurar mudo");
    }
    #[test]
    fn config_matches_only_the_headset_in_both_versions() {
        for version in [
            "wireplumber\nCompiled with libwireplumber 0.4.17",
            "wireplumber 0.5.8",
        ] {
            let (path, text) = config(version).unwrap();
            assert!(text.contains("0x040b") && text.contains("0x0897"));
            assert!(text.contains("api.alsa.soft-mixer"));
            assert_eq!(path.ends_with(".lua"), version.contains("0.4."));
        }
        assert!(config("wireplumber 0.3.0").is_err());
    }
    #[test]
    #[ignore = "Altera o áudio real e requer HEADSET_DESK_LIVE_AUDIO_TEST=1"]
    fn live_audio_correction() {
        assert!(crate::identity::live_tests_enabled());
        let before = inspect().expect("headset conectado");
        let result = (|| -> Result<()> {
            let state = enable()?;
            assert!(state.software);
            let state = volume(35.0)?;
            assert!((state.volume - 35.0).abs() < 1.0);
            assert!(mute(true)?.muted);
            let mixer =
                Mixer::new(&format!("hw:{}", state.card), false).map_err(|e| e.to_string())?;
            let mut count = 0;
            for elem in mixer.iter().filter_map(Selem::new) {
                if elem.get_id().get_name().unwrap() != "PCM" || !elem.has_playback_volume() {
                    continue;
                }
                count += 1;
                let (_, max) = elem.get_playback_volume_range();
                for &channel in SelemChannelId::all() {
                    if elem.has_playback_channel(channel) {
                        assert_eq!(elem.get_playback_volume(channel).unwrap(), max);
                    }
                }
            }
            assert!(count >= 2, "Esperados os dois controles PCM do Fuxi-H3");
            Ok(())
        })();
        // Restore the pre-test software volume and mute even if an operation failed.
        let restored_volume = volume(before.volume);
        let restored_mute = mute(before.muted);
        result.expect("correção e controle de áudio");
        restored_volume.expect("restaurar volume");
        restored_mute.expect("restaurar mudo");
    }
    #[test]
    fn rejects_invalid_volume_without_touching_audio() {
        for value in [f32::NAN, f32::INFINITY, -1.0, 101.0] {
            assert!(volume(value).unwrap_err().contains("entre 0 e 100"));
        }
    }
    #[test]
    fn rejects_unrelated_and_ambiguous_devices() {
        assert!(parse_sinks("[]").is_err());
        assert!(parse_sinks(r#"[{"driver":"PipeWire","properties":{"device.vendor.id":"0x8086","device.product.id":"0x0897"}}]"#).is_err());
        let sink = r#"{"driver":"PipeWire","properties":{"device.vendor.id":"0x040b","device.product.id":"0x0897"}}"#;
        assert!(parse_sinks(&format!("[{sink},{sink}]")).is_err());
    }
}
