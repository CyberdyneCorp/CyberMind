//! Tables, in which topics are cells, and matrices, in which labels are the
//! columns.

use super::{Block, Builder, Link, Placement};
use crate::font;
use crate::geometry::{Point, Rect, pt};
use crate::model::{Structure, TopicId};

const PAD_X: f32 = 14.;
const PAD_Y: f32 = 10.;
const HEADING: f32 = 13.;
/// Between a table and the topic above it.
const TITLE_GAP: f32 = 16.;
/// Between topics in one cell of a matrix.
const CELL_GAP: f32 = 8.;

/// One cell of the grid.
#[derive(Clone, Debug)]
pub struct Cell {
    /// The cell moves along with this topic.
    pub owner: TopicId,
    /// The area, from the top left corner of the owner.
    pub area: Rect,
    /// Name of a column.
    pub heading: Option<String>,
}

/// A topic and the cells to the right of it.
struct Row {
    content: Block,
    /// Without what may be added to line up with taller neighbours.
    height: f32,
    below: Vec<Row>,
}

impl Builder<'_> {
    /// Subtopics, and summaries, which have no place of their own in a grid.
    fn cells_of(&self, id: TopicId) -> Vec<TopicId> {
        let topic = self.sheet.topic(id);
        let summaries = topic.summaries.iter().map(|s| s.topic);
        topic.children.iter().copied().chain(summaries).collect()
    }

    /// Every level is a column, and a topic is as tall as what is below it.
    pub(super) fn table(&self, id: TopicId, block: &mut Block) {
        let mut widths = Vec::new();
        let rows: Vec<Row> = self
            .cells_of(id)
            .into_iter()
            .map(|child| self.row(child, 0, &mut widths))
            .collect();
        let mut grid = Grid::below(block, widths.iter().sum());
        let mut y = grid.top;
        for row in rows {
            let height = row.height;
            grid.row(row, &widths, grid.left, y, height);
            y += height;
        }
        grid.finish(y, block);
    }

    fn row(&self, id: TopicId, level: usize, widths: &mut Vec<f32>) -> Row {
        let own = self.sheet.content(id).structure;
        let nested = matches!(own, None | Some(Structure::Table));
        let content = if nested {
            Block::single(id, &self.layout.boxes[&id])
        } else {
            self.block(id, Structure::Table)
        };
        if widths.len() <= level {
            widths.push(0.);
        }
        widths[level] = widths[level].max(content.bounds.w + PAD_X * 2.);
        let below: Vec<Row> = if nested && self.is_open(id) {
            let cells = self.cells_of(id).into_iter();
            cells.map(|c| self.row(c, level + 1, widths)).collect()
        } else {
            Vec::new()
        };
        let own_height = content.bounds.h + PAD_Y * 2.;
        let height = below.iter().map(|row| row.height).sum::<f32>();
        Row {
            content,
            height: own_height.max(height),
            below,
        }
    }

    /// Subtopics are rows, and their subtopics go to the column of their label.
    pub(super) fn matrix(&self, id: TopicId, block: &mut Block) {
        let columns = self.sheet.columns(id);
        let rows = self.cells_of(id).into_iter().map(|row| {
            let mut cells: Vec<Vec<Block>> = columns.iter().map(|_| Vec::new()).collect();
            let children = if self.is_open(row) {
                self.cells_of(row)
            } else {
                Vec::new()
            };
            for child in children {
                let label = self.sheet.content(child).column();
                let index = columns.iter().position(|column| column == label);
                if let Some(cell) = index.and_then(|index| cells.get_mut(index)) {
                    cell.push(self.block(child, Structure::Tree));
                }
            }
            let mut row = Block::single(row, &self.layout.boxes[&row]);
            row.placed[0].link = Link::Cell;
            (row, cells)
        });
        let rows: Vec<(Block, Vec<Vec<Block>>)> = rows.collect();
        let wide = |blocks: &[Block]| blocks.iter().map(|b| b.bounds.w).fold(0., f32::max);
        let head = rows.iter().map(|(row, _)| row.bounds.w).fold(0., f32::max) + PAD_X * 2.;
        let widths: Vec<f32> = columns
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let cells = rows.iter().map(|(_, cells)| wide(&cells[index]));
                cells.fold(font::width(name, HEADING, true), f32::max) + PAD_X * 2.
            })
            .collect();

        let mut grid = Grid::below(block, head + widths.iter().sum::<f32>());
        let mut y = grid.top;
        if columns.iter().any(|name| !name.is_empty()) {
            let height = HEADING * font::LINE_HEIGHT + PAD_Y * 2.;
            let mut x = grid.left + head;
            for (name, width) in columns.iter().zip(&widths) {
                grid.cell(id, Rect::new(x, y, *width, height), Some(name.clone()));
                x += width;
            }
            y += height;
        }
        for (row, cells) in rows {
            let tall = |blocks: &[Block]| {
                let gaps = blocks.len().saturating_sub(1) as f32 * CELL_GAP;
                blocks.iter().map(|b| b.bounds.h).sum::<f32>() + gaps
            };
            let content = cells.iter().map(|cell| tall(cell));
            let height = content.fold(row.bounds.h, f32::max) + PAD_Y * 2.;
            let owner = row.placed[0].id;
            grid.put(row, Rect::new(grid.left, y, head, height), owner);
            let mut x = grid.left + head;
            for (cell, width) in cells.into_iter().zip(&widths) {
                grid.cell(owner, Rect::new(x, y, *width, height), None);
                let mut top = y + PAD_Y;
                for mut item in cell {
                    let bounds = item.bounds;
                    item.translate(x + PAD_X - bounds.x, top - bounds.y);
                    top += bounds.h + CELL_GAP;
                    item.placed[0].link = Link::Cell;
                    grid.group.absorb(item);
                }
                x += width;
            }
            y += height;
        }
        grid.finish(y, block);
    }
}

