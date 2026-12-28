//! The knowledge map (change 171): which entries are near in meaning, how they
//! group, and where each one sits in 2D.
//!
//! Modelled on `~/dev/buddypia/an-earlier-project`'s atlas, which projects
//! nothing: near neighbours become springs, Louvain finds the groups, and a
//! force simulation places the points. This one is deterministic and keeps its
//! positions, so the same knowledge stays where it was. Everything here is a
//! pure function; the database read and write are in `knowledge.rs`, the
//! drawing in `ui/knowledge_map.rs`.

use crate::*;
use std::collections::BTreeMap;

/// One group: its name, its members by centrality, and its outline.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MapGroup {
    pub(crate) name: String,
    /// Indices into the map's points, most central first.
    pub(crate) members: Vec<usize>,
    /// Convex hull of the members' positions, counter-clockwise.
    pub(crate) hull: Vec<[f32; 2]>,
    pub(crate) freshness: f64,
}

/// A finished map. Its points are in the order of the entries it was computed
/// from, so it is only ever drawn against that snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct KnowledgeMap {
    pub(crate) entry_ids: Vec<i64>,
    pub(crate) fingerprints: Vec<Option<u64>>,
    pub(crate) points: Vec<[f32; 2]>,
    pub(crate) group_of: Vec<Option<usize>>,
    /// Pairs of point indices, lower first, each once.
    pub(crate) edges: Vec<(usize, usize)>,
    /// The other end of every edge, per point.
    pub(crate) linked: Vec<Vec<usize>>,
    pub(crate) groups: Vec<MapGroup>,
    /// The order entry titles are tried in when labels are placed.
    pub(crate) label_order: Vec<usize>,
    pub(crate) min: [f32; 2],
    pub(crate) max: [f32; 2],
    /// What the layout did, for the tests and the logs.
    pub(crate) placement: MapPlacement,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum MapPlacement {
    #[default]
    Fresh,
    Settled,
    Reused,
}

/// A map, and the positions to save when the layout ran.
#[derive(Debug, Clone)]
pub(crate) struct MapOutcome {
    pub(crate) map: KnowledgeMap,
    pub(crate) save: Option<Vec<SavedPosition>>,
}

