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

/// How a cell is shown when output is in color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Header,
    Tint(Color),
}

pub struct Cell {
    pub text: String,
    pub look: Look,
}

impl Cell {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            look: Look::Plain,
        }
    }

    pub fn header(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            look: Look::Header,
        }
    }

    pub fn colored(text: impl Into<String>, color: Option<Color>) -> Self {
        Self {
            text: text.into(),
            look: color.map_or(Look::Plain, Look::Tint),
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
        let grid = Grid {
            aligns: self.columns.iter().map(|column| column.align).collect(),
            widths: self.widths(layout.width),
            layout,
        };
        let titles = self.columns.iter().map(|column| Cell::header(column.title));
        let mut lines = vec![grid.line(titles.collect())];
        for row in &self.rows {
            let cells = row.iter().map(|cell| Cell {
                text: cell.text.clone(),
                look: cell.look,
            });
            lines.push(grid.line(cells.collect()));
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
}

/// The columns' alignment and widths, and how the table is written.
struct Grid {
    aligns: Vec<Align>,
    widths: Vec<usize>,
    layout: Layout,
}

impl Grid {
    fn line(&self, cells: Vec<Cell>) -> String {
        let last = self.widths.len() - 1;
        let mut parts = Vec::new();
        for (index, cell) in cells.into_iter().enumerate() {
            let text = middle(&cell.text, self.widths[index]);
            let padding = " ".repeat(self.widths[index] - text.chars().count());
            let shown = paint(&text, cell.look, self.layout);
            parts.push(match self.aligns[index] {
                Align::Right => format!("{padding}{shown}"),
                Align::Left if index == last => shown,
                Align::Left => format!("{shown}{padding}"),
            });
        }
        parts.join(GAP)
    }
}

fn paint(text: &str, look: Look, layout: Layout) -> String {
    match look {
        Look::Header if layout.is_color => format!("\x1b[1m{text}\x1b[0m"),
        Look::Tint(color) if layout.is_color => format!("\x1b[{}m{text}\x1b[0m", color.code()),
        _ => text.to_owned(),
    }
}

/// `text` cut in the middle with `…` to `width` characters.
fn middle(text: &str, width: usize) -> String {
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
