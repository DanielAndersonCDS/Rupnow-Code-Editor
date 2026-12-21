//! A small diagram builder model: flowchart / DFD / activity nodes and edges,
//! auto layout, JSON persistence and SVG / Mermaid export.
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum DiagramKind {
    Flowchart,
    Dfd,
    Activity,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum NodeKind {
    Start,
    End,
    Process,
    Decision,
    InputOutput,
    Entity,
    Store,
    Activity,
    Fork,
    Join,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Node {
    pub id: usize,
    pub kind: NodeKind,
    pub label: String,
    /// Canvas position of the box centre.
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Edge {
    pub id: usize,
    pub from: usize,
    pub to: usize,
    pub label: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Diagram {
    pub kind: DiagramKind,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(default)]
    next_id: usize,
}

impl Default for Diagram {
    fn default() -> Self {
        Diagram::new(DiagramKind::Flowchart)
    }
}

impl DiagramKind {
    pub fn name(self) -> &'static str {
        match self {
            DiagramKind::Flowchart => "Flowchart",
            DiagramKind::Dfd => "DFD",
            DiagramKind::Activity => "Activity",
        }
    }
}

impl NodeKind {
    pub fn name(self) -> &'static str {
        match self {
            NodeKind::Start => "Start",
            NodeKind::End => "End",
            NodeKind::Process => "Process",
            NodeKind::Decision => "Decision",
            NodeKind::InputOutput => "Input / Output",
            NodeKind::Entity => "External entity",
            NodeKind::Store => "Data store",
            NodeKind::Activity => "Activity",
            NodeKind::Fork => "Fork",
            NodeKind::Join => "Join",
        }
    }
}

pub fn palette(k: DiagramKind) -> &'static [NodeKind] {
    match k {
        DiagramKind::Flowchart => &[NodeKind::Start, NodeKind::Process, NodeKind::Decision, NodeKind::InputOutput, NodeKind::End],
        DiagramKind::Dfd => &[NodeKind::Entity, NodeKind::Process, NodeKind::Store],
        DiagramKind::Activity => &[NodeKind::Start, NodeKind::Activity, NodeKind::Decision, NodeKind::Fork, NodeKind::Join, NodeKind::End],
    }
}

impl Diagram {
    pub fn new(kind: DiagramKind) -> Self {
        Diagram { kind, nodes: Vec::new(), edges: Vec::new(), next_id: 1 }
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.edges.clear();
        self.next_id = 1;
    }