/// 64-bit FNV-1a over the vector's bytes: which vector a position was placed by.
pub(crate) fn vector_hash(vector: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for value in vector {
        for byte in value.to_le_bytes() {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    hash
}

/// Dot product in four explicitly unrolled lanes matching 128-bit SIMD
/// registers (`f32x4`), giving identical reduction order across `dot`, `dot4`,
/// and `dot4x4`.
#[inline]
fn dot(left: &[f32], right: &[f32]) -> f32 {
    let len = left.len().min(right.len());
    let mut s0 = 0.0_f32;
    let mut s1 = 0.0_f32;
    let mut s2 = 0.0_f32;
    let mut s3 = 0.0_f32;
    let (left_chunks, left_tail) = left[..len].as_chunks::<4>();
    let (right_chunks, right_tail) = right[..len].as_chunks::<4>();
    for (a, b) in left_chunks.iter().zip(right_chunks) {
        s0 += a[0] * b[0];
        s1 += a[1] * b[1];
        s2 += a[2] * b[2];
        s3 += a[3] * b[3];
    }
    let tail: f32 = left_tail.iter().zip(right_tail).map(|(a, b)| a * b).sum();
    (s0 + s2) + (s1 + s3) + tail
}

/// Four simultaneous dot products against one shared `right` vector, cutting
/// memory reads of `right` by 4x with identical 4-lane reduction to `dot`.
#[inline]
fn dot4(l0: &[f32], l1: &[f32], l2: &[f32], l3: &[f32], right: &[f32]) -> [f32; 4] {
    let mut s0 = [0.0_f32; 4];
    let mut s1 = [0.0_f32; 4];
    let mut s2 = [0.0_f32; 4];
    let mut s3 = [0.0_f32; 4];
    let (r_chunks, r_tail) = right.as_chunks::<4>();
    let (c0, t0) = l0.as_chunks::<4>();
    let (c1, t1) = l1.as_chunks::<4>();
    let (c2, t2) = l2.as_chunks::<4>();
    let (c3, t3) = l3.as_chunks::<4>();
    for (idx, rb) in r_chunks.iter().enumerate() {
        let a0 = c0[idx];
        let a1 = c1[idx];
        let a2 = c2[idx];
        let a3 = c3[idx];
        let r0 = rb[0];
        let r1 = rb[1];
        let r2 = rb[2];
        let r3 = rb[3];
        s0[0] += a0[0] * r0;
        s0[1] += a0[1] * r1;
        s0[2] += a0[2] * r2;
        s0[3] += a0[3] * r3;
        s1[0] += a1[0] * r0;
        s1[1] += a1[1] * r1;
        s1[2] += a1[2] * r2;
        s1[3] += a1[3] * r3;
        s2[0] += a2[0] * r0;
        s2[1] += a2[1] * r1;
        s2[2] += a2[2] * r2;
        s2[3] += a2[3] * r3;
        s3[0] += a3[0] * r0;
        s3[1] += a3[1] * r1;
        s3[2] += a3[2] * r2;
        s3[3] += a3[3] * r3;
    }
    let mut tail = [0.0_f32; 4];
    for idx in 0..r_tail.len() {
        let rv = r_tail[idx];
        tail[0] += t0[idx] * rv;
        tail[1] += t1[idx] * rv;
        tail[2] += t2[idx] * rv;
        tail[3] += t3[idx] * rv;
    }
    [
        (s0[0] + s0[2]) + (s0[1] + s0[3]) + tail[0],
        (s1[0] + s1[2]) + (s1[1] + s1[3]) + tail[1],
        (s2[0] + s2[2]) + (s2[1] + s2[3]) + tail[2],
        (s3[0] + s3[2]) + (s3[1] + s3[3]) + tail[3],
    ]
}

/// 4x4 tiled GEMM micro-kernel computing 16 dot products simultaneously from
/// 4 row vectors and 4 column vectors. Keeps 16 `f32x4` accumulators + 8 input
/// vectors in 24 of Apple Silicon's 32 NEON registers with 2x arithmetic
/// intensity and bit-identical reduction order to `dot`.
#[inline]
#[allow(clippy::too_many_arguments)]
fn dot4x4(
    a0: &[f32],
    a1: &[f32],
    a2: &[f32],
    a3: &[f32],
    b0: &[f32],
    b1: &[f32],
    b2: &[f32],
    b3: &[f32],
) -> [[f32; 4]; 4] {
    let mut acc = [[[0.0_f32; 4]; 4]; 4];
    let (ac0, at0) = a0.as_chunks::<4>();
    let (ac1, at1) = a1.as_chunks::<4>();
    let (ac2, at2) = a2.as_chunks::<4>();
    let (ac3, at3) = a3.as_chunks::<4>();
    let (bc0, bt0) = b0.as_chunks::<4>();
    let (bc1, bt1) = b1.as_chunks::<4>();
    let (bc2, bt2) = b2.as_chunks::<4>();
    let (bc3, bt3) = b3.as_chunks::<4>();
    let chunks = ac0.len();
    for k in 0..chunks {
        let av = [ac0[k], ac1[k], ac2[k], ac3[k]];
        let bv = [bc0[k], bc1[k], bc2[k], bc3[k]];
        for r in 0..4 {
            let a = av[r];
            for c in 0..4 {
                let b = bv[c];
                acc[r][c][0] += a[0] * b[0];
                acc[r][c][1] += a[1] * b[1];
                acc[r][c][2] += a[2] * b[2];
                acc[r][c][3] += a[3] * b[3];
            }
        }
    }
    let mut out = [[0.0_f32; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            let s = acc[r][c];
            out[r][c] = (s[0] + s[2]) + (s[1] + s[3]);
        }
    }
    if !at0.is_empty() {
        let at = [at0, at1, at2, at3];
        let bt = [bt0, bt1, bt2, bt3];
        for r in 0..4 {
            for c in 0..4 {
                let mut t = 0.0_f32;
                for k in 0..at0.len() {
                    t += at[r][k] * bt[c][k];
                }
                out[r][c] += t;
            }
        }
    }
    out
}

/// Contiguous fixed-stride neighbour accumulator with an O(1) worst-similarity
/// rejection threshold, eliminating per-row heap allocations and >99% of sorted
/// insertion probes during pairwise similarity scans.
struct FlatNeighbours {
    count: usize,
    items: Vec<(usize, f32)>,
    lens: Vec<u32>,
    worsts: Vec<f32>,
}

impl FlatNeighbours {
    fn new(rows: usize, count: usize) -> Self {
        Self {
            count,
            items: vec![(usize::MAX, f32::NEG_INFINITY); rows * count],
            lens: vec![0; rows],
            worsts: vec![f32::NEG_INFINITY; rows],
        }
    }

    #[inline(always)]
    fn push(&mut self, row: usize, cand_idx: usize, sim: f32) {
        if sim < self.worsts[row] {
            return;
        }
        self.push_slow(row, cand_idx, sim);
    }

    #[cold]
    #[inline(never)]
    fn push_slow(&mut self, row: usize, cand_idx: usize, sim: f32) {
        let count = self.count;
        let base = row * count;
        let len = self.lens[row] as usize;
        let slice = &mut self.items[base..base + count];
        if len == count {
            let worst = slice[count - 1];
            if sim < worst.1 || (sim == worst.1 && cand_idx >= worst.0) {
                return;
            }
        }
        let mut at = len;
        while at > 0 {
            let prev = slice[at - 1];
            if sim > prev.1 || (sim == prev.1 && cand_idx < prev.0) {
                at -= 1;
            } else {
                break;
            }
        }
        if at >= count {
            return;
        }
        let new_len = (len + 1).min(count);
        for shift in (at + 1..new_len).rev() {
            slice[shift] = slice[shift - 1];
        }
        slice[at] = (cand_idx, sim);
        self.lens[row] = new_len as u32;
        if new_len == count {
            self.worsts[row] = slice[count - 1].1;
        }
    }
}

/// Each entry's nearest others by cosine, most similar first, at most `count`.
/// An entry without a vector has none and is nobody's neighbour.
pub(crate) fn map_neighbours(vectors: &[Option<Vec<f32>>], count: usize) -> Vec<Vec<(usize, f32)>> {
    let n = vectors.len();
    let mut lists: Vec<Vec<(usize, f32)>> = vec![Vec::with_capacity(count + 1); n];
    if count == 0 {
        return lists;
    }
    let mut present: Vec<usize> = Vec::with_capacity(n);
    let mut dims: Option<usize> = None;
    let mut uniform = true;
    for (idx, vec) in vectors.iter().enumerate() {
        if let Some(v) = vec {
            match dims {
                None => dims = Some(v.len()),
                Some(d) if d != v.len() => {
                    uniform = false;
                    break;
                }
                _ => {}
            }
            present.push(idx);
        }
    }
    if !uniform || present.len() < 2 {
        for i in 0..n {
            let Some(left) = &vectors[i] else { continue };
            for j in (i + 1)..n {
                let Some(right) = &vectors[j] else { continue };
                let similarity = dot(left, right);
                keep_nearest(&mut lists[i], (j, similarity), count);
                keep_nearest(&mut lists[j], (i, similarity), count);
            }
        }
        return lists;
    }
    let d = dims.unwrap_or(0);
    let m = present.len();
    let mut flat = Vec::with_capacity(m * d);
    for &idx in &present {
        if let Some(v) = &vectors[idx] {
            flat.extend_from_slice(v);
        }
    }
    let threads = if m >= 192 && d >= 32 {
        std::thread::available_parallelism()
            .map(|p| p.get())
            .unwrap_or(1)
            .min(16)
    } else {
        1
    };

    let run_worker = |tid: usize, stride: usize, flat_ref: &[f32], present_ref: &[usize]| {
        let mut local = FlatNeighbours::new(m, count);
        let full_blocks = m / 4;
        let total_blocks = m.div_ceil(4);
        let mut bi = tid;
        while bi < total_blocks {
            let i = bi * 4;
            if i + 4 <= m {
                let gi = [
                    present_ref[i],
                    present_ref[i + 1],
                    present_ref[i + 2],
                    present_ref[i + 3],
                ];
                let a0 = &flat_ref[i * d..(i + 1) * d];
                let a1 = &flat_ref[(i + 1) * d..(i + 2) * d];
                let a2 = &flat_ref[(i + 2) * d..(i + 3) * d];
                let a3 = &flat_ref[(i + 3) * d..(i + 4) * d];
                let a_rows = [a0, a1, a2, a3];
                for r in 0..3 {
                    for c in (r + 1)..4 {
                        let sim = dot(a_rows[r], a_rows[c]);
                        local.push(i + r, gi[c], sim);
                        local.push(i + c, gi[r], sim);
                    }
                }
                // 4x4 tiled upper-triangle scan
                for bj in (bi + 1)..full_blocks {
                    let j = bj * 4;
                    let gj = [
                        present_ref[j],
                        present_ref[j + 1],
                        present_ref[j + 2],
                        present_ref[j + 3],
                    ];
                    let b0 = &flat_ref[j * d..(j + 1) * d];
                    let b1 = &flat_ref[(j + 1) * d..(j + 2) * d];
                    let b2 = &flat_ref[(j + 2) * d..(j + 3) * d];
                    let b3 = &flat_ref[(j + 3) * d..(j + 4) * d];
                    let sims = dot4x4(a0, a1, a2, a3, b0, b1, b2, b3);
                    for r in 0..4 {
                        let row_sims = sims[r];
                        let gr = gi[r];
                        for c in 0..4 {
                            let sim = row_sims[c];
                            local.push(i + r, gj[c], sim);
                            local.push(j + c, gr, sim);
                        }
                    }
                }
                // Tail columns past the last full 4-block
                for j in (full_blocks * 4).max(i + 4)..m {
                    let gj = present_ref[j];
                    let right = &flat_ref[j * d..(j + 1) * d];
                    let sims = dot4(a0, a1, a2, a3, right);
                    for r in 0..4 {
                        let sim = sims[r];
                        local.push(i + r, gj, sim);
                        local.push(j, gi[r], sim);
                    }
                }
            } else {
                for row in i..m {
                    let gi = present_ref[row];
                    let left = &flat_ref[row * d..(row + 1) * d];
                    for j in (row + 1)..m {
                        let gj = present_ref[j];
                        let right = &flat_ref[j * d..(j + 1) * d];
                        let sim = dot(left, right);
                        local.push(row, gj, sim);
                        local.push(j, gi, sim);
                    }
                }
            }
            bi += stride;
        }
        local
    };

    if threads <= 1 {
        let local = run_worker(0, 1, &flat, &present);
        for (local_idx, &global_idx) in present.iter().enumerate() {
            let len = local.lens[local_idx] as usize;
            let base = local_idx * count;
            lists[global_idx].extend_from_slice(&local.items[base..base + len]);
        }
    } else {
        let flat_ref = flat.as_slice();
        let present_ref = present.as_slice();
        let partials: Vec<FlatNeighbours> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..threads)
                .map(|tid| scope.spawn(move || run_worker(tid, threads, flat_ref, present_ref)))
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        for partial in partials {
            for (local_idx, &global_idx) in present.iter().enumerate() {
                let len = partial.lens[local_idx] as usize;
                let base = local_idx * count;
                let dst = &mut lists[global_idx];
                for &candidate in &partial.items[base..base + len] {
                    keep_nearest(dst, candidate, count);
                }
            }
        }
    }
    lists
}

/// Insert keeping the list sorted by similarity, descending; an equal
/// similarity keeps the earlier index first, so the order is deterministic and
/// independent of insertion order.
#[inline]
fn keep_nearest(list: &mut Vec<(usize, f32)>, candidate: (usize, f32), count: usize) {
    if list.len() == count {
        let worst = list[count - 1];
        if candidate.1 < worst.1 || (candidate.1 == worst.1 && candidate.0 >= worst.0) {
            return;
        }
    }
    let at = list
        .iter()
        .position(|&(idx, similarity)| {
            candidate.1 > similarity || (candidate.1 == similarity && candidate.0 < idx)
        })
        .unwrap_or(list.len());
    list.insert(at, candidate);
    list.truncate(count);
}

/// The lines drawn: an entry's `KNOWLEDGE_MAP_EDGES_PER_ENTRY` nearest that are
/// at least `KNOWLEDGE_MAP_EDGE_MIN_COSINE` alike.
pub(crate) fn map_edges(neighbours: &[Vec<(usize, f32)>]) -> Vec<(usize, usize)> {
    let mut edges: Vec<(usize, usize)> = neighbours
        .iter()
        .enumerate()
        .flat_map(|(i, list)| {
            list.iter()
                .take(KNOWLEDGE_MAP_EDGES_PER_ENTRY)
                .filter(|(_, similarity)| *similarity >= KNOWLEDGE_MAP_EDGE_MIN_COSINE)
                .map(move |(j, _)| (i.min(*j), i.max(*j)))
        })
        .collect();
    edges.sort_unstable();
    edges.dedup();
    edges
}

/// The neighbour graph as symmetric weights `cosine − baseline`, positive only,
/// each row sorted by index.
fn weighted_graph(neighbours: &[Vec<(usize, f32)>]) -> Vec<Vec<(usize, f64)>> {
    let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); neighbours.len()];
    for (i, list) in neighbours.iter().enumerate() {
        for &(j, similarity) in list {
            let weight = f64::from(similarity - KNOWLEDGE_MAP_GROUP_BASELINE);
            if weight <= 0.0 {
                continue;
            }
            rows[i].push((j, weight));
            rows[j].push((i, weight));
        }
    }
    for row in &mut rows {
        row.sort_unstable_by_key(|&(to, _)| to);
        let mut write = 0usize;
        for read in 0..row.len() {
            let (to, weight) = row[read];
            if write > 0 && row[write - 1].0 == to {
                if weight > row[write - 1].1 {
                    row[write - 1].1 = weight;
                }
            } else {
                row[write] = (to, weight);
                write += 1;
            }
        }
        row.truncate(write);
    }
    rows
}

