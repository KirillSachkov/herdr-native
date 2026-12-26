use super::*;
use gpui::{PathBuilder, point};

struct Link {
    from: usize,
    to: usize,
    label: String,
}
struct BoxAt {
    x: f32,
    y: f32,
    w: f32,
}
struct Map {
    links: Vec<Link>,
    boxes: Vec<BoxAt>,
    height: f32,
    across: bool,
}
fn name(v: &Value, key: &str, other: &str) -> String {
    text(v.get(key).or_else(|| v.get(other)).unwrap_or(v))
}
fn visit(i: usize, links: &[Link], marks: &mut [u8], order: &mut Vec<usize>) {
    if marks[i] != 0 {
        return;
    }
    marks[i] = 1;
    for link in links.iter().filter(|e| e.from == i) {
        visit(link.to, links, marks, order)
    }
    marks[i] = 2;
    order.push(i);
}
fn layout(d: &Value, width: f32) -> Result<Map, String> {
    let nodes = list(&d["nodes"]);
    let mut ids = HashMap::new();
    for (i, node) in nodes.iter().enumerate() {
        let id = name(node, "id", "title");
        if ids.insert(id.clone(), i).is_some() {
            return Err(format!("{} {id}", t("Repeated node", "Повтор узла")));
        }
    }
    let mut links = vec![];
    let find = |key: String| {
        ids.get(&key)
            .copied()
            .ok_or_else(|| format!("{} {key}", t("Unknown node", "Нет узла")))
    };
    for edge in list(&d["edges"]) {
        let get = |i: usize, k: &str| text(if edge.is_array() { &edge[i] } else { &edge[k] });
        let from = find(get(0, "from"))?;
        let to = find(get(1, "to"))?;
        if from != to {
            links.push(Link {
                from,
                to,
                label: get(2, "label"),
            })
        }
    }
    let n = nodes.len();
    let mut marks = vec![0; n];
    let mut order = vec![];
    for i in 0..n {
        visit(i, &links, &mut marks, &mut order)
    }
    let mut levels = vec![0; n];
    for &i in order.iter().rev() {
        marks[i] = 3;
        for e in links.iter().filter(|e| e.from == i && marks[e.to] != 3) {
            levels[e.to] = levels[e.to].max(levels[i] + 1)
        }
    }
    let count = levels.iter().copied().max().unwrap_or(0) + 1;
    let across = width >= 118. * count as f32;
    let cell = width / count as f32;
    let mut boxes: Vec<_> = (0..n)
        .map(|_| BoxAt {
            x: 0.,
            y: 0.,
            w: 0.,
        })
        .collect();
    let mut height = 0f32;
    for level in 0..count {
        let group: Vec<_> = (0..n).filter(|i| levels[*i] == level).collect();
        let columns = if across {
            1
        } else {
            group.len().min((width / 118.).floor() as usize).max(1)
        };
        let w = width / columns as f32;
        let y = if across { 0. } else { height };
        for (i, &node) in group.iter().enumerate() {
            let (x, bw) = if across {
                (cell * level as f32 + 8., cell - 16.)
            } else {
                (w * (i % columns) as f32 + 5., w - 10.)
            };
            let top = y + (i / columns) as f32 * 76.;
            boxes[node] = BoxAt { x, y: top, w: bw };
            height = height.max(top + 76.);
        }
    }
    Ok(Map {
        boxes,
        links,
        height,
        across,
    })
}