    fn id(&mut self) -> usize {
        if self.next_id == 0 {
            self.next_id = self.nodes.iter().map(|n| n.id).chain(self.edges.iter().map(|e| e.id)).max().unwrap_or(0) + 1;
        }
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn add_node(&mut self, kind: NodeKind) -> usize {
        let id = self.id();
        // First free slot of the starting grid (deleting nodes must not cause overlap).
        let mut k = self.nodes.len();
        let (mut x, mut y) = (0.0, 0.0);
        loop {
            x = 120.0 + (k % 4) as f32 * 230.0;
            y = 80.0 + (k / 4) as f32 * 120.0;
            if !self.nodes.iter().any(|o| (o.x - x).abs() < 1.0 && (o.y - y).abs() < 1.0) {
                break;
            }
            k += 1;
        }
        self.nodes.push(Node { id, kind, label: kind.name().to_string(), x, y });
        id
    }

    pub fn remove_node(&mut self, id: usize) {
        self.nodes.retain(|n| n.id != id);
        self.edges.retain(|e| e.from != id && e.to != id);
    }

    pub fn add_edge(&mut self, from: usize, to: usize, label: &str) -> Option<usize> {
        if from == to || self.node(from).is_none() || self.node(to).is_none() {
            return None;
        }
        if let Some(e) = self.edges.iter().find(|e| e.from == from && e.to == to) {
            return Some(e.id);
        }
        let id = self.id();
        self.edges.push(Edge { id, from, to, label: label.to_string() });
        Some(id)
    }

    pub fn remove_edge(&mut self, id: usize) {
        self.edges.retain(|e| e.id != id);
    }

    pub fn node(&self, id: usize) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// Simple layered layout: sources on top (or on the left for a DFD).
    pub fn auto_layout(&mut self) {
        let n = self.nodes.len();
        if n == 0 {
            return;
        }
        let pos: HashMap<usize, usize> = self.nodes.iter().enumerate().map(|(i, x)| (x.id, i)).collect();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut indeg = vec![0usize; n];
        for e in &self.edges {
            if let (Some(&a), Some(&b)) = (pos.get(&e.from), pos.get(&e.to)) {
                if a != b {
                    adj[a].push(b);
                    indeg[b] += 1;
                }
            }
        }
        let mut layer = vec![0usize; n];
        let mut q: std::collections::VecDeque<usize> = (0..n).filter(|i| indeg[*i] == 0).collect();
        if q.is_empty() {
            q.push_back(0);
        }
        let mut guard = 0usize;
        while let Some(u) = q.pop_front() {
            guard += 1;
            if guard > n * 4 + 8 {
                break;
            }
            for &v in &adj[u] {
                layer[v] = layer[v].max(layer[u] + 1);
                indeg[v] = indeg[v].saturating_sub(1);
                if indeg[v] == 0 {
                    q.push_back(v);
                }
            }
        }
        let mut per: HashMap<usize, usize> = HashMap::new();
        for i in 0..n {
            let l = layer[i];
            let k = per.entry(l).or_insert(0);
            let (x, y) = match self.kind {
                DiagramKind::Dfd => (90.0 + l as f32 * 260.0, 80.0 + *k as f32 * 120.0),
                _ => (90.0 + *k as f32 * 210.0, 80.0 + l as f32 * 120.0),
            };
            *k += 1;
            self.nodes[i].x = x;
            self.nodes[i].y = y;
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn from_json(s: &str) -> Result<Diagram, String> {
        let mut d: Diagram = serde_json::from_str(s).map_err(|e| e.to_string())?;
        d.next_id = d.nodes.iter().map(|n| n.id).chain(d.edges.iter().map(|e| e.id)).max().unwrap_or(0) + 1;
        Ok(d)
    }

    pub fn to_mermaid(&self) -> String {
        let mut s = String::from(match self.kind {
            DiagramKind::Dfd => "flowchart LR\n",
            _ => "flowchart TD\n",
        });
        for n in &self.nodes {
            let t = mermaid_esc(&n.label);
            let line = match n.kind {
                NodeKind::Start | NodeKind::End => format!("    n{}([\"{}\"])\n", n.id, t),
                NodeKind::Process | NodeKind::Activity => format!("    n{}(\"{}\")\n", n.id, t),
                NodeKind::Decision => format!("    n{}{{{{\"{}\"}}}}\n", n.id, t),
                NodeKind::InputOutput => format!("    n{}[/\"{}\"/]\n", n.id, t),
                NodeKind::Entity => format!("    n{}[\"{}\"]\n", n.id, t),
                NodeKind::Store => format!("    n{}[(\"{}\")]\n", n.id, t),
                NodeKind::Fork | NodeKind::Join => format!("    n{}[[\"{}\"]]\n", n.id, t),
            };
            s.push_str(&line);
        }
        for e in &self.edges {
            let l = mermaid_esc(&e.label);
            if l.is_empty() {
                s.push_str(&format!("    n{} --> n{}\n", e.from, e.to));
            } else {
                s.push_str(&format!("    n{} -->|{}| n{}\n", e.from, e.to, l));
            }
        }
        s
    }

    pub fn to_svg(&self) -> String {
        let (mut minx, mut miny, mut maxx, mut maxy) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for n in &self.nodes {
            let (w, h) = node_size(n.kind, &n.label);
            minx = minx.min(n.x - w / 2.0);
            maxx = maxx.max(n.x + w / 2.0);
            miny = miny.min(n.y - h / 2.0);
            maxy = maxy.max(n.y + h / 2.0);
        }
        if self.nodes.is_empty() {
            minx = 0.0;
            miny = 0.0;
            maxx = 200.0;
            maxy = 100.0;
        }
        let (ox, oy) = (24.0 - minx, 24.0 - miny);
        let (w, h) = (maxx - minx + 48.0, maxy - miny + 48.0);
        let mut s = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.1}\" height=\"{h:.1}\" viewBox=\"0 0 {w:.1} {h:.1}\" font-family=\"monospace\" font-size=\"12\">\n<rect width=\"100%\" height=\"100%\" fill=\"#1e1e2e\"/>\n<defs><marker id=\"a\" markerWidth=\"8\" markerHeight=\"8\" refX=\"7\" refY=\"4\" orient=\"auto\"><path d=\"M0,0 L8,4 L0,8 z\" fill=\"#a6adc8\"/></marker></defs>\n"
        );
        let rects: HashMap<usize, (f32, f32, f32, f32)> = self.nodes.iter().map(|n| {
            let (nw, nh) = node_size(n.kind, &n.label);
            (n.id, (n.x + ox, n.y + oy, nw, nh))
        }).collect();
        for e in &self.edges {
            let (Some(a), Some(b)) = (rects.get(&e.from), rects.get(&e.to)) else { continue };
            let s0 = edge_point(a.0, a.1, a.2, a.3, (b.0, b.1));
            let s1 = edge_point(b.0, b.1, b.2, b.3, (a.0, a.1));
            s.push_str(&format!(
                "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"#a6adc8\" stroke-width=\"1.5\" marker-end=\"url(#a)\"/>\n",
                s0.0, s0.1, s1.0, s1.1
            ));
            if !e.label.is_empty() {
                let mx = (s0.0 + s1.0) / 2.0;
                let my = (s0.1 + s1.1) / 2.0 - 6.0;
                s.push_str(&format!("<text x=\"{mx:.1}\" y=\"{my:.1}\" fill=\"#f9e2af\" font-size=\"10\" text-anchor=\"middle\">{}</text>\n", esc(&e.label)));
            }
        }
        for n in &self.nodes {
            let (x, y, nw, nh) = rects[&n.id];
            let (cx, cy) = (x, y);
            let (col, fill) = svg_colors(n.kind);
            match n.kind {
                NodeKind::Decision => {
                    s.push_str(&format!(
                        "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{fill}\" stroke=\"{col}\" stroke-width=\"1.5\"/>\n",
                        cx, cy - nh / 2.0, cx + nw / 2.0, cy, cx, cy + nh / 2.0, cx - nw / 2.0, cy
                    ));
                }
                NodeKind::InputOutput => {
                    let sk = 16.0;
                    s.push_str(&format!(
                        "<polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"{fill}\" stroke=\"{col}\" stroke-width=\"1.5\"/>\n",
                        cx - nw / 2.0 + sk, cy - nh / 2.0, cx + nw / 2.0, cy - nh / 2.0, cx + nw / 2.0 - sk, cy + nh / 2.0, cx - nw / 2.0, cy + nh / 2.0
                    ));
                }
                NodeKind::Start | NodeKind::End => {
                    s.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"{:.1}\" fill=\"{fill}\" stroke=\"{col}\" stroke-width=\"1.5\"/>\n",
                        cx - nw / 2.0, cy - nh / 2.0, nw, nh, nh / 2.0
                    ));
                }
                NodeKind::Fork | NodeKind::Join => {
                    s.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"2\" fill=\"{col}\" stroke=\"{col}\"/>\n",
                        cx - nw / 2.0, cy - nh / 2.0, nw, nh
                    ));
                }
                _ => {
                    s.push_str(&format!(
                        "<rect x=\"{:.1}\" y=\"{:.1}\" width=\"{:.1}\" height=\"{:.1}\" rx=\"5\" fill=\"{fill}\" stroke=\"{col}\" stroke-width=\"1.5\"/>\n",
                        cx - nw / 2.0, cy - nh / 2.0, nw, nh
                    ));
                }
            }
            if n.kind == NodeKind::Store {
                s.push_str(&format!("<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" stroke=\"{col}\" stroke-width=\"1.5\"/>\n", cx - nw / 2.0 + 30.0, cy - nh / 2.0, cx - nw / 2.0 + 30.0, cy + nh / 2.0));
            }
            s.push_str(&format!(
                "<text x=\"{cx:.1}\" y=\"{cy:.1}\" fill=\"#cdd6f4\" text-anchor=\"middle\" dominant-baseline=\"central\">{}</text>\n",
                esc(&short(&n.label, 30))
            ));
        }
        s.push_str("</svg>\n");
        s
    }
}