/// A grid that is being filled, below the topic it belongs to.
struct Grid {
    left: f32,
    right: f32,
    top: f32,
    group: Block,
}

impl Grid {
    fn below(block: &Block, width: f32) -> Grid {
        let left = block.node.center().x - width / 2.;
        Grid {
            left,
            right: left + width,
            top: block.bounds.bottom() + TITLE_GAP,
            group: Block {
                placed: Vec::new(),
                cells: Vec::new(),
                node: block.node,
                bounds: block.bounds,
            },
        }
    }

    fn cell(&mut self, owner: TopicId, area: Rect, heading: Option<String>) {
        self.group.cells.push(Cell {
            owner,
            area,
            heading,
        });
    }

    /// Puts a topic into a cell of its own.
    fn put(&mut self, mut content: Block, area: Rect, owner: TopicId) {
        let bounds = content.bounds;
        let dy = area.center().y - bounds.center().y;
        content.translate(area.x + PAD_X - bounds.x, dy);
        content.placed[0].link = Link::Cell;
        self.cell(owner, area, None);
        self.group.absorb(content);
    }

    fn row(&mut self, row: Row, widths: &[f32], x: f32, y: f32, height: f32) {
        let owner = row.content.placed[0].id;
        let own_width = widths.first().copied().unwrap_or_default();
        // Without anything to its right a cell goes on to the edge.
        let width = if row.below.is_empty() {
            self.right - x
        } else {
            own_width
        };
        self.put(row.content, Rect::new(x, y, width, height), owner);
        let inner: f32 = row.below.iter().map(|row| row.height).sum();
        let extra = (height - inner) / row.below.len().max(1) as f32;
        let mut top = y;
        for below in row.below {
            let height = below.height + extra;
            self.row(below, &widths[1..], x + own_width, top, height);
            top += height;
        }
    }

    fn finish(mut self, bottom: f32, block: &mut Block) {
        let corners = (pt(self.left, self.top), pt(self.right, bottom));
        let area = Rect::from_corners(corners.0, corners.1);
        self.group.bounds = self.group.bounds.union(&area);
        block.absorb(self.group);
    }
}

/// Makes the areas of cells relative to their topics, which can move.
pub(super) fn attach(cells: Vec<Cell>, placed: &[Placement]) -> Vec<Cell> {
    let origin = |id: TopicId| {
        let owner = placed.iter().find(|item| item.id == id);
        owner.map_or(Point::default(), |item| pt(item.rect.x, item.rect.y))
    };
    let relative = |mut cell: Cell| {
        let at = origin(cell.owner);
        cell.area = cell.area.translate(-at.x, -at.y);
        cell
    };
    cells.into_iter().map(relative).collect()
}
