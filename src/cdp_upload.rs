//! Files explicitly selected by a DevTools controller.
use super::*;
use std::io::Read;
use std::path::Path;

fn media_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "txt" | "log" => "text/plain",
        "htm" | "html" => "text/html",
        "csv" => "text/csv",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "md" => "text/markdown",
        "svg" => "image/svg+xml",
        "xml" => "application/xml",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "gif" => "image/gif",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "jxl" => "image/jxl",
        "apng" => "image/apng",
        "wav" => "audio/wav",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "zip" => "application/zip",
        _ => "",
    }
}

impl Connection {
    pub(super) fn set_file_input_files(&mut self, params: &V) -> Result<()> {
        let names = params["files"]
            .as_array()
            .context("files must be an array of paths")?;
        ensure!(names.len() <= 256, "Too many files");
        ensure!(
            names.is_empty()
                || self
                    .b
                    .contexts
                    .get(&self.b.group())
                    .is_some_and(|s| s.files),
            "Local file selection requires --allow-local-files"
        );
        let index = self
            .node_id(params)?
            .checked_sub(1)
            .context("Invalid file input node")?;
        let page = self.b.tab_mut()?.live()?;
        let frame = page.current_frame();
        let target = {
            let dom = page
                .frame_state(frame)
                .context("No active frame")?
                .dom
                .borrow();
            let id = dom
                .traverse(dom.document())
                .nth(index)
                .context("File input not found")?;
            ensure!(
                dom.is_html_element(id, "input")
                    && dom
                        .attr(id, "type")
                        .is_some_and(|v| v.eq_ignore_ascii_case("file")),
                "Node is not a file input"
            );
            ensure!(
                names.len() <= 1 || dom.attr(id, "multiple").is_some(),
                "The input accepts only one file"
            );
            id
        };
        let mut remaining = 32_000_000u64;
        let mut selected = Vec::with_capacity(names.len());
        // Validate the entire selection before changing the input. Page
        // script sees the leaf name and bytes, never the host path.
        for value in names {
            let path = Path::new(value.as_str().context("Expected a path string")?);
            ensure!(path.is_absolute(), "Expected an absolute path");
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .context("Expected a file name")?;
            ensure!(
                path.metadata()
                    .is_ok_and(|m| m.is_file() && m.len() <= remaining),
                "Missing, non-regular, or oversized selection"
            );
            let file = std::fs::File::open(path).context("File unavailable")?;
            ensure!(file.metadata()?.is_file(), "Not a regular file");
            let mut data = Vec::new();
            file.take(remaining + 1).read_to_end(&mut data)?;
            remaining = remaining
                .checked_sub(data.len() as u64)
                .context("File selection exceeds 32 MB")?;
            selected.push((name.to_owned(), media_type(path).to_owned(), data));
        }
        page.input_in(frame, |cx| input::choose_files(cx, target, selected))?;
        Ok(())
    }
}
