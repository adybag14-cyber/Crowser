//! Bluetooth simulation is isolated to the addressed browsing context.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

fn validate(method: &str, p: &V) -> Result<()> {
    match method {
        "simulateAdapter" => {
            if !matches!(string(p, "state")?, "absent" | "powered-on" | "powered-off") {
                return Err(invalid("state"));
            }
        }
        "disableSimulation" => {}
        "handleRequestDevicePrompt" => {
            string(p, "prompt")?;
            if p["accept"].as_bool().ok_or_else(|| invalid("accept"))? {
                string(p, "device")?;
            }
        }
        "simulatePreconnectedPeripheral" => {
            string(p, "address")?;
            string(p, "name")?;
            for entry in list(p, "manufacturerData")? {
                if uint(&entry["key"], "key")? > 65535
                    || STANDARD.decode(string(entry, "data")?).is_err()
                {
                    return Err(invalid("manufacturerData"));
                }
            }
            if !list(p, "knownServiceUuids")?.iter().all(V::is_string) {
                return Err(invalid("knownServiceUuids"));
            }
        }
        "simulateGattConnectionResponse" | "simulateGattDisconnection" => {
            string(p, "address")?;
            if method.ends_with("Response") {
                uint(&p["code"], "code")?;
            }
        }
        "simulateService"
        | "simulateCharacteristic"
        | "simulateDescriptor"
        | "simulateCharacteristicResponse"
        | "simulateDescriptorResponse" => {
            string(p, "address")?;
            let kind = string(p, "type")?;
            let desc = method.starts_with("simulateDescriptor");
            if method == "simulateService" {
                string(p, "uuid")?;
            } else {
                string(p, "serviceUuid")?;
                string(p, "characteristicUuid")?;
                if desc {
                    string(p, "descriptorUuid")?;
                }
            }
            if method.ends_with("Response") {
                uint(&p["code"], "code")?;
                match kind {
                    "read" => {
                        for v in list(p, "data")? {
                            if uint(v, "data")? > 255 {
                                return Err(invalid("data"));
                            }
                        }
                    }
                    "write" if p.get("data").is_none() => {}
                    "subscribe-to-notifications" | "unsubscribe-from-notifications"
                        if !desc && p.get("data").is_none() => {}
                    _ => return Err(invalid("response type or data")),
                }
            } else {
                if !matches!(kind, "add" | "remove") {
                    return Err(invalid("type"));
                }
                if method == "simulateCharacteristic" {
                    match (kind, p.get("characteristicProperties")) {
                        ("add", Some(V::Object(props))) if props.values().all(V::is_boolean) => {}
                        ("remove", None) => {}
                        _ => return Err(invalid("characteristicProperties")),
                    }
                }
            }
        }
        _ => return Err(fault("unknown command", method)),
    }
    Ok(())
}

impl Connection {
    pub(super) fn bluetooth(
        &mut self,
        b: &mut Browser,
        method: &str,
        p: &V,
        views: &[View],
    ) -> Result<V> {
        let v = view(views, string(p, "context")?)?;
        let action = &method["bluetooth.".len()..];
        validate(action, p)?;
        v.select(b)?;
        let active = self.adapters.get(&v.id) == Some(&v.epoch);
        let page = b.tab_mut()?.live()?;
        if !active {
            if action == "disableSimulation" {
                return Ok(json!({}));
            }
            if action != "simulateAdapter" {
                return Err(fault("unknown error", "Bluetooth simulation is disabled"));
            }
            page.eval(&format!("({})()", include_str!("bluetooth.js")))
                .map_err(crate::page::script_error)?;
            self.adapters.insert(v.id.clone(), v.epoch);
        }
        let ok = page
            .eval(&format!(
                "window.__crowserBluetooth({},JSON.parse({}))",
                json!(action),
                json!(p.to_string())
            ))
            .map_err(crate::page::script_error)?;
        if ok != "true" {
            return Err(invalid("Bluetooth operation"));
        }
        if action == "disableSimulation" {
            self.adapters.remove(&v.id);
        }
        b.tab_mut()?.advance(1);
        Ok(json!({}))
    }

    pub(super) fn bluetooth_events(
        &mut self,
        page: &mut catpaw_engine::Page,
        v: &View,
    ) -> Result<bool> {
        if self.adapters.get(&v.id) != Some(&v.epoch) {
            return Ok(false);
        }
        let raw = page
            .eval("window.__crowserBluetooth('drain')")
            .map_err(crate::page::script_error)?;
        let events: Vec<V> = serde_json::from_str(&raw)?;
        for e in &events {
            let method = format!("bluetooth.{}", string(e, "name")?);
            if EVENTS.contains(&method.as_str()) && e["params"].is_object() {
                let mut params = e["params"].clone();
                params["context"] = v.id.clone().into();
                self.emit(&method, v, params);
            }
        }
        Ok(!events.is_empty())
    }
}
