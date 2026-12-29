//! Layered layout of a directed graph, without knowing what it shows.
//!
//! Vertices get layers along the flow. Edges that pass layers get a bend in
//! each of them, and layers are sorted to avoid crossings. "Along" is the
//! direction of the flow, "across" the other one.

use std::collections::HashSet;

/// Between two layers.
const LAYER_GAP: f32 = 52.;
const ITEM_GAP: f32 = 38.;
/// Next to a line.
const LINE_GAP: f32 = 18.;
const ORDER_SWEEPS: usize = 16;
const PLACE_SWEEPS: usize = 24;
/// Longer lines than this many bends allow are drawn without regard to others.
const MOST_BENDS: usize = 20_000;

/// Across and along coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub along: f32,
    pub across: f32,
}

pub struct Item {
    pub size: Spot,
    /// Number of the lane, or zero.
    pub band: usize,
}

pub struct Edge {
    pub from: usize,
    pub to: usize,
    /// Size of something in the middle of the line, such as its label.
    pub middle: Option<Spot>,
}

/// A lane.
#[derive(Clone, Copy, Default)]
pub struct Band {
    pub least: f32,
    /// Empty space at its two borders.
    pub before: f32,
    pub after: f32,
}

#[derive(Default)]
pub struct Arranged {
    /// Middles of the items.
    pub items: Vec<Spot>,
    /// Points between the two ends of each edge, and the middle.
    pub paths: Vec<(Vec<Spot>, Option<Spot>)>,
    /// First and last coordinate across, for each band.
    pub bands: Vec<(f32, f32)>,
}

struct Vertex {
    layer: usize,
    size: Spot,
    band: usize,
    is_item: bool,
}

struct Graph {
    vertices: Vec<Vertex>,
    /// Neighbours in the layer before and after.
    before: Vec<Vec<usize>>,
    after: Vec<Vec<usize>>,
    layers: Vec<Vec<usize>>,
}

/// Edges must not join an item with itself.
pub fn arrange(items: &[Item], edges: &[Edge], bands: &[Band]) -> Arranged {
    let backwards = back_edges(items.len(), edges);
    let forward: Vec<(usize, usize)> = edges
        .iter()
        .zip(&backwards)
        .map(|(e, back)| {
            if *back {
                (e.to, e.from)
            } else {
                (e.from, e.to)
            }
        })
        .collect();
    // Every second layer is for what is in the middle of lines.
    let step = if edges.iter().any(|e| e.middle.is_some()) {
        2
    } else {
        1
    };
    let layer = assign_layers(items.len(), &forward, step);
    let (mut graph, chains) = Graph::new(items, edges, &forward, &layer);
    graph.sort_layers();

    let (across, bands) = graph.place_across(bands);
    let spans = graph.spans_along(LAYER_GAP / step as f32);
    let spot = |v: usize| {
        let (start, end) = spans[graph.vertices[v].layer];
        Spot {
            along: (start + end) / 2.,
            across: across[v],
        }
    };
    let paths = chains.iter().zip(&backwards).map(|(chain, back)| {
        let mut points: Vec<Spot> = Vec::new();
        for v in &chain.bends {
            let (start, end) = spans[graph.vertices[*v].layer];
            let at = |along| Spot {
                along,
                across: across[*v],
            };
            points.push(at(start));
            points.extend((end - start > 1.).then(|| at(end)));
        }
        if *back {
            points.reverse();
        }
        (points, chain.middle.map(spot))
    });
    Arranged {
        items: (0..items.len()).map(spot).collect(),
        paths: paths.collect(),
        bands,
    }
}

/// Edges that have to be turned around so that there are no loops.
fn back_edges(count: usize, edges: &[Edge]) -> Vec<bool> {
    let mut out = vec![Vec::new(); count];
    let mut has_input = vec![false; count];
    for (index, edge) in edges.iter().enumerate() {
        out[edge.from].push(index);
        has_input[edge.to] = true;
    }
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    let mut state = vec![State::New; count];
    let mut back = vec![false; edges.len()];
    let starts = (0..count).filter(|v| !has_input[*v]);
    for start in starts.chain(0..count) {
        if state[start] != State::New {
            continue;
        }
        state[start] = State::Open;
        let mut path = vec![(start, 0)];
        while let Some((v, next)) = path.last_mut() {
            let Some(index) = out[*v].get(*next) else {
                state[*v] = State::Done;
                path.pop();
                continue;
            };
            *next += 1;
            let to = edges[*index].to;
            match state[to] {
                State::New => {
                    state[to] = State::Open;
                    path.push((to, 0));
                }
                State::Open => back[*index] = true,
                State::Done => {}
            }
        }
    }
    back
}

