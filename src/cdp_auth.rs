//! One controller reply for a server's document-level HTTP Basic challenge.
//! Credentials are not cached. Proxy challenges are not handled here.
use super::*;

pub(super) struct Waiting {
    pub(super) session: String,
    pub(super) navigation: Paused,
    challenge: crate::net::Challenge,
}

impl Connection {
    pub(super) fn prompt_challenge(
        &mut self,
        id: &str,
        nav: Paused,
        challenge: crate::net::Challenge,
    ) {
        let url = &challenge.input.url;
        self.event("Fetch.authRequired",json!({"requestId":id,"frameId":nav.frame,"resourceType":"Document",
            "request":{"url":url.as_str(),"method":"GET","headers":{},"initialPriority":"VeryHigh","referrerPolicy":"strict-origin-when-cross-origin"},
            "authChallenge":{"source":"Server","origin":url.origin().ascii_serialization(),"scheme":"basic","realm":challenge.realm}}));
        self.challenges.insert(
            id.into(),
            Waiting {
                session: self.sid.clone(),
                navigation: nav,
                challenge,
            },
        );
    }

    pub(super) fn cancel_challenges(&mut self) -> Result<()> {
        let list = self
            .challenges
            .iter()
            .filter_map(|(id, w)| (w.session == self.sid).then_some(id.clone()))
            .collect::<Vec<_>>();
        for id in list {
            self.answer_challenge(
                &json!({"requestId":id,"authChallengeResponse":{"response":"CancelAuth"}}),
            )?;
        }
        Ok(())
    }

    pub(super) fn answer_challenge(&mut self, p: &V) -> Result<V> {
        let id = p["requestId"].as_str().context("Missing request id")?;
        let reply = &p["authChallengeResponse"];
        let Some(entry) = self.challenges.get(id) else {
            bail!("Unknown challenge");
        };
        ensure!(
            self.sid == entry.session && self.b.current == entry.navigation.frame,
            "Wrong challenge session"
        );
        let authorization = match reply["response"].as_str() {
            Some("ProvideCredentials") => {
                let username = reply["username"].as_str().unwrap_or_default();
                let password = reply["password"].as_str().unwrap_or_default();
                ensure!(
                    !username.contains(':')
                        && !username
                            .chars()
                            .chain(password.chars())
                            .any(char::is_control)
                        && username.len() + password.len() <= 8192,
                    "Invalid HTTP credentials"
                );
                let data = STANDARD.encode(format!("{username}:{password}"));
                let mut header = http::HeaderValue::from_str(&format!("Basic {data}"))?;
                header.set_sensitive(true);
                Some(header)
            }
            Some("Default" | "CancelAuth") => None,
            _ => bail!("Unknown challenge response"),
        };
        let entry = self.challenges.remove(id).context("Missing challenge")?;
        let nav = entry.navigation;
        let url = entry.challenge.input.url.clone();
        if let Some(header) = authorization {
            self.b.config.challenge_header = Some((url.clone(), header));
        } else {
            self.b.config.denied_response = Some(std::sync::Arc::new(entry.challenge));
        }
        let loaded = self.b.goto(url.as_str(), None);
        self.b.config.challenge_header = None;
        self.b.config.denied_response = None;
        let saved = std::mem::replace(&mut self.sid, nav.sid.clone());
        let answer = self.finished(nav.frame, nav.loader, loaded);
        self.sid = saved;
        let mut response = json!({"id":nav.id,"result":answer?});
        if !nav.sid.is_empty() {
            response["sessionId"] = nav.sid.into();
        }
        self.events.push(response);
        Ok(json!({}))
    }
}
