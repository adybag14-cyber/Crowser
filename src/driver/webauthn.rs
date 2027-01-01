//! Session-local virtual authenticators for the WebAuthn extension commands.
use super::protocol::{fault, flag, invalid, optional, string, uint};
use super::{Browser, Result, V, json};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Store(BTreeMap<String, Authenticator>);

struct Authenticator {
    options: V,
    credentials: BTreeMap<String, V>,
}

fn encoded<'a>(params: &'a V, key: &str) -> Result<&'a str> {
    let s = string(params, key)?;
    URL_SAFE_NO_PAD.decode(s).map_err(|_| invalid(key))?;
    Ok(s)
}

fn properties(params: &V, credential: &mut V) -> Result<()> {
    let mut updates = json!({});
    for key in ["backupEligibility", "backupState"] {
        if params.get(key).is_some() {
            updates[key] = flag(params, key, false)?.into();
        }
    }
    if let Some(count) = params.get("signCount") {
        updates["signCount"] = if count.is_null() {
            V::Null
        } else {
            u32::try_from(uint(count, "signCount")?)
                .map_err(|_| invalid("signCount"))?
                .into()
        };
    }
    credential
        .as_object_mut()
        .unwrap()
        .append(updates.as_object_mut().unwrap());
    Ok(())
}

impl Authenticator {
    fn new(p: &V) -> Result<Self> {
        if !matches!(string(p, "protocol")?, "ctap1/u2f" | "ctap2" | "ctap2_1") {
            return Err(invalid("protocol"));
        }
        if !matches!(
            string(p, "transport")?,
            "usb" | "nfc" | "ble" | "internal" | "hybrid" | "smart-card"
        ) {
            return Err(invalid("transport"));
        }
        let mut options = json!({"protocol":p["protocol"],"transport":p["transport"]});
        for key in [
            "hasResidentKey",
            "hasUserVerification",
            "isUserConsenting",
            "isUserVerified",
            "defaultBackupEligibility",
            "defaultBackupState",
        ] {
            options[key] = flag(p, key, key == "isUserConsenting")?.into();
        }
        if let Some(ext) = p.get("extensions") {
            if !ext.as_array().is_some_and(|a| a.iter().all(V::is_string)) {
                return Err(invalid("extensions"));
            }
            options["extensions"] = ext.clone();
        }
        Ok(Self {
            options,
            credentials: BTreeMap::new(),
        })
    }

    fn add(&mut self, p: &V) -> Result<()> {
        let id = encoded(p, "credentialId")?;
        let resident = p["isResidentCredential"]
            .as_bool()
            .ok_or_else(|| invalid("isResidentCredential"))?;
        if resident && (self.options["hasResidentKey"] != true || !p["userHandle"].is_string()) {
            return Err(invalid("resident credential"));
        }
        if p.get("signCount").is_none() {
            return Err(invalid("signCount"));
        }
        let mut entry = json!({
            "credentialId":id, "isResidentCredential":resident, "rpId":string(p,"rpId")?,
            "privateKey":encoded(p,"privateKey")?,
            "backupEligibility":self.options["defaultBackupEligibility"],
            "backupState":self.options["defaultBackupState"],
            "userName":optional(p,"userName")?.unwrap_or(""),
            "userDisplayName":optional(p,"userDisplayName")?.unwrap_or("")
        });
        for key in ["userHandle", "largeBlob"] {
            if p.get(key).is_some() {
                entry[key] = encoded(p, key)?.into();
            }
        }
        properties(p, &mut entry)?;
        self.credentials.insert(id.to_owned(), entry);
        Ok(())
    }
}

impl Store {
    pub(super) fn command(
        &mut self,
        b: &mut Browser,
        method: &str,
        path: &[&str],
        p: &V,
    ) -> Result<V> {
        let unknown = || fault("unknown command", "Unknown WebAuthn command");
        if path.is_empty() && method == "POST" {
            let auth = Authenticator::new(p)?;
            let id = b.id("authenticator-");
            self.0.insert(id.clone(), auth);
            return Ok(id.into());
        }
        let (id, tail) = path.split_first().ok_or_else(unknown)?;
        let auth = self
            .0
            .get_mut(*id)
            .ok_or_else(|| invalid("authenticatorId"))?;
        match (method, tail) {
            ("DELETE", []) => {
                self.0.remove(*id);
            }
            ("POST", ["credential"]) => auth.add(p)?,
            ("GET", ["credentials"]) => {
                return Ok(V::Array(auth.credentials.values().cloned().collect()));
            }
            ("DELETE", ["credentials"]) => auth.credentials.clear(),
            ("DELETE", ["credentials", key]) => {
                auth.credentials
                    .remove(*key)
                    .ok_or_else(|| invalid("credentialId"))?;
            }
            ("POST", ["credentials", key, "props"]) => {
                let entry = auth
                    .credentials
                    .get_mut(*key)
                    .ok_or_else(|| invalid("credentialId"))?;
                properties(p, entry)?;
            }
            ("POST", ["uv"]) => {
                auth.options["isUserVerified"] = p["isUserVerified"]
                    .as_bool()
                    .ok_or_else(|| invalid("isUserVerified"))?
                    .into();
            }
            _ => return Err(unknown()),
        }
        Ok(V::Null)
    }
}