/// Louvain modularity communities: local moves in index order until none
/// improves, then the communities become nodes, until nothing moves. No
/// randomness, and a tie keeps the lower community, so the same graph always
/// gives the same answer.
fn louvain(graph: &[Vec<(usize, f64)>]) -> Vec<usize> {
    let mut of_node: Vec<usize> = (0..graph.len()).collect();
    let mut level: Vec<Vec<(usize, f64)>> = graph.to_vec();
    // Each level merges at least two nodes or stops, so this is bounded by n.
    for _ in 0..graph.len().max(1) {
        let (assignment, moved) = louvain_level(&level);
        let (assignment, count) = renumbered(&assignment);
        for community in &mut of_node {
            *community = assignment[*community];
        }
        if !moved || count == level.len() {
            break;
        }
        level = aggregated(&level, &assignment, count);
    }
    of_node
}

fn louvain_level(graph: &[Vec<(usize, f64)>]) -> (Vec<usize>, bool) {
    let n = graph.len();
    let degree: Vec<f64> = graph
        .iter()
        .map(|row| row.iter().map(|(_, weight)| weight).sum())
        .collect();
    let two_m: f64 = degree.iter().sum();
    let mut community: Vec<usize> = (0..n).collect();
    if two_m <= 0.0 {
        return (community, false);
    }
    let mut total = degree.clone();
    let mut moved_any = false;
    let mut comm_weight = vec![0.0_f64; n];
    let mut touched: Vec<usize> = Vec::new();
    // Each pass either moves a node to a strictly better community or stops;
    // the cap only guards against floating-point cycling.
    for _ in 0..(4 * n).max(16) {
        let mut moved = false;
        for node in 0..n {
            let own = community[node];
            touched.clear();
            for &(other, weight) in &graph[node] {
                if other == node {
                    continue;
                }
                let target = community[other];
                if comm_weight[target] == 0.0 {
                    touched.push(target);
                }
                comm_weight[target] += weight;
            }
            touched.sort_unstable();
            total[own] -= degree[node];
            let deg_over_2m = degree[node] / two_m;
            let own_weight = comm_weight[own];
            let mut best = own;
            let mut best_gain = own_weight - total[own] * deg_over_2m;
            for &candidate in &touched {
                let candidate_gain = comm_weight[candidate] - total[candidate] * deg_over_2m;
                if candidate_gain > best_gain + 1e-12 {
                    best = candidate;
                    best_gain = candidate_gain;
                }
            }
            for &candidate in &touched {
                comm_weight[candidate] = 0.0;
            }
            total[best] += degree[node];
            if best != own {
                community[node] = best;
                moved = true;
                moved_any = true;
            }
        }
        if !moved {
            break;
        }
    }
    (community, moved_any)
}