/// Every vertex goes `step` layers below the lowest one that leads to it.
fn assign_layers(count: usize, edges: &[(usize, usize)], step: usize) -> Vec<usize> {
    let mut out = vec![Vec::new(); count];
    let mut waiting = vec![0; count];
    for (from, to) in edges {
        out[*from].push(*to);
        waiting[*to] += 1;
    }
    let is_start: Vec<bool> = waiting.iter().map(|n| *n == 0).collect();
    let mut layer = vec![0; count];
    let mut ready: Vec<usize> = (0..count).filter(|v| is_start[*v]).collect();
    while let Some(v) = ready.pop() {
        for to in &out[v] {
            layer[*to] = layer[*to].max(layer[v] + step);
            waiting[*to] -= 1;
            if waiting[*to] == 0 {
                ready.push(*to);
            }
        }
    }
    // Starting points move next to what they lead to.
    for v in (0..count).filter(|v| is_start[*v]) {
        if let Some(first) = out[v].iter().map(|to| layer[*to]).min() {
            layer[v] = first - step;
        }
    }
    // Many vertices without edges would make one long row.
    let alone: Vec<usize> = (0..count)
        .filter(|v| is_start[*v] && out[*v].is_empty())
        .collect();
    if alone.len() > 4 {
        let columns = (alone.len() as f32).sqrt().ceil() as usize;
        for (index, v) in alone.into_iter().enumerate() {
            layer[v] = index / columns * step;
        }
    }
    layer
}

/// The bends of an edge, from its upper to its lower end.
#[derive(Default)]
struct Chain {
    bends: Vec<usize>,
    middle: Option<usize>,
}

impl Graph {
    fn new(
        items: &[Item],
        edges: &[Edge],
        forward: &[(usize, usize)],
        layer: &[usize],
    ) -> (Graph, Vec<Chain>) {
        let vertices = items.iter().zip(layer).map(|(item, layer)| Vertex {
            layer: *layer,
            size: item.size,
            band: item.band,
            is_item: true,
        });
        let mut graph = Graph {
            vertices: vertices.collect(),
            before: Vec::new(),
            after: Vec::new(),
            layers: Vec::new(),
        };
        let mut links = Vec::new();
        let mut chains = Vec::new();
        for (edge, (from, to)) in edges.iter().zip(forward) {
            let (first, last) = (layer[*from], layer[*to]);
            let mut chain = Chain::default();
            let used = graph.vertices.len() - items.len();
            if used + (last - first) > MOST_BENDS {
                chains.push(chain);
                continue;
            }
            // Layers with an odd number have no items.
            let middle = first + (((last - first) / 2) | 1);
            let mut previous = *from;
            for layer in first + 1..last {
                let label = edge.middle.filter(|_| layer == middle);
                let v = graph.vertices.len();
                graph.vertices.push(Vertex {
                    layer,
                    size: label.unwrap_or_default(),
                    band: items[*from].band,
                    is_item: false,
                });
                if label.is_some() {
                    chain.middle = Some(v);
                }
                chain.bends.push(v);
                links.push((previous, v));
                previous = v;
            }
            links.push((previous, *to));
            chains.push(chain);
        }
        graph.before = vec![Vec::new(); graph.vertices.len()];
        graph.after = vec![Vec::new(); graph.vertices.len()];
        for (upper, lower) in links {
            graph.after[upper].push(lower);
            graph.before[lower].push(upper);
        }
        graph.layers = graph.first_order();
        (graph, chains)
    }

    /// Vertices as they are met when following the edges.
    fn first_order(&self) -> Vec<Vec<usize>> {
        let count = self.vertices.iter().map(|v| v.layer + 1).max();
        let mut layers = vec![Vec::new(); count.unwrap_or(0)];
        let mut seen = vec![false; self.vertices.len()];
        let starts = (0..self.vertices.len()).filter(|v| self.before[*v].is_empty());
        for start in starts {
            let mut open = vec![start];
            while let Some(v) = open.pop() {
                if !std::mem::replace(&mut seen[v], true) {
                    layers[self.vertices[v].layer].push(v);
                    open.extend(self.after[v].iter().rev());
                }
            }
        }
        for layer in &mut layers {
            layer.sort_by_key(|v| self.vertices[*v].band);
        }
        layers
    }