fn svg_colors(k: NodeKind) -> (&'static str, &'static str) {
    let col = match k {
        NodeKind::Start => "#a6e3a1",
        NodeKind::End => "#f38ba8",
        NodeKind::Process => "#89b4fa",
        NodeKind::Decision => "#f9e2af",
        NodeKind::InputOutput => "#fab387",
        NodeKind::Entity => "#a6e3a1",
        NodeKind::Store => "#cba6f7",
        NodeKind::Activity => "#94e2d5",
        NodeKind::Fork | NodeKind::Join => "#89dceb",
    };
    (col, "#313244")
}

fn mermaid_esc(s: &str) -> String {
    s.replace('"', "'").replace('|', "/").replace('[', "(").replace(']', ")").replace('{', "(").replace('}', ")").replace('\n', " ")
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn short(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let mut o: String = s.chars().take(n.saturating_sub(1)).collect();
        o.push('…');
        o
    }
}

/// Box size for a node, in points.
pub fn node_size(kind: NodeKind, label: &str) -> (f32, f32) {
    let chars = label.chars().count().min(32) as f32;
    match kind {
        NodeKind::Fork | NodeKind::Join => (170.0, 14.0),
        NodeKind::Start | NodeKind::End => ((chars * 7.0 + 36.0).max(90.0), 34.0),
        NodeKind::Decision => ((chars * 7.5 + 54.0).max(110.0), 64.0),
        NodeKind::Store => ((chars * 7.0 + 54.0).max(120.0), 40.0),
        _ => ((chars * 7.0 + 28.0).max(110.0), 42.0),
    }
}