/// Communities numbered 0.. in order of first appearance.
fn renumbered(assignment: &[usize]) -> (Vec<usize>, usize) {
    let mut map: BTreeMap<usize, usize> = BTreeMap::new();
    let mut next = 0;
    let numbered = assignment
        .iter()
        .map(|community| {
            *map.entry(*community).or_insert_with(|| {
                next += 1;
                next - 1
            })
        })
        .collect();
    (numbered, next)
}

fn aggregated(
    graph: &[Vec<(usize, f64)>],
    assignment: &[usize],
    count: usize,
) -> Vec<Vec<(usize, f64)>> {
    let mut rows: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); count];
    for (node, row) in graph.iter().enumerate() {
        for (other, weight) in row {
            *rows[assignment[node]]
                .entry(assignment[*other])
                .or_insert(0.0) += weight;
        }
    }
    rows.into_iter()
        .map(|row| row.into_iter().collect())
        .collect()
}

/// A group index per entry, or none: communities of at least
/// `KNOWLEDGE_MAP_MIN_GROUP`, numbered largest first (ties: lowest member).
#[cfg(test)]
pub(crate) fn map_groups(neighbours: &[Vec<(usize, f32)>]) -> Vec<Option<usize>> {
    map_groups_from_graph(&weighted_graph(neighbours))
}

fn map_groups_from_graph(graph: &[Vec<(usize, f64)>]) -> Vec<Option<usize>> {
    let communities = louvain(graph);
    let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (node, community) in communities.iter().enumerate() {
        members.entry(*community).or_default().push(node);
    }
    let mut kept: Vec<Vec<usize>> = members
        .into_values()
        .filter(|nodes| nodes.len() >= KNOWLEDGE_MAP_MIN_GROUP)
        .collect();
    kept.sort_by(|left, right| right.len().cmp(&left.len()).then(left[0].cmp(&right[0])));
    let mut group_of = vec![None; graph.len()];
    for (group, nodes) in kept.iter().enumerate() {
        for node in nodes {
            group_of[*node] = Some(group);
        }
    }
    group_of
}

/// Each group's members, most central first: centrality is the summed weight to
/// the other members; a tie goes to the lower entry id.
fn central_members_from_graph(
    group_of: &[Option<usize>],
    graph: &[Vec<(usize, f64)>],
    entry_ids: &[i64],
) -> Vec<Vec<usize>> {
    let count = group_of.iter().flatten().max().map_or(0, |last| last + 1);
    let mut groups: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    for (node, group) in group_of.iter().enumerate() {
        let Some(group) = group else { continue };
        let centrality = graph[node]
            .iter()
            .filter(|(other, _)| group_of[*other] == Some(*group))
            .map(|(_, weight)| weight)
            .sum();
        groups[*group].push((node, centrality));
    }
    groups
        .into_iter()
        .map(|mut members| {
            members.sort_by(|left, right| {
                right
                    .1
                    .total_cmp(&left.1)
                    .then(entry_ids[left.0].cmp(&entry_ids[right.0]))
            });
            members.into_iter().map(|(node, _)| node).collect()
        })
        .collect()
}