    fn positions(&self) -> Vec<usize> {
        let mut position = vec![0; self.vertices.len()];
        for layer in &self.layers {
            for (index, v) in layer.iter().enumerate() {
                position[*v] = index;
            }
        }
        position
    }

    /// Moves vertices between their neighbours, down and up again, and keeps
    /// the best order that comes up.
    fn sort_layers(&mut self) {
        let mut best = (self.crossings(), self.layers.clone());
        for sweep in 0..ORDER_SWEEPS {
            if best.0 == 0 {
                break;
            }
            let down = sweep % 2 == 0;
            let count = self.layers.len();
            let mut position = self.positions();
            for step in 1..count {
                let index = if down { step } else { count - 1 - step };
                self.sort_layer(index, down, &mut position);
            }
            let crossings = self.crossings();
            if crossings < best.0 {
                best = (crossings, self.layers.clone());
            }
        }
        self.layers = best.1;
    }

    fn sort_layer(&mut self, index: usize, down: bool, position: &mut [usize]) {
        let neighbours = if down { &self.before } else { &self.after };
        let mut layer = std::mem::take(&mut self.layers[index]);
        let middle = |v: &usize| {
            let near = &neighbours[*v];
            if near.is_empty() {
                return position[*v] as f32;
            }
            near.iter().map(|n| position[*n] as f32).sum::<f32>() / near.len() as f32
        };
        let mut keyed: Vec<(usize, f32, usize)> = layer
            .iter()
            .map(|v| (self.vertices[*v].band, middle(v), *v))
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        layer.clear();
        layer.extend(keyed.into_iter().map(|(.., v)| v));
        for (at, v) in layer.iter().enumerate() {
            position[*v] = at;
        }
        self.layers[index] = layer;
    }

    fn crossings(&self) -> usize {
        let position = self.positions();
        let mut total = 0;
        for pair in self.layers.windows(2) {
            // Counts how many earlier lines end further to the right.
            let mut tree = vec![0usize; pair[1].len() + 1];
            let mut lines = 0;
            for v in &pair[0] {
                let mut ends: Vec<usize> = self.after[*v].iter().map(|n| position[*n]).collect();
                ends.sort_unstable();
                for end in &ends {
                    let mut up_to = 0;
                    let mut i = end + 1;
                    while i > 0 {
                        up_to += tree[i];
                        i &= i - 1;
                    }
                    total += lines - up_to;
                }
                for end in ends {
                    lines += 1;
                    let mut i = end + 1;
                    while i < tree.len() {
                        tree[i] += 1;
                        i += i.isolate_lowest_one();
                    }
                }
            }
        }
        total
    }

    /// Start and end of every layer.
    fn spans_along(&self, gap: f32) -> Vec<(f32, f32)> {
        let mut at = 0.;
        let spans = self.layers.iter().map(|layer| {
            let sizes = layer.iter().map(|v| self.vertices[*v].size.along);
            let start = at;
            let end = start + sizes.fold(0., f32::max);
            at = end + gap;
            (start, end)
        });
        spans.collect()
    }

    /// Coordinates across the flow, for every band by itself and then side by
    /// side.
    fn place_across(&self, bands: &[Band]) -> (Vec<f32>, Vec<(f32, f32)>) {
        let mut across = vec![0.; self.vertices.len()];
        let mut borders = Vec::new();
        let mut start = 0.;
        for (number, band) in bands.iter().enumerate() {
            let is_here = |v: &&usize| self.vertices[**v].band == number;
            let layers = self.layers.iter();
            let layers = layers.map(|layer| layer.iter().filter(is_here).copied().collect());
            let layers: Vec<Vec<usize>> = layers.collect();
            self.place_band(number, &layers, &mut across);
            let members: Vec<usize> = layers.into_iter().flatten().collect();
            let half = |v: &usize| self.vertices[*v].size.across / 2.;
            let low = members.iter().map(|v| across[*v] - half(v));
            let high = members.iter().map(|v| across[*v] + half(v));
            let (low, high) = (low.reduce(f32::min), high.reduce(f32::max));
            let (low, high) = (low.unwrap_or(0.), high.unwrap_or(0.));
            let inner = (high - low).max(band.least);
            let by = start + band.before + (inner - (high - low)) / 2. - low;
            for v in members {
                across[v] += by;
            }
            let end = start + band.before + inner + band.after;
            borders.push((start, end));
            start = end;
        }
        (across, borders)
    }

