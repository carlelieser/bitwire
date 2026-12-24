//! Aligned text columns that fit a terminal's width (FEATURES F-5.2
//! *Conventions*). Widths count characters.

const GAP: &str = "  ";
/// The narrowest a truncated column gets, however narrow the terminal.
const FLOOR: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Red,
    Green,
    Yellow,
}

impl Color {
    fn code(self) -> &'static str {
        match self {
            Self::Red => "31",
            Self::Green => "32",
            Self::Yellow => "33",
        }
    }
}

pub struct Column {
    pub title: &'static str,
    pub align: Align,
}

pub struct Cell {
    pub text: String,
    pub color: Option<Color>,
}

impl Cell {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            color: None,
        }
    }

    pub fn colored(text: impl Into<String>, color: Option<Color>) -> Self {
        Self {
            text: text.into(),
            color,
        }
    }
}

/// How a table is written: to a terminal of `width` characters, which
/// cuts the flexible column, or piped, which cuts nothing; in color or not.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub width: Option<usize>,
    pub is_color: bool,
}

pub struct Table {
    columns: Vec<Column>,
    /// The column that gives way when the rows are wider than the terminal.
    flexible: usize,
    rows: Vec<Vec<Cell>>,
}

impl Table {
    pub fn new(columns: Vec<Column>, flexible: usize) -> Self {
        Self {
            columns,
            flexible,
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, row: Vec<Cell>) {
        self.rows.push(row);
    }

    pub fn render(&self, layout: Layout) -> String {
        let widths = self.widths(layout.width);
        let titles = self.columns.iter().map(|column| Cell::plain(column.title));
        let mut lines = vec![self.line(titles.collect(), &widths, layout, true)];
        for row in &self.rows {
            let cells = row
                .iter()
                .map(|cell| Cell::colored(cell.text.clone(), cell.color));
            lines.push(self.line(cells.collect(), &widths, layout, false));
        }
        lines.join("\n")
    }

    fn widths(&self, width: Option<usize>) -> Vec<usize> {
        let mut widths: Vec<usize> = (0..self.columns.len())
            .map(|index| {
                let cells = self.rows.iter().map(|row| row[index].text.chars().count());
                cells.chain([self.columns[index].title.len()]).max().unwrap_or(0)
            })
            .collect();
        if let Some(width) = width {
            let others: usize = widths.iter().sum::<usize>() - widths[self.flexible];
            let gaps = GAP.len() * (widths.len() - 1);
            let room = width.saturating_sub(others + gaps).max(FLOOR);
            widths[self.flexible] = widths[self.flexible].min(room);
        }
        widths
    }

    fn line(&self, cells: Vec<Cell>, widths: &[usize], layout: Layout, is_header: bool) -> String {
        let last = widths.len() - 1;
        let mut parts = Vec::new();
        for (index, cell) in cells.into_iter().enumerate() {
            let text = middle(&cell.text, widths[index]);
            let padding = " ".repeat(widths[index] - text.chars().count());
            let shown = paint(&text, cell.color, layout.is_color, is_header);
            parts.push(match self.columns[index].align {
                Align::Right => format!("{padding}{shown}"),
                Align::Left if index == last => shown,
                Align::Left => format!("{shown}{padding}"),
            });
        }
        parts.join(GAP)
    }
}

fn paint(text: &str, color: Option<Color>, is_color: bool, is_header: bool) -> String {
    match (is_color, is_header, color) {
        (true, true, _) => format!("\x1b[1m{text}\x1b[0m"),
        (true, false, Some(color)) => format!("\x1b[{}m{text}\x1b[0m", color.code()),
        _ => text.to_owned(),
    }
}

/// `text` cut in the middle with `…` to `width` characters.
pub fn middle(text: &str, width: usize) -> String {
    let length = text.chars().count();
    if length <= width {
        return text.to_owned();
    }
    let kept = width.saturating_sub(1);
    let head = kept.div_ceil(2);
    let tail = kept - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(length - tail).collect();
    format!("{start}…{end}")
}