/// A group's name: its most central entry's title, shortened.
pub(crate) fn map_group_name(title: &str) -> String {
    let mut characters = title.chars();
    let head: String = characters
        .by_ref()
        .take(KNOWLEDGE_MAP_GROUP_LABEL_CHARS)
        .collect();
    if characters.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// The two leading principal directions of the centred vectors, by power
/// iteration from fixed starts (the second kept orthogonal to the first), each
/// signed so its largest component is positive. Returns each vector's
/// coordinates on them.
pub(crate) fn principal_plane(vectors: &[&[f32]]) -> Vec<[f32; 2]> {
    let n = vectors.len();
    if n == 0 {
        return Vec::new();
    }
    let dimensions = vectors[0].len();
    if dimensions == 0 {
        return vec![[0.0, 0.0]; n];
    }
    let mut mean = vec![0.0_f32; dimensions];
    for vector in vectors {
        for (sum, &value) in mean.iter_mut().zip(vector.iter()) {
            *sum += value;
        }
    }
    let inv_n = 1.0 / n as f32;
    for sum in &mut mean {
        *sum *= inv_n;
    }
    let mut centred = vec![0.0_f32; n * dimensions];
    for (row, vector) in centred.chunks_exact_mut(dimensions).zip(vectors) {
        for ((dst, &v), &m) in row.iter_mut().zip(vector.iter()).zip(&mean) {
            *dst = v - m;
        }
    }
    let mut axes: Vec<Vec<f32>> = Vec::with_capacity(2);
    let mut next = vec![0.0_f32; dimensions];
    for axis in 0..2 {
        let mut direction: Vec<f32> = (0..dimensions)
            .map(|d| ((d * (7 + axis * 6) + 3) % 17) as f32 - 8.0)
            .collect();
        for _ in 0..60 {
            next.fill(0.0);
            let mut row_idx = 0usize;
            while row_idx + 4 <= n {
                let r0 = &centred[row_idx * dimensions..(row_idx + 1) * dimensions];
                let r1 = &centred[(row_idx + 1) * dimensions..(row_idx + 2) * dimensions];
                let r2 = &centred[(row_idx + 2) * dimensions..(row_idx + 3) * dimensions];
                let r3 = &centred[(row_idx + 3) * dimensions..(row_idx + 4) * dimensions];
                let [p0, p1, p2, p3] = dot4(r0, r1, r2, r3, &direction);
                let (next_chunks, next_tail) = next.as_chunks_mut::<4>();
                let (c0, t0) = r0.as_chunks::<4>();
                let (c1, t1) = r1.as_chunks::<4>();
                let (c2, t2) = r2.as_chunks::<4>();
                let (c3, t3) = r3.as_chunks::<4>();
                for (blk, dst) in next_chunks.iter_mut().enumerate() {
                    let a0 = c0[blk];
                    let a1 = c1[blk];
                    let a2 = c2[blk];
                    let a3 = c3[blk];
                    dst[0] += p0 * a0[0] + p1 * a1[0] + p2 * a2[0] + p3 * a3[0];
                    dst[1] += p0 * a0[1] + p1 * a1[1] + p2 * a2[1] + p3 * a3[1];
                    dst[2] += p0 * a0[2] + p1 * a1[2] + p2 * a2[2] + p3 * a3[2];
                    dst[3] += p0 * a0[3] + p1 * a1[3] + p2 * a2[3] + p3 * a3[3];
                }
                for lane in 0..next_tail.len() {
                    next_tail[lane] +=
                        p0 * t0[lane] + p1 * t1[lane] + p2 * t2[lane] + p3 * t3[lane];
                }
                row_idx += 4;
            }
            while row_idx < n {
                let row = &centred[row_idx * dimensions..(row_idx + 1) * dimensions];
                let projection = dot(row, &direction);
                for (sum, &value) in next.iter_mut().zip(row) {
                    *sum += projection * value;
                }
                row_idx += 1;
            }
            for previous in &axes {
                let overlap = dot(&next, previous);
                for (value, &along) in next.iter_mut().zip(previous) {
                    *value -= overlap * along;
                }
            }
            let norm = dot(&next, &next).sqrt();
            if norm <= f32::EPSILON {
                break;
            }
            let inv_norm = 1.0 / norm;
            let mut max_delta = 0.0_f32;
            for (dst, &src) in direction.iter_mut().zip(&next) {
                let updated = src * inv_norm;
                let diff = (updated - *dst).abs();
                if diff > max_delta {
                    max_delta = diff;
                }
                *dst = updated;
            }
            if max_delta <= 1e-6 {
                break;
            }
        }
        let largest = direction
            .iter()
            .copied()
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(1.0);
        if largest < 0.0 {
            direction.iter_mut().for_each(|value| *value = -*value);
        }
        axes.push(direction);
    }
    centred
        .chunks_exact(dimensions)
        .map(|row| [dot(row, &axes[0]), dot(row, &axes[1])])
        .collect()
}

/// A position from an id alone, for jitter: the same entry always gets it.
fn jitter(entry_id: i64, radius: f32) -> [f32; 2] {
    let hash = vector_hash(&[entry_id as f32, (entry_id >> 24) as f32]);
    let angle = (hash % 3_600) as f32 / 3_600.0 * std::f32::consts::TAU;
    [radius * angle.cos(), radius * angle.sin()]
}

/// The force simulation. `start` holds every simulated point's first position;
/// `anchored[i]` holds a placed point's saved position, which it may leave by at
/// most `max_shift`. Others move freely. Units: the ideal spacing is 1.
fn simulate(
    start: Vec<[f32; 2]>,
    graph: &[Vec<(usize, f64)>],
    group_of: &[Option<usize>],
    anchored: &[Option<[f32; 2]>],
    iterations: usize,
    max_shift: f32,
) -> Vec<[f32; 2]> {
    let n = start.len();
    let mut points = start;
    if n < 2 {
        return points;
    }
    const CUTOFF: f32 = 4.0;
    const CUTOFF_SQ: f32 = CUTOFF * CUTOFF;
    const INV_CUTOFF: f32 = 1.0 / CUTOFF;
    const MIN_DIST_SQ: f32 = 0.05 * 0.05;
    const FLAT_GRID_MAX_CELLS: usize = 65_536;
    let groups = group_of.iter().flatten().max().map_or(0, |last| last + 1);
    let extent = (n as f32).sqrt();
    let settling = anchored.iter().any(Option::is_some);
    let first_step = if settling { 0.5 } else { extent * 0.25 };
    let mut forces = vec![[0.0_f32; 2]; n];
    let mut centres = vec![[0.0_f32; 3]; groups];

    // Precompute flat spring edge parameters once outside the iteration loop.
    // `graph` is symmetric (built by `weighted_graph`), so storing each edge
    // with `i < j` lets us apply Newton's 3rd law in half the `sqrt()` calls.
    let inv_baseline = 1.0 / f64::from(1.0 - KNOWLEDGE_MAP_GROUP_BASELINE);
    let mut springs: Vec<(u32, u32, f32, f32)> = Vec::new();
    for (i, row) in graph.iter().enumerate() {
        for &(j, weight) in row {
            if j > i {
                let similarity = (weight * inv_baseline).clamp(0.0, 1.0) as f32;
                let rest = 0.6 + 2.4 * (1.0 - similarity);
                let stiffness = 0.1 + 0.6 * similarity;
                springs.push((i as u32, j as u32, rest, stiffness));
            }
        }
    }

    // Direct-indexed 2D spatial grid with generation stamping (O(1) clear) for
    // bounded layouts, falling back to a FastHasher HashMap if points scatter.
    let mut grid_heads: Vec<usize> = Vec::new();
    let mut grid_gen: Vec<u32> = Vec::new();
    let mut current_gen: u32 = 0;
    let mut active_cells: Vec<usize> = Vec::with_capacity(n);
    let mut fallback_heads: HashMap<(i32, i32), usize, std::hash::BuildHasherDefault<FastHasher>> =
        HashMap::with_hasher(std::hash::BuildHasherDefault::default());
    let mut cell_next = vec![usize::MAX; n];
    let mut cell_coords = vec![(0i32, 0i32); n];

    #[inline(always)]
    fn apply_repulsion_pair(
        i: usize,
        j: usize,
        n: usize,
        points: &[[f32; 2]],
        forces: &mut [[f32; 2]],
    ) {
        let dx_p = points[i][0] - points[j][0];
        let dy_p = points[i][1] - points[j][1];
        let dist_sq = dx_p * dx_p + dy_p * dy_p;
        if dist_sq >= CUTOFF_SQ {
            return;
        }
        if dist_sq >= MIN_DIST_SQ {
            // For d >= 0.05, `d * d.max(0.05) == dist_sq` so no sqrt is needed.
            let factor = 1.0 / dist_sq;
            let fx = dx_p * factor;
            let fy = dy_p * factor;
            forces[i][0] += fx;
            forces[i][1] += fy;
            forces[j][0] -= fx;
            forces[j][1] -= fy;
        } else if dist_sq >= 1e-8 {
            let factor = 1.0 / (dist_sq.sqrt() * 0.05);
            let fx = dx_p * factor;
            let fy = dy_p * factor;
            forces[i][0] += fx;
            forces[i][1] += fy;
            forces[j][0] -= fx;
            forces[j][1] -= fy;
        } else {
            let parted_ij = jitter((i * n + j) as i64, 1.0);
            forces[i][0] += parted_ij[0];
            forces[i][1] += parted_ij[1];
            let parted_ji = jitter((j * n + i) as i64, 1.0);
            forces[j][0] += parted_ji[0];
            forces[j][1] += parted_ji[1];
        }
    }

    for iteration in 0..iterations {
        let step = first_step * (1.0 - iteration as f32 / iterations as f32) + 0.01;
        forces.fill([0.0, 0.0]);
        // Repulsion between points closer than the cutoff, found through a grid.
        let mut min_cx = i32::MAX;
        let mut max_cx = i32::MIN;
        let mut min_cy = i32::MAX;
        let mut max_cy = i32::MIN;
        for (index, point) in points.iter().enumerate() {
            let cx = (point[0] * INV_CUTOFF).floor() as i32;
            let cy = (point[1] * INV_CUTOFF).floor() as i32;
            cell_coords[index] = (cx, cy);
            if cx < min_cx {
                min_cx = cx;
            }
            if cx > max_cx {
                max_cx = cx;
            }
            if cy < min_cy {
                min_cy = cy;
            }
            if cy > max_cy {
                max_cy = cy;
            }
        }
        let span_x = (i64::from(max_cx) - i64::from(min_cx) + 1).max(1);
        let span_y = (i64::from(max_cy) - i64::from(min_cy) + 1).max(1);
        // Add a 1-cell border on each side so (+1, 0), (-1, +1), (0, +1), (+1, +1)
        // neighbor lookups are always in-bounds without per-probe clamping.
        let padded_w = span_x.saturating_add(2);
        let padded_h = span_y.saturating_add(2);
        let total_cells = padded_w.saturating_mul(padded_h);

        if total_cells <= FLAT_GRID_MAX_CELLS as i64 {
            let w = padded_w as usize;
            let cells = total_cells as usize;
            if grid_heads.len() < cells {
                grid_heads.resize(cells, usize::MAX);
                grid_gen.resize(cells, 0);
            }
            current_gen = current_gen.wrapping_add(1);
            if current_gen == 0 {
                grid_gen.fill(0);
                current_gen = 1;
            }
            active_cells.clear();
            for (index, &(cx, cy)) in cell_coords.iter().enumerate() {
                let gx = (i64::from(cx) - i64::from(min_cx) + 1) as usize;
                let gy = (i64::from(cy) - i64::from(min_cy) + 1) as usize;
                let slot = gy * w + gx;
                if grid_gen[slot] != current_gen {
                    grid_gen[slot] = current_gen;
                    grid_heads[slot] = index;
                    cell_next[index] = usize::MAX;
                    active_cells.push(slot);
                } else {
                    cell_next[index] = grid_heads[slot];
                    grid_heads[slot] = index;
                }
            }
            // Visit every active cell once and probe only itself (strictly lower
            // indices via `cell_next`) plus the 4 forward neighbors so each pair
            // is evaluated once (Newton's 3rd law).
            let neighbor_offsets = [1isize, w as isize - 1, w as isize, w as isize + 1];
            for &slot in &active_cells {
                let mut i = grid_heads[slot];
                while i != usize::MAX {
                    // Same-cell pairs: `cell_next[i]` walks strictly earlier points.
                    let mut j = cell_next[i];
                    while j != usize::MAX {
                        apply_repulsion_pair(i, j, n, &points, &mut forces);
                        j = cell_next[j];
                    }
                    i = cell_next[i];
                }
                for offset in neighbor_offsets {
                    let nslot = (slot as isize + offset) as usize;
                    if grid_gen[nslot] != current_gen {
                        continue;
                    }
                    let nhead = grid_heads[nslot];
                    let mut i = grid_heads[slot];
                    while i != usize::MAX {
                        let mut j = nhead;
                        while j != usize::MAX {
                            apply_repulsion_pair(i, j, n, &points, &mut forces);
                            j = cell_next[j];
                        }
                        i = cell_next[i];
                    }
                }
            }
        } else {
            fallback_heads.clear();
            for (index, &coord) in cell_coords.iter().enumerate() {
                let prev = fallback_heads.insert(coord, index).unwrap_or(usize::MAX);
                cell_next[index] = prev;
            }
            for i in 0..n {
                let (cx, cy) = cell_coords[i];
                let mut j = cell_next[i];
                while j != usize::MAX {
                    apply_repulsion_pair(i, j, n, &points, &mut forces);
                    j = cell_next[j];
                }
                for (dx, dy) in [(1i32, 0i32), (-1, 1), (0, 1), (1, 1)] {
                    let (Some(nx), Some(ny)) = (cx.checked_add(dx), cy.checked_add(dy)) else {
                        continue;
                    };
                    let Some(&nhead) = fallback_heads.get(&(nx, ny)) else {
                        continue;
                    };
                    let mut j = nhead;
                    while j != usize::MAX {
                        apply_repulsion_pair(i, j, n, &points, &mut forces);
                        j = cell_next[j];
                    }
                }
            }
        }
        // Springs: alike entries want to be close, the more alike the closer.
        for &(i_u32, j_u32, rest, stiffness) in &springs {
            let i = i_u32 as usize;
            let j = j_u32 as usize;
            let dx = points[j][0] - points[i][0];
            let dy = points[j][1] - points[i][1];
            let distance = (dx * dx + dy * dy).sqrt().max(1e-4);
            let pull_over_dist = (distance - rest) * stiffness / distance;
            let fx = dx * pull_over_dist;
            let fy = dy * pull_over_dist;
            forces[i][0] += fx;
            forces[i][1] += fy;
            forces[j][0] -= fx;
            forces[j][1] -= fy;
        }
        // A pull to the group's centre, and a weak one to the middle so parts
        // that share nothing do not drift apart for ever.
        centres.fill([0.0, 0.0, 0.0]);
        for (i, group) in group_of.iter().enumerate() {
            if let Some(group) = group {
                centres[*group][0] += points[i][0];
                centres[*group][1] += points[i][1];
                centres[*group][2] += 1.0;
            }
        }
        for (i, group) in group_of.iter().enumerate() {
            if let Some(group) = group {
                let centre = centres[*group];
                forces[i][0] += (centre[0] / centre[2] - points[i][0]) * 0.08;
                forces[i][1] += (centre[1] / centre[2] - points[i][1]) * 0.08;
            }
            forces[i][0] -= points[i][0] * 0.01;
            forces[i][1] -= points[i][1] * 0.01;
        }
        for i in 0..n {
            let [fx, fy] = forces[i];
            let magnitude = (fx * fx + fy * fy).sqrt();
            if !magnitude.is_finite() || magnitude <= 0.0 {
                continue;
            }
            let mut length = magnitude.min(step);
            if anchored[i].is_some() {
                length *= 0.1;
            }
            let mut next = [
                points[i][0] + fx / magnitude * length,
                points[i][1] + fy / magnitude * length,
            ];
            if let Some(saved) = anchored[i] {
                let away = [next[0] - saved[0], next[1] - saved[1]];
                let distance = (away[0] * away[0] + away[1] * away[1]).sqrt();
                if distance > max_shift {
                    next = [
                        saved[0] + away[0] / distance * max_shift,
                        saved[1] + away[1] / distance * max_shift,
                    ];
                }
            }
            if next[0].is_finite() && next[1].is_finite() {
                points[i] = next;
            }
        }
    }
    points
}

fn bounds(points: &[[f32; 2]]) -> ([f32; 2], [f32; 2]) {
    if points.is_empty() {
        return ([0.0, 0.0], [0.0, 0.0]);
    }
    let mut min = [f32::MAX, f32::MAX];
    let mut max = [f32::MIN, f32::MIN];
    for point in points {
        for axis in 0..2 {
            min[axis] = min[axis].min(point[axis]);
            max[axis] = max[axis].max(point[axis]);
        }
    }
    (min, max)
}

/// Convex hull by the monotone chain, counter-clockwise; fewer than three
/// distinct points come back as they are.
pub(crate) fn convex_hull(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    sorted.dedup();
    if sorted.len() < 3 {
        return sorted;
    }
    let cross = |o: [f32; 2], a: [f32; 2], b: [f32; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut hull: Vec<[f32; 2]> = Vec::with_capacity(sorted.len() * 2);
    let mut push_pass = |points_iter: &mut dyn Iterator<Item = &[f32; 2]>| {
        let start = hull.len();
        for &point in points_iter {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], point) <= 0.0
            {
                hull.pop();
            }
            hull.push(point);
        }
        hull.pop();
    };
    push_pass(&mut sorted.iter());
    push_pass(&mut sorted.iter().rev());
    hull
}