    /// Repeatedly moves each vertex to the middle of its neighbours, as far as
    /// the others in its layer allow.
    fn place_band(&self, band: usize, layers: &[Vec<usize>], across: &mut [f32]) {
        for layer in layers {
            let mut at = 0.;
            for (index, v) in layer.iter().enumerate() {
                if index > 0 {
                    at += self.distance(layer[index - 1], *v);
                }
                across[*v] = at;
            }
            layer.iter().for_each(|v| across[*v] -= at / 2.);
        }
        for sweep in 0..PLACE_SWEEPS {
            let down = sweep % 2 == 0;
            let both = sweep + 4 >= PLACE_SWEEPS;
            for step in 0..layers.len() {
                let index = if down { step } else { layers.len() - 1 - step };
                let layer = &layers[index];
                let wanted = layer
                    .iter()
                    .map(|v| self.wanted(*v, band, down, both, across));
                let wanted: Vec<(f32, f32)> = wanted.collect();
                let gaps: Vec<f32> = layer
                    .windows(2)
                    .map(|pair| self.distance(pair[0], pair[1]))
                    .collect();
                for (v, at) in layer.iter().zip(spread(&wanted, &gaps)) {
                    across[*v] = at;
                }
            }
        }
    }

    /// Between the middles of neighbours in a layer.
    fn distance(&self, a: usize, b: usize) -> f32 {
        let (a, b) = (&self.vertices[a], &self.vertices[b]);
        let gap = if a.is_item && b.is_item {
            ITEM_GAP
        } else {
            LINE_GAP
        };
        (a.size.across + b.size.across) / 2. + gap
    }

    /// Where a vertex would like to be, and how much.
    fn wanted(&self, v: usize, band: usize, down: bool, both: bool, across: &[f32]) -> (f32, f32) {
        let near = |here: bool, list: &'_ [usize]| -> Vec<usize> {
            let list = if here { list } else { &[] };
            let inside = |n: &&usize| self.vertices[**n].band == band;
            list.iter().filter(inside).copied().collect()
        };
        let mut neighbours = near(down || both, &self.before[v]);
        neighbours.extend(near(!down || both, &self.after[v]));
        let (mut sum, mut weights) = (0., 0.);
        for n in neighbours {
            // Long lines should be straight.
            let weight = match (self.vertices[v].is_item, self.vertices[n].is_item) {
                (false, false) => 8.,
                (true, true) => 1.,
                _ => 2.,
            };
            sum += across[n] * weight;
            weights += weight;
        }
        if weights == 0. {
            (across[v], 0.05)
        } else {
            (sum / weights, weights)
        }
    }
}

/// Places as close as possible to the wanted ones (with their weights) that
/// keep the order and at least the given distances.
pub fn spread(wanted: &[(f32, f32)], gaps: &[f32]) -> Vec<f32> {
    let mut offset = 0.;
    let mut offsets = Vec::with_capacity(wanted.len());
    // Runs of places that touch: sum of weighted wishes, weight, length.
    let mut runs: Vec<(f32, f32, usize)> = Vec::new();
    for (index, (at, weight)) in wanted.iter().enumerate() {
        if index > 0 {
            offset += gaps[index - 1];
        }
        offsets.push(offset);
        runs.push(((at - offset) * weight, *weight, 1));
        while let [.., before, last] = runs.as_mut_slice() {
            if before.0 / before.1 <= last.0 / last.1 {
                break;
            }
            *before = (before.0 + last.0, before.1 + last.1, before.2 + last.2);
            runs.pop();
        }
    }
    let starts = runs
        .into_iter()
        .flat_map(|(sum, weight, length)| std::iter::repeat_n(sum / weight, length));
    starts
        .zip(offsets)
        .map(|(at, offset)| at + offset)
        .collect()
}

/// Numbers of the pairs that more than one edge joins, in either direction.
pub fn repeated(pairs: &[(usize, usize)]) -> HashSet<usize> {
    let mut first = std::collections::HashMap::new();
    let mut found = HashSet::new();
    for (index, (a, b)) in pairs.iter().enumerate() {
        if let Some(earlier) = first.insert((*a.min(b), *a.max(b)), index) {
            found.extend([earlier, index]);
        }
    }
    found
}