/// Where the line from the centre of a box leaves the box, toward `toward`.
pub fn edge_point(cx: f32, cy: f32, w: f32, h: f32, toward: (f32, f32)) -> (f32, f32) {
    let d = (toward.0 - cx, toward.1 - cy);
    if d.0.abs() < 1e-3 && d.1.abs() < 1e-3 {
        return (cx, cy);
    }
    let tx = if d.0.abs() > 1e-3 { (w / 2.0) / d.0.abs() } else { f32::INFINITY };
    let ty = if d.1.abs() > 1e-3 { (h / 2.0) / d.1.abs() } else { f32::INFINITY };
    let t = tx.min(ty);
    (cx + d.0 * t, cy + d.1 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_roundtrip_and_export() {
        let mut d = Diagram::new(DiagramKind::Dfd);
        let a = d.add_node(NodeKind::Entity);
        let b = d.add_node(NodeKind::Process);
        let c = d.add_node(NodeKind::Store);
        assert!(d.add_edge(a, b, "input").is_some());
        assert!(d.add_edge(b, c, "write").is_some());
        assert_eq!(d.edges.len(), 2);
        d.auto_layout();
        let json = d.to_json();
        let d2 = Diagram::from_json(&json).unwrap();
        assert_eq!((d2.nodes.len(), d2.edges.len()), (3, 2));
        let m = d2.to_mermaid();
        assert!(m.starts_with("flowchart LR"));
        assert!(m.contains("input"));
        assert!(d2.to_svg().contains("<svg"));
        assert!(d2.node(a).is_some());
    }

    #[test]
    fn removing_a_node_removes_its_edges() {
        let mut d = Diagram::new(DiagramKind::Flowchart);
        let a = d.add_node(NodeKind::Start);
        let b = d.add_node(NodeKind::Process);
        d.add_edge(a, b, "");
        d.remove_node(a);
        assert_eq!(d.nodes.len(), 1);
        assert!(d.edges.is_empty());
    }

    #[test]
    fn activity_uses_its_palette() {
        let d = Diagram::new(DiagramKind::Activity);
        assert!(palette(d.kind).contains(&NodeKind::Activity));
        let mut d = d;
        let a = d.add_node(NodeKind::Start);
        let b = d.add_node(NodeKind::Activity);
        d.add_edge(a, b, "begin");
        assert!(d.to_mermaid().starts_with("flowchart TD"));
        assert!(d.to_svg().contains("<rect"));
    }

    #[test]
    fn auto_layout_separates_nodes() {
        let mut d = Diagram::new(DiagramKind::Flowchart);
        let a = d.add_node(NodeKind::Start);
        let b = d.add_node(NodeKind::Process);
        let c = d.add_node(NodeKind::End);
        d.add_edge(a, b, "");
        d.add_edge(b, c, "");
        d.auto_layout();
        let pts: Vec<(f32, f32)> = d.nodes.iter().map(|n| (n.x, n.y)).collect();
        assert!(pts[0] != pts[1] && pts[1] != pts[2] && pts[0] != pts[2]);
        assert!(d.nodes[1].y > d.nodes[0].y); // downstream is lower
    }
}
