use super::*;

const SPACING: Spacing = Spacing {
    node_gap: 3,
    edge_gap: 1,
    rank_gap: 1,
    track_gap: 1,
    cluster_cross_pad: 2,
    cluster_main_pad: 1,
    port_inset: 1,
    loop_size: 2,
    turn: 0,
    loop_inset: 0,
    loop_gap: 1,
};

const CONFIG: Config = Config {
    vertical: SPACING,
    horizontal: SPACING,
};

fn node(w: i32, h: i32) -> NodeSpec {
    NodeSpec {
        size: Size::new(w, h),
        parent: None,
    }
}

fn edge(from: usize, to: usize) -> EdgeSpec {
    EdgeSpec {
        from: Item::Node(from),
        to: Item::Node(to),
        min_len: 1,
        label: None,
        ends: Default::default(),
        leads: [0, 0],
        heads: [0, 0],
        constraint: true,
        ports: [None; 2],
        anchors: [None; 2],
    }
}

fn pts(list: &[(i32, i32)]) -> Vec<Point> {
    list.iter().map(|&(x, y)| Point::new(x, y)).collect()
}

#[test]
fn two_nodes_top_bottom() {
    let g = Graph {
        nodes: vec![node(5, 3), node(5, 3)],
        edges: vec![edge(0, 1)],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    assert_eq!(l.nodes, [Rect::new(0, 0, 5, 3), Rect::new(0, 5, 5, 3)]);
    assert_eq!(l.size, Size::new(5, 8));
    let route = l.edges[0].as_ref().unwrap();
    assert_eq!(route.points, pts(&[(2, 2), (2, 5)]));
    assert_eq!(route.label, None);
}

#[test]
fn a_cycle_starting_in_a_cluster_keeps_the_first_node_on_top() {
    // 0 and 1 are in a cluster; 1 -> 2 -> 0 closes the loop.
    let inside = NodeSpec {
        parent: Some(0),
        ..node(5, 3)
    };
    let g = Graph {
        nodes: vec![inside.clone(), inside, node(5, 3)],
        clusters: vec![cluster(None, None)],
        edges: vec![edge(0, 1), edge(1, 2), edge(2, 0)],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    assert!(l.nodes[0].y < l.nodes[1].y);
    assert!(l.nodes[1].y < l.nodes[2].y);
}

#[test]
fn directions() {
    let mut g = Graph {
        nodes: vec![node(5, 3), node(5, 3)],
        edges: vec![edge(0, 1)],
        ..Graph::default()
    };
    g.direction = Direction::BottomTop;
    let l = layout(&g, &CONFIG).unwrap();
    assert_eq!(l.nodes, [Rect::new(0, 5, 5, 3), Rect::new(0, 0, 5, 3)]);
    assert_eq!(l.edges[0].as_ref().unwrap().points, pts(&[(2, 5), (2, 2)]));

    g.direction = Direction::LeftRight;
    let l = layout(&g, &CONFIG).unwrap();
    assert_eq!(l.nodes, [Rect::new(0, 0, 5, 3), Rect::new(7, 0, 5, 3)]);
    assert_eq!(l.size, Size::new(12, 3));
    assert_eq!(l.edges[0].as_ref().unwrap().points, pts(&[(4, 1), (7, 1)]));

    g.direction = Direction::RightLeft;
    let l = layout(&g, &CONFIG).unwrap();
    assert_eq!(l.nodes, [Rect::new(7, 0, 5, 3), Rect::new(0, 0, 5, 3)]);
    assert_eq!(l.edges[0].as_ref().unwrap().points, pts(&[(7, 1), (4, 1)]));
}

fn cluster(parent: Option<usize>, direction: Option<Direction>) -> ClusterSpec {
    ClusterSpec {
        parent,
        direction,
        title: Size::default(),
        lane: false,
    }
}

fn member(parent: usize) -> NodeSpec {
    NodeSpec {
        size: Size::new(5, 3),
        parent: Some(parent),
    }
}

/// LAYOUT-3, Mermaid's "Limitation" example: an edge to the subgraph itself keeps its
/// direction, and an edge to a node inside it drops the direction.
#[test]
fn cluster_direction_survives_an_edge_to_the_cluster() {
    // Nodes 0-1 in cluster 0, 2-3 in cluster 1, 4 outside; every cluster is top to bottom.
    let g = |to_inner: bool| Graph {
        direction: Direction::LeftRight,
        nodes: vec![member(0), member(0), member(1), member(1), node(5, 3)],
        clusters: vec![
            cluster(None, Some(Direction::TopBottom)),
            cluster(None, Some(Direction::TopBottom)),
        ],
        edges: vec![
            edge(0, 1),
            edge(2, 3),
            EdgeSpec {
                to: Item::Cluster(0),
                ..edge(4, 0)
            },
            EdgeSpec {
                to: if to_inner {
                    Item::Node(2)
                } else {
                    Item::Cluster(1)
                },
                ..edge(4, 2)
            },
        ],
        ..Graph::default()
    };
    let stacked = |l: &Layout, a: usize, b: usize| l.nodes[a].x == l.nodes[b].x;
    let l = layout(&g(false), &CONFIG).unwrap();
    assert!(stacked(&l, 0, 1) && stacked(&l, 2, 3), "{:?}", l.nodes);
    let l = layout(&g(true), &CONFIG).unwrap();
    assert!(stacked(&l, 0, 1), "{:?}", l.nodes);
    assert!(!stacked(&l, 2, 3), "{:?}", l.nodes);
}

/// LAYOUT-3, Mermaid's "Direction in subgraphs" example: clusters linked to as a whole keep
/// theirs.
#[test]
fn nested_cluster_directions_are_kept() {
    // Cluster 0 is top to bottom and holds cluster 1 (right to left) and 2 (bottom to top).
    let g = Graph {
        direction: Direction::LeftRight,
        nodes: vec![
            member(1),
            member(1),
            member(2),
            member(2),
            node(5, 3),
            node(5, 3),
        ],
        clusters: vec![
            cluster(None, Some(Direction::TopBottom)),
            cluster(Some(0), Some(Direction::RightLeft)),
            cluster(Some(0), Some(Direction::BottomTop)),
        ],
        edges: vec![
            edge(0, 1),
            edge(2, 3),
            EdgeSpec {
                to: Item::Cluster(0),
                ..edge(4, 0)
            },
            EdgeSpec {
                from: Item::Cluster(0),
                to: Item::Node(5),
                ..edge(0, 0)
            },
            EdgeSpec {
                from: Item::Cluster(1),
                to: Item::Cluster(2),
                ..edge(0, 0)
            },
        ],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    let (b1, b2) = (l.clusters[1], l.clusters[2]);
    // TOP is top to bottom: B1 above B2.
    assert!(b1.bottom() <= b2.y, "{b1:?} {b2:?}");
    // B1 runs right to left, B2 bottom to top.
    assert!(l.nodes[1].x < l.nodes[0].x && l.nodes[1].y == l.nodes[0].y);
    assert!(l.nodes[3].y < l.nodes[2].y && l.nodes[3].x == l.nodes[2].x);
}

/// An edge ending at a titled cluster does not run over the title, whatever the cluster's
/// direction.
#[test]
fn edge_to_titled_cluster_clears_the_title() {
    for direction in [
        None,
        Some(Direction::TopBottom),
        Some(Direction::BottomTop),
        Some(Direction::LeftRight),
        Some(Direction::RightLeft),
    ] {
        let mut c = cluster(None, direction);
        c.title = Size::new(1, 1);
        let g = Graph {
            nodes: vec![node(3, 3)],
            clusters: vec![c],
            edges: vec![EdgeSpec {
                to: Item::Cluster(0),
                ..edge(0, 0)
            }],
            ..Graph::default()
        };
        let l = layout(&g, &CONFIG).unwrap();
        let title = l.titles[0].unwrap();
        let route = l.edges[0].as_ref().unwrap();
        assert!(
            route.points.iter().all(|&p| !title.contains(p)),
            "{direction:?}: {title:?} {:?}",
            route.points
        );
    }
}

#[test]
fn ports_fit_a_narrow_cluster_border() {
    let g = Graph {
        nodes: vec![node(3, 3); 2],
        clusters: vec![cluster(None, Some(Direction::BottomTop))],
        edges: (0..2)
            .map(|n| EdgeSpec {
                to: Item::Cluster(0),
                ..edge(n, n)
            })
            .collect(),
        ..Graph::default()
    };
    let config = Config {
        vertical: Spacing {
            port_inset: 10,
            ..SPACING
        },
        ..CONFIG
    };
    let l = layout(&g, &config).unwrap();
    let cluster = l.clusters[0];
    let ends: Vec<_> = l
        .edges
        .iter()
        .map(|route| *route.as_ref().unwrap().points.last().unwrap())
        .collect();
    assert!(
        ends.iter().all(|&end| cluster.on_border(end)),
        "{ends:?} outside {cluster:?}"
    );
    assert!(ends[0].x < ends[1].x, "{ends:?}");
}

/// An edge between a cluster and one of its descendants has no route.
#[test]
fn edge_to_own_descendant_is_unroutable() {
    let g = Graph {
        nodes: vec![member(0), member(0)],
        clusters: vec![cluster(None, None)],
        edges: vec![
            edge(0, 1),
            EdgeSpec {
                from: Item::Cluster(0),
                to: Item::Node(0),
                ..edge(0, 0)
            },
            EdgeSpec {
                from: Item::Node(1),
                to: Item::Cluster(0),
                ..edge(0, 0)
            },
        ],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    assert!(l.edges[0].is_some());
    assert!(l.edges[1].is_none() && l.edges[2].is_none());
}

#[test]
fn bad_cluster_parents_are_top_level() {
    let cluster = |parent| ClusterSpec {
        parent: Some(parent),
        direction: None,
        title: Size::default(),
        lane: false,
    };
    // Cluster 0 and 1 name each other, 2 names itself, and 3 names a missing cluster.
    let g = Graph {
        nodes: vec![NodeSpec {
            size: Size::new(5, 3),
            parent: Some(1),
        }],
        clusters: vec![cluster(1), cluster(0), cluster(2), cluster(9)],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    let inside = |a: Rect, b: Rect| a.x > b.x && a.right() < b.right() && a.y > b.y;
    assert!(inside(l.clusters[1], l.clusters[0]));
    assert!(inside(l.nodes[0], l.clusters[1]));
    for c in [2, 3] {
        assert!(!inside(l.clusters[c], l.clusters[0]));
    }
}

#[test]
fn simplify_keeps_turns_back() {
    assert_eq!(
        simplify(pts(&[(0, 5), (0, 3), (0, 0), (0, 4), (4, 4)])),
        pts(&[(0, 5), (0, 0), (0, 4), (4, 4)])
    );
    assert_eq!(
        simplify(pts(&[(0, 0), (2, 0), (2, 0), (5, 0)])),
        pts(&[(0, 0), (5, 0)])
    );
}

/// LAYOUT-4: grouped nodes share a rank; an edge between neighbors there is straight, and
/// others run through the gap below.
#[test]
fn flat_edges() {
    let g = Graph {
        nodes: vec![node(5, 3), node(5, 3), node(5, 3)],
        edges: vec![edge(0, 1), edge(0, 2)],
        same_rank: vec![vec![0, 1, 2]],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    assert!(l.nodes.iter().all(|r| r.y == 0), "{:?}", l.nodes);
    let (a, b) = (l.nodes[0], l.nodes[1]);
    let straight = &l.edges[0].as_ref().unwrap().points;
    assert_eq!(*straight, pts(&[(a.right(), 1), (b.x, 1)]));
    let below = &l.edges[1].as_ref().unwrap().points;
    assert_eq!(below.len(), 4, "{below:?}");
    assert_eq!(below[0].y, a.bottom());
    assert!(below[1].y > a.bottom());
    // Unconstrained, the same edges leave the nodes in one rank too.
    let mut g = g;
    g.same_rank.clear();
    for e in &mut g.edges {
        e.constraint = false;
    }
    let l = layout(&g, &CONFIG).unwrap();
    assert!(l.nodes.iter().all(|r| r.y == 0), "{:?}", l.nodes);
}

/// LAYOUT-5: a flat edge runs from left to right, so the edges into and out of a node are on
/// its two sides, and one that closes a cycle runs back.
#[test]
fn flat_edges_run_forward() {
    let flat = |edges: &[(usize, usize)]| {
        let g = Graph {
            nodes: vec![node(5, 3); 4],
            edges: edges.iter().map(|&(a, b)| edge(a, b)).collect(),
            same_rank: vec![vec![0, 1, 2, 3]],
            ..Graph::default()
        };
        let l = layout(&g, &CONFIG).unwrap();
        let mut order: Vec<usize> = (0..4).collect();
        order.sort_by_key(|&n| l.nodes[n].x);
        let straight = l
            .edges
            .iter()
            .filter(|r| r.as_ref().unwrap().points.len() == 2)
            .count();
        (order, straight)
    };
    assert_eq!(flat(&[(0, 1), (0, 2)]), (vec![0, 1, 2, 3], 1));
    assert_eq!(flat(&[(1, 0), (0, 2)]), (vec![1, 0, 2, 3], 2));
    assert_eq!(flat(&[(3, 2), (2, 1), (1, 0)]), (vec![3, 2, 1, 0], 3));
    // 1 is not joined to the others, and is not left between them.
    assert_eq!(flat(&[(0, 2), (2, 3)]), (vec![0, 2, 3, 1], 2));
    assert_eq!(flat(&[(0, 1), (1, 2), (2, 0)]), (vec![0, 1, 2, 3], 2));
}

/// LAYOUT-4: the label of a flat edge between neighbors is on its line, and another edge between
/// them goes over its own.
#[test]
fn flat_edge_labels() {
    for direction in [Direction::TopBottom, Direction::LeftRight] {
        let labeled = EdgeSpec {
            label: Some(Size::new(4, 1)),
            ..edge(0, 1)
        };
        let g = Graph {
            direction,
            nodes: vec![node(5, 3), node(5, 3)],
            edges: vec![labeled.clone(), labeled],
            same_rank: vec![vec![0, 1]],
            ..Graph::default()
        };
        let l = layout(&g, &CONFIG).unwrap();
        let [first, second] = [0, 1].map(|e| l.edges[e].as_ref().unwrap());
        assert_eq!(first.points.len(), 2, "{direction:?} {first:?}");
        let (from, to) = (first.points[0], first.points[1]);
        let label = first.label.unwrap();
        assert_eq!((label.w, label.h), (4, 1));
        if direction == Direction::TopBottom {
            assert_eq!((from.y, to.y), (label.y, label.y));
            assert!(
                from.x + 1 < label.x && label.right() + 1 < to.x,
                "{first:?}"
            );
        } else {
            assert_eq!(from.x, to.x);
            assert!(label.x <= from.x && from.x <= label.right(), "{first:?}");
            assert!(
                from.y + 1 < label.y && label.bottom() + 1 < to.y,
                "{first:?}"
            );
        }
        // Up, across through the label, and down.
        assert_eq!(second.points.len(), 4, "{direction:?} {second:?}");
        let (turn, over) = (second.points[1], second.label.unwrap());
        if direction == Direction::TopBottom {
            assert_eq!(turn.y, over.y);
        } else {
            assert_eq!(turn.x, over.x + 1, "{over:?}");
        }
    }
}

/// LAYOUT-8: a flat edge whose label is straight above one end turns to its other end no nearer
/// to the first than that end's arrowhead allows.
#[test]
fn raised_labels_leave_room_for_arrowheads() {
    let spacing = Spacing {
        node_gap: 20,
        edge_gap: 6,
        rank_gap: 20,
        track_gap: 6,
        port_inset: 6,
        turn: 5,
        ..SPACING
    };
    let config = Config {
        vertical: spacing,
        horizontal: spacing,
    };
    let labeled = |leads: [i32; 2]| EdgeSpec {
        label: Some(Size::new(1, 1)),
        leads,
        ..edge(0, 1)
    };
    let cases = [[22, 0], [0, 22], [22, 22]];
    for (leads, crowded) in cases.into_iter().flat_map(|l| [(l, false), (l, true)]) {
        let mut edges = vec![edge(0, 1), labeled(leads)];
        if crowded {
            edges.push(labeled([0, 0]));
        }
        let g = Graph {
            nodes: vec![node(3, 3), node(3, 3)],
            edges,
            same_rank: vec![vec![0, 1]],
            ..Graph::default()
        };
        let l = layout(&g, &config).unwrap();
        let points = &l.edges[1].as_ref().unwrap().points;
        let label = l.edges[1].as_ref().unwrap().label.unwrap();
        assert_eq!(points.len() == 4, !crowded, "{leads:?} {points:?}");
        for (end, lead) in [0, 1].into_iter().zip(leads).filter(|(_, lead)| *lead > 0) {
            let node = l.nodes[end];
            let over = |p: &Point| node.x <= p.x && p.x <= node.right();
            for w in points.windows(2).filter(|w| w[0].y == w[1].y) {
                let near = over(&w[0]) || over(&w[1]);
                assert!(
                    !near || node.y - w[0].y >= lead + 5,
                    "{leads:?} {points:?} {label:?} {node:?}"
                );
            }
        }
    }
}

#[test]
fn empty_graph() {
    let l = layout(&Graph::default(), &CONFIG).unwrap();
    assert_eq!(l, Layout::default());
}

/// Ports stay on their side however many share it: the spread product does not overflow i32
/// past 32768 ports.
#[test]
fn spread_fits_many_ports() {
    for n in [1, 2, 7, 40_000, 1_000_000] {
        let width = n + 2;
        for k in [0, n / 2, n - 1] {
            let off = spread(1, width, k, n);
            let cell = width / 2 + off;
            assert!((1..width - 1).contains(&cell), "{n} {k}: {cell} of {width}");
        }
    }
    // Ports in order, one per cell.
    let cells: Vec<i32> = (0..5).map(|k| spread(1, 7, k, 5)).collect();
    assert_eq!(cells, [-2, -1, 0, 1, 2]);
}

/// LAYOUT-5: edges passing through more than `MAX_DUMMIES` ranks in total fail with an error
/// rather than taking time and memory in their product.
#[test]
fn dummy_budget() {
    // Each edge from 0 to 1 passes 2 * MAX_MIN_LEN - 1 ranks.
    let per_edge = 2 * MAX_MIN_LEN as usize - 1;
    let g = |edges: usize| Graph {
        nodes: vec![node(5, 3), node(5, 3)],
        edges: vec![
            EdgeSpec {
                min_len: MAX_MIN_LEN,
                ..edge(0, 1)
            };
            edges
        ],
        ..Graph::default()
    };
    let over = MAX_DUMMIES / per_edge + 1;
    let err = layout(&g(over), &CONFIG).unwrap_err();
    assert!(err.to_string().contains("ranks in total"), "{err}");
    let l = layout(&g(3), &CONFIG).unwrap();
    assert!(l.edges.iter().all(Option::is_some));
    assert!(
        l.nodes[1].y - l.nodes[0].y > per_edge as i32,
        "{:?}",
        l.nodes
    );
}

/// LAYOUT-4: a group's nodes in different containers form a group per container, and a group
/// with no node in a container leaves it alone.
#[test]
fn groups_per_container() {
    // Cluster 0 holds 0 -> 1, cluster 1 holds 2 -> 3, and 4 -> 5 are outside.
    let g = Graph {
        nodes: vec![
            member(0),
            member(0),
            member(1),
            member(1),
            node(5, 3),
            node(5, 3),
        ],
        clusters: vec![cluster(None, None), cluster(None, None)],
        edges: vec![edge(0, 1), edge(2, 3), edge(4, 5)],
        same_rank: vec![vec![5], vec![1, 0, 3], vec![]],
        end_ranks: vec![(RankEnd::Sink, vec![2]), (RankEnd::Max, vec![])],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    let n = &l.nodes;
    // 0 and 1 share a rank in cluster 0.
    assert_eq!(n[0].y, n[1].y, "{n:?}");
    // 2 is a sink in cluster 1, so 2 -> 3 runs up.
    assert!(n[3].y < n[2].y, "{n:?}");
    // Outside, the singleton group changes nothing.
    assert!(n[4].y < n[5].y, "{n:?}");
}

/// Ranking, notes, and edges to titled clusters cost time per container's own groups, notes,
/// and edges, not all of them once per container.
#[test]
fn many_clusters() {
    let n = 3000;
    let mut c = cluster(None, Some(Direction::LeftRight));
    c.title = Size::new(3, 1);
    let g = Graph {
        nodes: (0..n).map(member).chain([node(5, 3)]).collect(),
        clusters: vec![c; n],
        edges: (0..n)
            .map(|i| EdgeSpec {
                to: Item::Cluster(i),
                ..edge(n, 0)
            })
            .collect(),
        notes: (0..n)
            .map(|i| NoteSpec {
                target: Item::Node(i),
                size: Size::new(4, 1),
                after: i % 2 == 0,
            })
            .collect(),
        same_rank: vec![(0..n).collect()],
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    let inside = |a: Rect, b: Rect| {
        a.x > b.x && a.right() < b.right() && a.y > b.y && a.bottom() < b.bottom()
    };
    let apart = |a: Rect, b: Rect| {
        a.right() < b.x || b.right() < a.x || a.bottom() < b.y || b.bottom() < a.y
    };
    for i in 0..n {
        let (node, note, cluster) = (l.nodes[i], l.notes[i], l.clusters[i]);
        // Each note is placed beside its node, inside the node's cluster.
        assert!(apart(note, node), "{i}: {note:?} {node:?}");
        assert!(inside(note, cluster), "{i}: {note:?} {cluster:?}");
        // The edge to the cluster clears its title.
        let title = l.titles[i].unwrap();
        let end = *l.edges[i].as_ref().unwrap().points.last().unwrap();
        assert!(!title.contains(end), "{i}");
    }
}

/// LAYOUT-12: each lane is positioned from its own elements, so many empty lanes beside a long
/// chain cost time in the elements, not lanes times ranks.
#[test]
fn many_lanes() {
    let lanes = 2000;
    let chain = 2000;
    let mut lane = cluster(None, None);
    lane.lane = true;
    let g = Graph {
        nodes: (0..chain).map(|_| member(lanes - 1)).collect(),
        clusters: vec![lane; lanes],
        edges: (1..chain).map(|i| edge(i - 1, i)).collect(),
        ..Graph::default()
    };
    let l = layout(&g, &CONFIG).unwrap();
    let last = l.clusters[lanes - 1];
    for (i, r) in l.nodes.iter().enumerate() {
        assert!(
            last.x < r.x && r.right() < last.right(),
            "{i}: {r:?} {last:?}"
        );
        assert_eq!(r.x, l.nodes[0].x, "{i}");
    }
    for k in 1..lanes {
        assert_eq!(l.clusters[k].x, l.clusters[k - 1].right(), "{k}");
    }
}