/// The order titles are tried in: most used first, then the lower id.
pub(crate) fn map_label_order(entries: &[KnowledgeEntry]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by(|left, right| {
        let uses = |index: usize| entries[index].reference_count + entries[index].recurrences;
        uses(*right)
            .cmp(&uses(*left))
            .then(entries[*left].id.cmp(&entries[*right].id))
    });
    order
}

/// The map for `entries`, joined with `vectors` by id. `saved` decides how it is
/// placed (spec Req 5): every entry placed by a matching fingerprint → reused;
/// some → settled around them; none → laid out afresh. `previous`, when it was
/// made from the same ids and vectors, lends its neighbours, groups and points.
pub(crate) fn compute_map(
    entries: &[KnowledgeEntry],
    vectors: &[(i64, Vec<f32>)],
    saved: &[SavedPosition],
    previous: Option<&KnowledgeMap>,
    now: u64,
) -> MapOutcome {
    let by_id: HashMap<i64, &Vec<f32>> = vectors.iter().map(|(id, vector)| (*id, vector)).collect();
    let entry_ids: Vec<i64> = entries.iter().map(|entry| entry.id).collect();
    // A vector holding NaN or infinity (a corrupt blob) counts as no vector: the
    // entry goes on the outer ring rather than to a non-finite point.
    let vectors: Vec<Option<Vec<f32>>> = entries
        .iter()
        .map(|entry| {
            by_id
                .get(&entry.id)
                .filter(|vector| vector.iter().all(|value| value.is_finite()))
                .map(|vector| normalised(vector))
        })
        .collect();
    let fingerprints: Vec<Option<u64>> = entries
        .iter()
        .map(|entry| by_id.get(&entry.id).map(|vector| vector_hash(vector)))
        .collect();
    if let Some(previous) = previous
        .filter(|previous| previous.entry_ids == entry_ids && previous.fingerprints == fingerprints)
    {
        let mut map = previous.clone();
        map.label_order = map_label_order(entries);
        for group in &mut map.groups {
            group.freshness = mean_freshness(entries, &group.members, now);
        }
        map.placement = MapPlacement::Reused;
        return MapOutcome { map, save: None };
    }

    let neighbours = map_neighbours(&vectors, KNOWLEDGE_MAP_NEIGHBOURS);
    let edges = map_edges(&neighbours);
    let graph = weighted_graph(&neighbours);
    let group_of = map_groups_from_graph(&graph);
    let saved_by_id: HashMap<i64, &SavedPosition> = saved
        .iter()
        .map(|position| (position.entry_id, position))
        .collect();
    let placed: Vec<Option<[f32; 2]>> = entries
        .iter()
        .zip(&fingerprints)
        .map(|(entry, fingerprint)| {
            let position = saved_by_id.get(&entry.id)?;
            (Some(position.vector_hash) == *fingerprint).then_some([position.x, position.y])
        })
        .collect();
    let simulated: Vec<usize> = (0..entries.len())
        .filter(|i| vectors[*i].is_some())
        .collect();
    let placed_count = simulated.iter().filter(|i| placed[**i].is_some()).count();
    let placement = if simulated.is_empty() || placed_count == 0 {
        MapPlacement::Fresh
    } else if placed_count == simulated.len() {
        MapPlacement::Reused
    } else {
        MapPlacement::Settled
    };

    let mut points = vec![[0.0_f32, 0.0]; entries.len()];
    match placement {
        MapPlacement::Reused => {
            for i in &simulated {
                points[*i] = placed[*i].unwrap_or_default();
            }
        }
        MapPlacement::Fresh | MapPlacement::Settled => {
            let local: HashMap<usize, usize> = simulated
                .iter()
                .enumerate()
                .map(|(local, global)| (*global, local))
                .collect();
            let local_graph: Vec<Vec<(usize, f64)>> = simulated
                .iter()
                .map(|global| {
                    graph[*global]
                        .iter()
                        .filter_map(|(other, weight)| {
                            local.get(other).map(|other| (*other, *weight))
                        })
                        .collect()
                })
                .collect();
            let local_groups: Vec<Option<usize>> =
                simulated.iter().map(|global| group_of[*global]).collect();
            let (start, anchored, iterations, max_shift) = if placement == MapPlacement::Fresh {
                let refs: Vec<&[f32]> = simulated
                    .iter()
                    .filter_map(|i| vectors[*i].as_deref())
                    .collect();
                let plane = principal_plane(&refs);
                let (min, max) = bounds(&plane);
                let span = (max[0] - min[0]).max(max[1] - min[1]).max(1e-6);
                let scale = (simulated.len() as f32).sqrt() * 1.5 / span;
                let start = plane.iter().map(|[x, y]| [x * scale, y * scale]).collect();
                (
                    start,
                    vec![None; simulated.len()],
                    KNOWLEDGE_MAP_ITERATIONS,
                    0.0,
                )
            } else {
                let anchors: Vec<[f32; 2]> = simulated.iter().filter_map(|i| placed[*i]).collect();
                let (min, max) = bounds(&anchors);
                let extent = (max[0] - min[0]).max(max[1] - min[1]).max(1.0);
                let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
                let start = simulated
                    .iter()
                    .map(|global| {
                        if let Some(position) = placed[*global] {
                            return position;
                        }
                        // A new entry starts at its placed neighbours' weighted centre.
                        let mut sum = [0.0_f32; 3];
                        for (other, similarity) in &neighbours[*global] {
                            if let Some(position) = placed[*other] {
                                let weight = similarity.max(0.0);
                                sum[0] += position[0] * weight;
                                sum[1] += position[1] * weight;
                                sum[2] += weight;
                            }
                        }
                        let id = entries[*global].id;
                        if sum[2] > 0.0 {
                            let offset = jitter(id, 0.3);
                            [sum[0] / sum[2] + offset[0], sum[1] / sum[2] + offset[1]]
                        } else {
                            let offset = jitter(id, extent / 2.0 + 1.0);
                            [centre[0] + offset[0], centre[1] + offset[1]]
                        }
                    })
                    .collect();
                let anchored = simulated.iter().map(|global| placed[*global]).collect();
                (
                    start,
                    anchored,
                    KNOWLEDGE_MAP_SETTLE_ITERATIONS,
                    extent * KNOWLEDGE_MAP_SETTLE_MAX_SHIFT,
                )
            };
            let laid = simulate(
                start,
                &local_graph,
                &local_groups,
                &anchored,
                iterations,
                max_shift,
            );
            for (local, global) in simulated.iter().enumerate() {
                points[*global] = laid[local];
            }
        }
    }

    // Entries without a vector: on a ring outside everything else.
    let lone: Vec<usize> = (0..entries.len())
        .filter(|i| vectors[*i].is_none())
        .collect();
    if !lone.is_empty() {
        let placed_points: Vec<[f32; 2]> = simulated.iter().map(|i| points[*i]).collect();
        let (min, max) = bounds(&placed_points);
        let centre = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
        let radius = ((max[0] - min[0]).hypot(max[1] - min[1]) / 2.0) + 2.0;
        for (k, i) in lone.iter().enumerate() {
            let angle = k as f32 / lone.len() as f32 * std::f32::consts::TAU;
            points[*i] = [
                centre[0] + radius * angle.cos(),
                centre[1] + radius * angle.sin(),
            ];
        }
    }

    let members = central_members_from_graph(&group_of, &graph, &entry_ids);
    let groups = members
        .into_iter()
        .map(|members| {
            let positions: Vec<[f32; 2]> = members.iter().map(|i| points[*i]).collect();
            MapGroup {
                name: map_group_name(&entries[members[0]].title),
                hull: convex_hull(&positions),
                freshness: mean_freshness(entries, &members, now),
                members,
            }
        })
        .collect();
    let mut linked = vec![Vec::new(); entries.len()];
    for (a, b) in &edges {
        linked[*a].push(*b);
        linked[*b].push(*a);
    }
    let (min, max) = bounds(&points);
    let save = (placement != MapPlacement::Reused).then(|| {
        simulated
            .iter()
            // A non-finite point (a stored vector holding NaN) is not saved:
            // the column is NOT NULL, and one bad row would fail every save.
            .filter(|i| points[**i].iter().all(|value| value.is_finite()))
            .filter_map(|i| {
                Some(SavedPosition {
                    entry_id: entries[*i].id,
                    x: points[*i][0],
                    y: points[*i][1],
                    vector_hash: fingerprints[*i]?,
                })
            })
            .collect()
    });
    MapOutcome {
        map: KnowledgeMap {
            entry_ids,
            fingerprints,
            points,
            group_of,
            edges,
            linked,
            groups,
            label_order: map_label_order(entries),
            min,
            max,
            placement,
        },
        save,
    }
}

fn mean_freshness(entries: &[KnowledgeEntry], members: &[usize], now: u64) -> f64 {
    if members.is_empty() {
        return 0.0;
    }
    members
        .iter()
        .map(|index| entries[*index].freshness(now))
        .sum::<f64>()
        / members.len() as f64
}
