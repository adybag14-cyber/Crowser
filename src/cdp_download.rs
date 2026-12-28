//! Per-context download destinations selected by the debugging client.
use super::*;
use std::io::Write;
use std::path::{Path, PathBuf};

pub(super) struct Destination {
    directory: Option<PathBuf>,
    name_by_id: bool,
    events: bool,
}
impl Destination {
    fn save(
        &self,
        id: &str,
        name: &str,
        download: &catpaw_engine::page::Download,
    ) -> Result<PathBuf> {
        let root = self.directory.as_ref().context("Saving is disabled")?;
        ensure!(
            download.bytes.len() == download.size,
            "Download exceeded the buffered limit"
        );
        ensure!(root.canonicalize()? == *root, "Download directory changed");
        let name = if self.name_by_id { id } else { name };
        let filename = Path::new(name);
        ensure!(
            filename.file_name() == Some(filename.as_os_str()),
            "Invalid file name"
        );
        let stem = filename
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("download");
        let ext = filename
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| format!(".{s}"))
            .unwrap_or_default();
        for i in 0..512 {
            let target = if i == 0 {
                root.join(filename)
            } else {
                root.join(format!("{stem} ({i}){ext}"))
            };
            match std::fs::File::create_new(&target) {
                Ok(mut file) => {
                    if let Err(e) = file.write_all(&download.bytes).and_then(|_| file.flush()) {
                        drop(file);
                        let _ = std::fs::remove_file(&target);
                        return Err(e.into());
                    }
                    return Ok(target);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && !self.name_by_id => {
                    continue;
                }
                Err(e) => return Err(e.into()),
            }
        }
        bail!("No available file name")
    }
}

impl Connection {
    pub(super) fn set_download_behavior(&mut self, p: &V) -> Result<()> {
        let context = p["browserContextId"].as_str().unwrap_or_default();
        let mode = p["behavior"]
            .as_str()
            .context("Expected a download behavior")?;
        let config = self
            .b
            .contexts
            .get(context)
            .context("Unknown browser context")?;
        let directory = match mode {
            "allow" | "allowAndName" => {
                let path = Path::new(p["downloadPath"].as_str().context("Missing downloadPath")?);
                ensure!(path.is_absolute(), "Download directory must be absolute");
                let path = path
                    .canonicalize()
                    .context("Download directory unavailable")?;
                ensure!(path.is_dir(), "Not a directory");
                let tmp = std::env::temp_dir().canonicalize()?;
                // Without general file access, allow only freshly named
                // artifacts in a client-provided temporary subdirectory.
                ensure!(
                    config.files
                        || (mode == "allowAndName" && path != tmp && path.starts_with(&tmp)),
                    "Choose a temporary download directory or enable --allow-local-files"
                );
                Some(path)
            }
            "default" | "deny" => None,
            _ => bail!("Unknown download behavior"),
        };
        self.downloads.insert(
            context.to_owned(),
            Destination {
                directory,
                name_by_id: mode == "allowAndName",
                events: p["eventsEnabled"] == true,
            },
        );
        Ok(())
    }

    pub(super) fn deliver_downloads(&mut self) {
        let context = self.b.group();
        let Ok(page) = self.b.tab_mut().and_then(crate::page::Tab::live) else {
            return;
        };
        let downloads = page.take_downloads();
        for download in downloads {
            let Some(destination) = self.downloads.get(&context) else {
                continue;
            };
            let events = destination.events;
            let mut entropy = [0u8; 16];
            if getrandom::fill(&mut entropy).is_err() {
                continue;
            }
            let guid = format!("{:032x}", u128::from_le_bytes(entropy));
            let name = catpaw_net::download::safe_file_name(&download.name);
            let result = destination.save(&guid, &name, &download);
            if !events {
                continue;
            }
            self.root("Browser.downloadWillBegin",json!({"guid":guid,"frameId":self.b.current,"url":download.url.as_str(),"suggestedFilename":name}));
            let mut progress = json!({"guid":guid,"totalBytes":download.size,"receivedBytes":0,"state":"inProgress"});
            self.root("Browser.downloadProgress", progress.clone());
            match result {
                Ok(path) => {
                    progress["receivedBytes"] = json!(download.size);
                    progress["filePath"] = json!(path);
                    progress["state"] = json!("completed");
                }
                Err(_) => progress["state"] = json!("canceled"),
            }
            self.root("Browser.downloadProgress", progress);
        }
    }
}