impl Ui<'_> {
    pub(super) fn flow(self, b: &Block, state: &State, cx: &mut Context<Feed>) -> Div {
        let g = match layout(&b.data, self.width) {
            Ok(g) => g,
            Err(why) => return self.error(b.id, &why, cx),
        };
        let nodes = list(&b.data["nodes"]);
        let l = self.look;
        let mut close = HashSet::new();
        let mut paths = Vec::new();
        let mut room = div().relative().w_full().h(px(g.height));
        for e in &g.links {
            let lit = state.selected == Some(e.from) || state.selected == Some(e.to);
            if lit {
                close.extend([e.from, e.to]);
            }
            let a = &g.boxes[e.from];
            let z = &g.boxes[e.to];
            let ax = a.x + a.w / 2.;
            let zx = z.x + z.w / 2.;
            let ay = a.y + 23.;
            let zy = z.y + 23.;
            let points = if g.across && zx > ax {
                let middle = (ax + zx) / 2.;
                vec![
                    (a.x + a.w, ay),
                    (middle, ay),
                    (middle, zy),
                    (z.x, zy),
                    (z.x - 5., zy - 4.),
                    (z.x, zy),
                    (z.x - 5., zy + 4.),
                ]
            } else if !g.across && zy > ay {
                vec![
                    (ax, ay + 23.),
                    (ax, ay + 37.),
                    (zx, ay + 37.),
                    (zx, z.y),
                    (zx - 4., z.y - 5.),
                    (zx, z.y),
                    (zx + 4., z.y - 5.),
                ]
            } else {
                let y = ay.max(zy) + 43.;
                vec![
                    (ax, ay + 23.),
                    (ax, y),
                    (zx, y),
                    (zx, zy + 23.),
                    (zx - 4., zy + 28.),
                    (zx, zy + 23.),
                    (zx + 4., zy + 28.),
                ]
            };
            let color = if lit {
                hue(l, 0)
            } else if state.selected.is_none() {
                l.dim
            } else {
                l.border
            };
            paths.push((points, color));
        }
        room = room.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    for (points, color) in paths {
                        let mut path = PathBuilder::stroke(px(1.5));
                        for (i, (x, y)) in points.into_iter().enumerate() {
                            let at = bounds.origin + point(px(x), px(y));
                            if i == 0 {
                                path.move_to(at)
                            } else {
                                path.line_to(at)
                            }
                        }
                        if let Ok(p) = path.build() {
                            window.paint_path(p, color)
                        }
                    }
                },
            )
            .absolute()
            .size_full(),
        );
        for (i, node) in nodes.iter().enumerate() {
            let p = &g.boxes[i];
            let active = state.selected == Some(i);
            let name = name(node, "title", "id");
            let mut labels = vec![];
            for edge in g
                .links
                .iter()
                .filter(|e| e.from == i && !e.label.is_empty())
            {
                labels.push(edge.label.as_str())
            }
            let label = labels.join(" · ");
            room = room.child(
                action(self.id(b.id, i), name, active, l)
                    .absolute()
                    .left(px(p.x))
                    .top(px(p.y))
                    .w(px(p.w))
                    .h(px(46.))
                    .py(px(13.))
                    .border_1()
                    .border_color(if active || close.contains(&i) {
                        hue(l, 0)
                    } else {
                        l.border
                    })
                    .text_center()
                    .truncate()
                    .when(
                        state.selected.is_some() && !active && !close.contains(&i),
                        |d| d.opacity(0.45),
                    )
                    .on_click(self.change(b.id, move |s| s.selected = (!active).then_some(i), cx)),
            );
            if !label.is_empty() {
                room = room.child(
                    small(l)
                        .absolute()
                        .left(px(p.x))
                        .top(px(p.y + 47.))
                        .w(px(p.w))
                        .truncate()
                        .text_center()
                        .child(label),
                )
            }
        }
        let mut out = col().child(room);
        if let Some(i) = state.selected
            && let Some(s) = nodes.get(i).and_then(|n| n["text"].as_str())
        {
            out = out.child(
                div()
                    .debug_selector(|| format!("node: {i}"))
                    .child(self.prose(self.id(b.id, "description"), s.into(), cx)),
            )
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn directed_cycles_keep_a_back_link_and_fit_the_column() {
        let d = json!({"nodes":["a","b","c","d","e"],"edges":[["a","b"],["b","c"],["c","a"],["a","d"],["d","e"],["a","e"],["a","a"]]});
        for w in [190., 320., 700.] {
            let g = layout(&d, w).unwrap();
            assert_eq!(g.links.len(), 6);
            if w == 700. {
                assert!(g.across && g.boxes[2].x > g.boxes[1].x && g.boxes[1].x > g.boxes[0].x)
            }
            for (i, p) in g.boxes.iter().enumerate() {
                assert!(p.x >= 0. && p.x + p.w <= w && p.y + 46. <= g.height);
                for q in &g.boxes[i + 1..] {
                    assert!(p.x + p.w <= q.x || q.x + q.w <= p.x || (p.y - q.y).abs() >= 46.)
                }
            }
        }
        for d in [
            json!({"nodes":["bad","bad"]}),
            json!({"nodes":["a"],"edges":[["a","bad"]]}),
        ] {
            assert!(layout(&d, 500.).err().unwrap().contains("bad"))
        }
    }
}
