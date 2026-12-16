//! Reads only battery measurements explicitly associated with the headset.
use std::{
    collections::HashMap,
    fs,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, block_on, connection::Builder};

type Properties = HashMap<String, OwnedVariant>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

#[derive(Clone, Debug)]
pub enum Report {
    Level { percent: f32, source: &'static str },
    Unavailable(String),
    Error(String),
}

fn model_matches(name: &str) -> bool {
    let normalized: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    normalized == "fuxih3" || normalized == "havitfuxih3"
}

fn percentage(value: f64) -> Option<f32> {
    (value.is_finite() && (0.0..=100.0).contains(&value)).then_some(value as f32)
}

fn text<'a>(props: &'a Properties, key: &str) -> Option<&'a str> {
    props.get(key).and_then(|v| <&str>::try_from(v).ok())
}

fn bluez(objects: &Objects) -> Option<Report> {
    let mut values = Vec::new();
    for interfaces in objects.values() {
        let Some(device) = interfaces.get("org.bluez.Device1") else {
            continue;
        };
        if !["Name", "Alias"]
            .iter()
            .any(|key| text(device, key).is_some_and(model_matches))
        {
            continue;
        }
        if !device
            .get("Connected")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false)
        {
            continue;
        }
        let Some(percent) = interfaces
            .get("org.bluez.Battery1")
            .and_then(|p| p.get("Percentage"))
            .and_then(|v| u8::try_from(v).ok())
            .and_then(|v| percentage(v as f64))
        else {
            continue;
        };
        values.push(percent);
    }
    if values.len() == 1 {
        Some(Report::Level {
            percent: values[0],
            source: "Bluetooth / BlueZ",
        })
    } else {
        None
    }
}

fn sysfs() -> Option<Report> {
    let mut values = Vec::new();
    for item in fs::read_dir("/sys/class/power_supply").ok()?.flatten() {
        let path = item.path();
        let model = fs::read_to_string(path.join("model_name")).unwrap_or_default();
        let related = fs::canonicalize(path.join("device"))
            .ok()
            .is_some_and(|d| d.ancestors().any(crate::is_headset));
        if !related && !model_matches(model.trim()) {
            continue;
        }
        let percent = fs::read_to_string(path.join("capacity"))
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .and_then(percentage);
        if let Some(percent) = percent {
            values.push(percent);
        }
    }
    if values.len() == 1 {
        Some(Report::Level {
            percent: values[0],
            source: "Sensor do Linux",
        })
    } else {
        None
    }
}

async fn upower(connection: &Connection) -> zbus::Result<Option<Report>> {
    let proxy = Proxy::new(
        connection,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
    )
    .await?;
    let devices: Vec<OwnedObjectPath> = proxy.call("EnumerateDevices", &()).await?;
    let mut values = Vec::new();
    for path in devices {
        let proxy = Proxy::new(
            connection,
            "org.freedesktop.UPower",
            path.as_str(),
            "org.freedesktop.DBus.Properties",
        )
        .await?;
        let properties: Properties = proxy
            .call("GetAll", &("org.freedesktop.UPower.Device",))
            .await?;
        if !text(&properties, "Model").is_some_and(model_matches) {
            continue;
        }
        let present = properties
            .get("IsPresent")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        let host_battery = properties
            .get("PowerSupply")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if !present || host_battery {
            continue;
        }
        if let Some(percent) = properties
            .get("Percentage")
            .and_then(|v| f64::try_from(v).ok())
            .and_then(percentage)
        {
            values.push(percent);
        }
    }
    Ok(if values.len() == 1 {
        Some(Report::Level {
            percent: values[0],
            source: "UPower",
        })
    } else {
        None
    })
}

pub fn inspect() -> Report {
    if let Some(value) = sysfs() {
        return value;
    }
    block_on(async {
        let connection = match Builder::system()
            .method_timeout(Duration::from_secs(3))
            .build()
            .await
        {
            Ok(connection) => connection,
            Err(_) => return Report::Error("Sem acesso ao serviço de bateria do Linux.".into()),
        };
        if let Ok(proxy) = Proxy::new(
            &connection,
            "org.bluez",
            "/",
            "org.freedesktop.DBus.ObjectManager",
        )
        .await
            && let Ok(objects) = proxy.call::<_, _, Objects>("GetManagedObjects", &()).await
            && let Some(value) = bluez(&objects)
        {
            return value;
        }
        if let Ok(Some(value)) = upower(&connection).await {
            return value;
        }
        Report::Unavailable(
            "O dongle USB não informou a bateria. No Bluetooth, a porcentagem aparece se o headset a disponibilizar.".into(),
        )
    })
}

enum Request {
    Refresh,
    Stop,
}
pub struct Monitor {
    tx: Sender<Request>,
    pub events: Receiver<Report>,
}
impl Monitor {
    pub fn start(ctx: eframe::egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let (send, events) = mpsc::channel();
        thread::spawn(move || {
            loop {
                if send.send(inspect()).is_err() {
                    break;
                }
                ctx.request_repaint();
                match rx.recv_timeout(Duration::from_secs(60)) {
                    Ok(Request::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    _ => {}
                }
            }
        });
        Self { tx, events }
    }
    pub fn refresh(&self) {
        let _ = self.tx.send(Request::Refresh);
    }
}
impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.tx.send(Request::Stop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accepts_specific_headset_model_and_valid_percentages() {
        assert!(model_matches("HAVIT Fuxi-H3"));
        assert!(model_matches("Fuxi-H3"));
        assert!(!model_matches("BAT1"));
        assert!(!model_matches("Fuxi-H3 Plus"));
        assert_eq!(percentage(0.0), Some(0.0));
        assert_eq!(percentage(100.0), Some(100.0));
        assert_eq!(percentage(101.0), None);
        assert_eq!(percentage(f64::NAN), None);
    }
    #[test]
    fn bluetooth_requires_connection_and_actual_measurement() {
        use zbus::Str;
        let mut props = Properties::new();
        props.insert("Name".into(), OwnedVariant::from(Str::from("Fuxi-H3")));
        props.insert("Connected".into(), OwnedVariant::from(false));
        let battery = HashMap::from([("Percentage".into(), OwnedVariant::from(72u8))]);
        let mut interfaces = HashMap::from([
            ("org.bluez.Device1".into(), props),
            ("org.bluez.Battery1".into(), battery),
        ]);
        let path = OwnedObjectPath::try_from("/org/bluez/hci0/dev_test").unwrap();
        let mut objects = HashMap::from([(path.clone(), interfaces)]);
        assert!(bluez(&objects).is_none());
        objects
            .get_mut(&path)
            .unwrap()
            .get_mut("org.bluez.Device1")
            .unwrap()
            .insert("Connected".into(), OwnedVariant::from(true));
        assert!(matches!(
            bluez(&objects),
            Some(Report::Level { percent: 72.0, .. })
        ));
        interfaces = objects.remove(&path).unwrap();
        interfaces.remove("org.bluez.Battery1");
        objects.insert(path, interfaces);
        assert!(bluez(&objects).is_none());
    }
}
