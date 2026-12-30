//! Preserve the distinction between author-provided virtual row indices
//! and the position of cells actually present in the accessibility tree.
use super::tree::{Tree, role};
use catpaw_dom::Dom;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Table {
    pub rows: i32,
    pub columns: i32,
    pub cells: Vec<usize>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cell {
    pub table: usize,
    pub row: i32,
    pub column: i32,
    pub rows: i32,
    pub columns: i32,
}

fn list(t: &Tree, root: usize, roles: &[u32]) -> Vec<usize> {
    let mut pending: Vec<_> = t.nodes[root].children.iter().rev().copied().collect();
    let mut result = Vec::new();
    while let Some(n) = pending.pop() {
        let item = &t.nodes[n];
        if roles.contains(&item.role) {
            result.push(n)
        } else if !matches!(item.role, role::TABLE | role::TREE_TABLE | role::TABLE_ROW) {
            pending.extend(item.children.iter().rev().copied())
        }
    }
    result
}
pub(super) fn populate(t: &mut Tree, d: &Dom, start: usize) {
    for root in start..t.nodes.len() {
        if !matches!(t.nodes[root].role, role::TABLE | role::TREE_TABLE) {
            continue;
        }
        let rows = list(t, root, &[role::TABLE_ROW]);
        let mut table = Table {
            rows: rows.len() as i32,
            ..Table::default()
        };
        let mut occupied: Vec<usize> = Vec::new();
        for (r, &row) in rows.iter().enumerate() {
            let mut column = 0usize;
            for child in list(
                t,
                row,
                &[role::TABLE_CELL, role::COLUMN_HEADER, role::ROW_HEADER],
            ) {
                while occupied.get(column).is_some_and(|until| *until > r) {
                    column += 1;
                }
                let span = |attr: &str| {
                    t.nodes[child]
                        .source
                        .and_then(|id| {
                            d.attr(id, attr).or_else(|| {
                                (attr == "colspan")
                                    .then(|| d.attr(id, "columnspan"))
                                    .flatten()
                            })
                        })
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1)
                };
                let width = span("colspan").clamp(1, 1000);
                let height = match span("rowspan") {
                    0 => rows.len() - r,
                    h => h.min(rows.len() - r),
                };
                let end = column + width;
                if end > occupied.len() {
                    occupied.resize(end, 0)
                }
                occupied[column..end].fill(r + height);
                t.nodes[child].cell = Some(Box::new(Cell {
                    table: root,
                    row: r as i32,
                    column: column as i32,
                    rows: height as i32,
                    columns: width as i32,
                }));
                table.cells.push(child);
                column = end;
            }
            table.columns = table.columns.max(column as i32);
        }
        t.nodes[root].table = Some(Box::new(table))
    }
}
impl Table {
    pub(super) fn cell_at<'a>(&self, t: &'a Tree, r: i32, c: i32) -> Option<(usize, &'a Cell)> {
        self.cells.iter().find_map(|&i| {
            let cell = t.nodes[i].cell.as_deref()?;
            ((cell.row..cell.row + cell.rows).contains(&r)
                && (cell.column..cell.column + cell.columns).contains(&c))
            .then_some((i, cell))
        })
    }
}
