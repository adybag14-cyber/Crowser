//! Table detection, bounded span expansion, Markdown and CSV.
use super::*;
type Rows = Vec<Vec<String>>;
impl Reader<'_> {
    fn rows(&self, t: Id) -> Vec<Id> {
        let d = self.dom;
        d.descendants(t)
            .filter(|&id| {
                tag(d, id) == "tr"
                    && d.ancestors(id).find(|&n| tag(d, n) == "table") == Some(t)
                    && !self.skip(id)
            })
            .collect()
    }
    pub(super) fn is_data_table(&self, t: Id) -> bool {
        let d = self.dom;
        match self.attr(t, "role") {
            "presentation" | "none" => return false,
            "grid" | "table" | "treegrid" => return true,
            _ => {}
        }
        if self.attr(t, "datatable") == "0" {
            return false;
        }
        if first(d, t, "thead,th,caption").is_some() {
            return true;
        }
        let rows = self.rows(t);
        rows.len() > 1
            && rows.iter().any(|&n| d.child_elements(n).count() > 1)
            && first(d, t, "table,h1,h2,h3,hr").is_none()
    }
    fn grid(&self, t: Id, md: bool) -> Rows {
        let d = self.dom;
        let rows = self.rows(t);
        let row_count = rows.len().min(65536);
        let sections: Vec<Id> = rows
            .iter()
            .take(row_count)
            .map(|&id| {
                d.parent(id)
                    .filter(|&p| matches!(tag(d, p), "thead" | "tbody" | "tfoot"))
                    .unwrap_or(t)
            })
            .collect();
        let mut g: Vec<Vec<Option<String>>> = vec![vec![]; row_count];
        let mut width = 0;
        let mut bytes = 0;
        for (r, id) in rows.iter().copied().take(g.len()).enumerate() {
            let section = sections[r];
            let section_end = sections[r..]
                .iter()
                .position(|&s| s != section)
                .map_or(g.len(), |off| r + off);
            let mut col = 0;
            for cell in d
                .child_elements(id)
                .filter(|&c| matches!(tag(d, c), "td" | "th") && !self.skip(c))
            {
                while g[r].get(col).is_some_and(Option::is_some) {
                    col += 1
                }
                let span = |a| self.attr(cell, a).trim().parse::<usize>().unwrap_or(1);
                let w = span("colspan").clamp(1, 1000);
                let h = match span("rowspan") {
                    0 => section_end - r,
                    v => v.min(section_end - r),
                };
                width = width.max(col + w);
                if width > 4096 || width * g.len() > 1_000_000 {
                    return Vec::new();
                }
                let s = if md && first(d, cell, "table").is_none() {
                    self.text_at(cell, true)
                        .lines()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("<br>")
                } else {
                    collapse(&self.text_at(cell, false))
                };
                bytes += s.len() * h;
                if bytes > 32 * 1024 * 1024 {
                    return Vec::new();
                }
                for row in &mut g[r..r + h] {
                    if row.len() < width {
                        row.resize(width, None)
                    }
                    row[col] = Some(s.clone());
                    for pad in &mut row[col + 1..col + w] {
                        *pad = Some(String::new())
                    }
                }
                col += w;
            }
        }
        g.into_iter()
            .map(|mut row| {
                row.resize(width, None);
                row.into_iter().map(Option::unwrap_or_default).collect()
            })
            .collect()
    }
    pub fn tables(&self) -> Vec<Rows> {
        self.dom
            .traverse(self.root)
            .filter(|&n| tag(self.dom, n) == "table" && !self.hidden(n) && self.is_data_table(n))
            .map(|n| self.grid(n, false))
            .filter(|g| !g.is_empty())
            .collect()
    }
    pub fn csv(&self) -> String {
        let mut out = String::new();
        for table in self.tables() {
            if !out.is_empty() {
                out.push_str("\r\n")
            }
            for row in table {
                for (i, s) in row.iter().enumerate() {
                    if i > 0 {
                        out.push(',')
                    }
                    if s.contains([',', '\r', '\n', '"']) {
                        out.push('"');
                        out.push_str(&s.replace('"', "\"\""));
                        out.push('"')
                    } else {
                        out.push_str(s)
                    }
                }
                out.push_str("\r\n")
            }
        }
        out
    }
    pub(super) fn table_md(&self, t: Id) -> String {
        let mut lines = Vec::new();
        let d = self.dom;
        if let Some(cap) = first(d, t, "caption") {
            let label = self.text_at(cap, false);
            if !label.is_empty() {
                lines.push(format!("*{label}*\n"))
            }
        }
        let mut align = Vec::new();
        if let Some(&row) = self.rows(t).first() {
            for cell in d.child_elements(row) {
                align.push(
                    match self.attr(cell, "align").to_ascii_lowercase().as_str() {
                        "left" => ":--",
                        "center" => ":-:",
                        "right" => "--:",
                        _ => "---",
                    },
                )
            }
        }
        for (i, row) in self.grid(t, true).into_iter().enumerate() {
            let cols = row.len();
            lines.push(format!(
                "| {} |",
                row.iter()
                    .map(|x| x.replace('|', "\\|"))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
            if i == 0 {
                align.resize(cols, "---");
                lines.push(format!("| {} |", align.join(" | ")))
            }
        }
        lines.join("\n")
    }
}
