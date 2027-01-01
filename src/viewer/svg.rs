//! Pure-Rust bounded SVG DOM parser (`roxmltree`) & vector painter.

use crate::*;

const MAX_SVG_ELEMENTS: usize = 10_000;
const MAX_SVG_PATH_SEGMENTS: usize = 50_000;
const MAX_SVG_DEPTH: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub(crate) struct SvgTransform {
    pub(crate) a: f32,
    pub(crate) b: f32,
    pub(crate) c: f32,
    pub(crate) d: f32,
    pub(crate) e: f32,
    pub(crate) f: f32,
}

impl Default for SvgTransform {
    fn default() -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: 0.0,
            f: 0.0,
        }
    }
}

impl SvgTransform {
    fn is_finite(self) -> bool {
        self.a.is_finite()
            && self.b.is_finite()
            && self.c.is_finite()
            && self.d.is_finite()
            && self.e.is_finite()
            && self.f.is_finite()
    }

    fn mul(self, rhs: Self) -> Self {
        let a = f64::from(self.a) * f64::from(rhs.a) + f64::from(self.c) * f64::from(rhs.b);
        let b = f64::from(self.b) * f64::from(rhs.a) + f64::from(self.d) * f64::from(rhs.b);
        let c = f64::from(self.a) * f64::from(rhs.c) + f64::from(self.c) * f64::from(rhs.d);
        let d = f64::from(self.b) * f64::from(rhs.c) + f64::from(self.d) * f64::from(rhs.d);
        let e = f64::from(self.a) * f64::from(rhs.e)
            + f64::from(self.c) * f64::from(rhs.f)
            + f64::from(self.e);
        let f = f64::from(self.b) * f64::from(rhs.e)
            + f64::from(self.d) * f64::from(rhs.f)
            + f64::from(self.f);
        let out = Self {
            a: a as f32,
            b: b as f32,
            c: c as f32,
            d: d as f32,
            e: e as f32,
            f: f as f32,
        };
        if out.is_finite() {
            out
        } else {
            self
        }
    }

    fn apply(self, pt: [f32; 2]) -> Option<[f32; 2]> {
        let x = (f64::from(self.a) * f64::from(pt[0])
            + f64::from(self.c) * f64::from(pt[1])
            + f64::from(self.e)) as f32;
        let y = (f64::from(self.b) * f64::from(pt[0])
            + f64::from(self.d) * f64::from(pt[1])
            + f64::from(self.f)) as f32;
        (x.is_finite() && y.is_finite()).then_some([x, y])
    }

    fn approx_scale(self) -> f32 {
        let sx =
            (f64::from(self.a) * f64::from(self.a) + f64::from(self.b) * f64::from(self.b)).sqrt();
        let sy =
            (f64::from(self.c) * f64::from(self.c) + f64::from(self.d) * f64::from(self.d)).sqrt();
        let avg = (sx + sy) * 0.5;
        if avg.is_finite() {
            (avg as f32).clamp(0.01, 1e6)
        } else {
            1.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(dead_code)]
pub(crate) struct SvgPaint {
    pub(crate) fill: Option<[u8; 4]>,
    pub(crate) stroke: Option<[u8; 4]>,
    pub(crate) stroke_width: f32,
    pub(crate) opacity: f32,
}

impl Default for SvgPaint {
    fn default() -> Self {
        Self {
            fill: Some([0, 0, 0, 255]),
            stroke: None,
            stroke_width: 1.0,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct InheritedPaint {
    fill: Option<[u8; 4]>,
    stroke: Option<[u8; 4]>,
    stroke_width: f32,
    opacity: f32,
    fill_opacity: f32,
    stroke_opacity: f32,
}

impl Default for InheritedPaint {
    fn default() -> Self {
        Self {
            fill: Some([0, 0, 0, 255]),
            stroke: None,
            stroke_width: 1.0,
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
        }
    }
}

impl InheritedPaint {
    fn to_svg_paint(self) -> SvgPaint {
        let scale_alpha = |c: [u8; 4], extra: f32| -> [u8; 4] {
            let a = (f32::from(c[3]) * self.opacity.clamp(0.0, 1.0) * extra.clamp(0.0, 1.0))
                .round()
                .clamp(0.0, 255.0) as u8;
            [c[0], c[1], c[2], a]
        };
        SvgPaint {
            fill: self.fill.map(|c| scale_alpha(c, self.fill_opacity)),
            stroke: self.stroke.map(|c| scale_alpha(c, self.stroke_opacity)),
            stroke_width: self.stroke_width.max(0.0),
            opacity: self.opacity.clamp(0.0, 1.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct SvgSubpath {
    pub(crate) points: Vec<[f32; 2]>,
    pub(crate) closed: bool,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) enum SvgShape {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        ry: f32,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Polyline {
        points: Vec<[f32; 2]>,
        closed: bool,
    },
    Path {
        subpaths: Vec<SvgSubpath>,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct SvgDrawItem {
    pub(crate) shape: SvgShape,
    pub(crate) paint: SvgPaint,
    pub(crate) transform: SvgTransform,
}

#[derive(Debug, Clone, PartialEq)]
struct SvgFillMesh {
    points: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(dead_code)]
pub(crate) struct SvgDocument {
    pub(crate) view_box: [f32; 4],
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) items: Vec<SvgDrawItem>,
    pub(crate) unsupported_features: bool,
    pub(crate) parse_error: Option<String>,
    precomputed_fills: Vec<Vec<SvgFillMesh>>,
}

impl Eq for SvgDocument {}

fn parse_length(raw: &str) -> Option<f32> {
    let s = raw.trim();
    if s.is_empty() || s.ends_with('%') {
        return None;
    }
    let (num_str, factor) = if let Some(v) = s.strip_suffix("px") {
        (v, 1.0)
    } else if let Some(v) = s.strip_suffix("pt") {
        (v, 96.0 / 72.0)
    } else if let Some(v) = s.strip_suffix("pc") {
        (v, 16.0)
    } else if let Some(v) = s.strip_suffix("in") {
        (v, 96.0)
    } else if let Some(v) = s.strip_suffix("cm") {
        (v, 96.0 / 2.54)
    } else if let Some(v) = s.strip_suffix("mm") {
        (v, 96.0 / 25.4)
    } else {
        (s, 1.0)
    };
    let val = num_str.trim().parse::<f32>().ok()?;
    let scaled = val * factor;
    (val.is_finite() && scaled.is_finite()).then_some(scaled)
}

fn parse_view_box(raw: &str) -> Option<[f32; 4]> {
    let nums: Vec<f32> = raw
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    if nums.len() == 4 && nums.iter().all(|v| v.is_finite()) && nums[2] > 0.0 && nums[3] > 0.0 {
        Some([nums[0], nums[1], nums[2], nums[3]])
    } else {
        None
    }
}

fn parse_color_component(part: &str, is_alpha: bool) -> Option<u8> {
    let s = part.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok()?.clamp(0.0, 100.0) / 100.0;
        return Some((v * 255.0).round() as u8);
    }
    let v = s.parse::<f32>().ok()?;
    if is_alpha {
        let scaled = if v <= 1.0 { v * 255.0 } else { v };
        Some(scaled.round().clamp(0.0, 255.0) as u8)
    } else {
        Some(v.round().clamp(0.0, 255.0) as u8)
    }
}

fn named_svg_color(name: &str) -> Option<[u8; 4]> {
    let rgb = match name {
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "lime" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "cyan" | "aqua" => [0, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255],
        "silver" => [192, 192, 192],
        "gray" | "grey" => [128, 128, 128],
        "darkgray" | "darkgrey" => [169, 169, 169],
        "lightgray" | "lightgrey" => [211, 211, 211],
        "dimgray" | "dimgrey" => [105, 105, 105],
        "maroon" => [128, 0, 0],
        "olive" => [128, 128, 0],
        "purple" => [128, 0, 128],
        "teal" => [0, 128, 128],
        "navy" => [0, 0, 128],
        "orange" => [255, 165, 0],
        "orangered" => [255, 69, 0],
        "coral" => [255, 127, 80],
        "tomato" => [255, 99, 71],
        "gold" => [255, 215, 0],
        "pink" => [255, 192, 203],
        "hotpink" => [255, 105, 180],
        "crimson" => [220, 20, 60],
        "indigo" => [75, 0, 130],
        "violet" => [238, 130, 238],
        "brown" => [165, 42, 42],
        "tan" => [210, 180, 140],
        "beige" => [245, 245, 220],
        "ivory" => [255, 255, 240],
        "khaki" => [240, 230, 140],
        "salmon" => [250, 128, 114],
        "skyblue" => [135, 206, 235],
        "steelblue" => [70, 130, 180],
        "royalblue" => [65, 105, 225],
        "dodgerblue" => [30, 144, 255],
        "deepskyblue" => [0, 191, 255],
        "limegreen" => [50, 205, 50],
        "forestgreen" => [34, 139, 34],
        "seagreen" => [46, 139, 87],
        "darkgreen" => [0, 100, 0],
        "darkblue" => [0, 0, 139],
        "darkred" => [139, 0, 0],
        "slategray" | "slategrey" => [112, 128, 144],
        "rebeccapurple" => [102, 51, 153],
        "currentcolor" => [0, 0, 0],
        _ => return None,
    };
    Some([rgb[0], rgb[1], rgb[2], 255])
}

fn parse_paint_value(
    raw: &str,
    gradients: &HashMap<String, [u8; 4]>,
    unsupported_features: &mut bool,
) -> Option<Option<[u8; 4]>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "none" || lower == "transparent" {
        return Some(None);
    }
    if lower == "inherit" {
        return None;
    }
    if let Some(rest) = trimmed
        .strip_prefix("url(")
        .and_then(|s| s.strip_suffix(')'))
    {
        *unsupported_features = true;
        let id = rest
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .trim_start_matches('#');
        return Some(gradients.get(id).copied().or(Some([128, 128, 128, 255])));
    }
    if let Some(hex) = lower.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let nibble = |b: u8| -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                _ => None,
            }
        };
        let byte2 = |hi: u8, lo: u8| -> Option<u8> { Some((nibble(hi)? << 4) | nibble(lo)?) };
        let rgba = match bytes.len() {
            3 => [
                nibble(bytes[0])? * 17,
                nibble(bytes[1])? * 17,
                nibble(bytes[2])? * 17,
                255,
            ],
            4 => [
                nibble(bytes[0])? * 17,
                nibble(bytes[1])? * 17,
                nibble(bytes[2])? * 17,
                nibble(bytes[3])? * 17,
            ],
            6 => [
                byte2(bytes[0], bytes[1])?,
                byte2(bytes[2], bytes[3])?,
                byte2(bytes[4], bytes[5])?,
                255,
            ],
            8 => [
                byte2(bytes[0], bytes[1])?,
                byte2(bytes[2], bytes[3])?,
                byte2(bytes[4], bytes[5])?,
                byte2(bytes[6], bytes[7])?,
            ],
            _ => return None,
        };
        return Some(Some(rgba));
    }
    if let Some(inner) = lower.strip_prefix("rgb(").and_then(|s| s.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 3 {
            let r = parse_color_component(parts[0], false)?;
            let g = parse_color_component(parts[1], false)?;
            let b = parse_color_component(parts[2], false)?;
            return Some(Some([r, g, b, 255]));
        }
    }
    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').collect();
        if parts.len() == 4 {
            let r = parse_color_component(parts[0], false)?;
            let g = parse_color_component(parts[1], false)?;
            let b = parse_color_component(parts[2], false)?;
            let a = parse_color_component(parts[3], true)?;
            return Some(Some([r, g, b, a]));
        }
    }
    named_svg_color(&lower).map(Some)
}

fn parse_transform_list(raw: &str) -> SvgTransform {
    let mut acc = SvgTransform::default();
    let mut rest = raw.trim();
    while !rest.is_empty() {
        let Some(open) = rest.find('(') else {
            break;
        };
        let fn_name = rest[..open].trim().trim_start_matches(',').trim();
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find(')') else {
            break;
        };
        let args_str = &after_open[..close];
        rest = after_open[close + 1..].trim();

        let args: Vec<f32> = args_str
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .collect();

        let step = match fn_name {
            "translate" if !args.is_empty() => SvgTransform {
                e: args[0],
                f: args.get(1).copied().unwrap_or(0.0),
                ..SvgTransform::default()
            },
            "scale" if !args.is_empty() => {
                let sx = args[0];
                let sy = args.get(1).copied().unwrap_or(sx);
                SvgTransform {
                    a: sx,
                    d: sy,
                    ..SvgTransform::default()
                }
            }
            "rotate" if !args.is_empty() => {
                let rad = args[0].to_radians();
                let (sin, cos) = rad.sin_cos();
                let rot = SvgTransform {
                    a: cos,
                    b: sin,
                    c: -sin,
                    d: cos,
                    e: 0.0,
                    f: 0.0,
                };
                if args.len() >= 3 {
                    let cx = args[1];
                    let cy = args[2];
                    let to = SvgTransform {
                        e: cx,
                        f: cy,
                        ..SvgTransform::default()
                    };
                    let back = SvgTransform {
                        e: -cx,
                        f: -cy,
                        ..SvgTransform::default()
                    };
                    to.mul(rot).mul(back)
                } else {
                    rot
                }
            }
            "skewX" if !args.is_empty() => SvgTransform {
                c: args[0].to_radians().tan(),
                ..SvgTransform::default()
            },
            "skewY" if !args.is_empty() => SvgTransform {
                b: args[0].to_radians().tan(),
                ..SvgTransform::default()
            },
            "matrix" if args.len() >= 6 => SvgTransform {
                a: args[0],
                b: args[1],
                c: args[2],
                d: args[3],
                e: args[4],
                f: args[5],
            },
            _ => SvgTransform::default(),
        };
        acc = acc.mul(step);
    }
    acc
}

fn parse_points_list(raw: &str) -> Vec<[f32; 2]> {
    let nums: Vec<f32> = raw
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    nums.as_chunks::<2>()
        .0
        .iter()
        .filter(|pair| pair[0].is_finite() && pair[1].is_finite())
        .copied()
        .collect()
}

struct PathScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathScanner<'a> {
    fn new(d: &'a str) -> Self {
        Self {
            bytes: d.as_bytes(),
            pos: 0,
        }
    }

    fn skip_sep(&mut self) {
        while self.pos < self.bytes.len()
            && (self.bytes[self.pos].is_ascii_whitespace() || self.bytes[self.pos] == b',')
        {
            self.pos += 1;
        }
    }

    fn next_cmd(&mut self) -> Option<u8> {
        self.skip_sep();
        let b = *self.bytes.get(self.pos)?;
        if b.is_ascii_alphabetic() {
            self.pos += 1;
            Some(b)
        } else {
            None
        }
    }

    fn peek_is_number(&mut self) -> bool {
        self.skip_sep();
        matches!(
            self.bytes.get(self.pos),
            Some(b'0'..=b'9' | b'+' | b'-' | b'.')
        )
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_sep();
        match self.bytes.get(self.pos) {
            Some(b'0') => {
                self.pos += 1;
                Some(false)
            }
            Some(b'1') => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn next_num(&mut self) -> Option<f32> {
        self.skip_sep();
        let start = self.pos;
        if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
            saw_digit = true;
        }
        if self.bytes.get(self.pos) == Some(&b'.') {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
                saw_digit = true;
            }
        }
        if !saw_digit {
            self.pos = start;
            return None;
        }
        if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
            let exp_start = self.pos;
            self.pos += 1;
            if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut exp_digits = false;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
                exp_digits = true;
            }
            if !exp_digits {
                self.pos = exp_start;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        let val = s.parse::<f32>().ok()?;
        val.is_finite().then_some(val)
    }
}

fn finite_pt(x: f64, y: f64) -> Option<[f32; 2]> {
    let fx = x as f32;
    let fy = y as f32;
    (fx.is_finite() && fy.is_finite()).then_some([fx, fy])
}

fn flatten_quad(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    out: &mut Vec<[f32; 2]>,
    segs: &mut usize,
) {
    const STEPS: usize = 8;
    for i in 1..=STEPS {
        if *segs >= MAX_SVG_PATH_SEGMENTS {
            return;
        }
        let t = i as f64 / STEPS as f64;
        let u = 1.0 - t;
        let x =
            u * u * f64::from(p0[0]) + 2.0 * u * t * f64::from(p1[0]) + t * t * f64::from(p2[0]);
        let y =
            u * u * f64::from(p0[1]) + 2.0 * u * t * f64::from(p1[1]) + t * t * f64::from(p2[1]);
        if let Some(pt) = finite_pt(x, y) {
            out.push(pt);
            *segs += 1;
        }
    }
}

fn flatten_cubic(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    out: &mut Vec<[f32; 2]>,
    segs: &mut usize,
) {
    const STEPS: usize = 12;
    for i in 1..=STEPS {
        if *segs >= MAX_SVG_PATH_SEGMENTS {
            return;
        }
        let t = i as f64 / STEPS as f64;
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let x = u2 * u * f64::from(p0[0])
            + 3.0 * u2 * t * f64::from(p1[0])
            + 3.0 * u * t2 * f64::from(p2[0])
            + t2 * t * f64::from(p3[0]);
        let y = u2 * u * f64::from(p0[1])
            + 3.0 * u2 * t * f64::from(p1[1])
            + 3.0 * u * t2 * f64::from(p2[1])
            + t2 * t * f64::from(p3[1]);
        if let Some(pt) = finite_pt(x, y) {
            out.push(pt);
            *segs += 1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn flatten_arc(
    p0: [f32; 2],
    rx_in: f32,
    ry_in: f32,
    x_axis_rot_deg: f32,
    large_arc: bool,
    sweep: bool,
    p1: [f32; 2],
    out: &mut Vec<[f32; 2]>,
    segs: &mut usize,
) {
    let p0x = f64::from(p0[0]);
    let p0y = f64::from(p0[1]);
    let p1x = f64::from(p1[0]);
    let p1y = f64::from(p1[1]);
    if !(p0x.is_finite()
        && p0y.is_finite()
        && p1x.is_finite()
        && p1y.is_finite()
        && rx_in.is_finite()
        && ry_in.is_finite()
        && x_axis_rot_deg.is_finite())
    {
        return;
    }
    if (p0x - p1x).abs() < 1e-6 && (p0y - p1y).abs() < 1e-6 {
        return;
    }
    let mut rx = f64::from(rx_in).abs();
    let mut ry = f64::from(ry_in).abs();
    if rx < 1e-6 || ry < 1e-6 {
        if *segs < MAX_SVG_PATH_SEGMENTS {
            out.push(p1);
            *segs += 1;
        }
        return;
    }
    let phi = f64::from(x_axis_rot_deg).to_radians();
    let (sin_p, cos_p) = phi.sin_cos();
    let dx2 = (p0x - p1x) * 0.5;
    let dy2 = (p0y - p1y) * 0.5;
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;

    let mut rx_sq = rx * rx;
    let mut ry_sq = ry * ry;
    let x1p_sq = x1p * x1p;
    let y1p_sq = y1p * y1p;
    if !(rx_sq.is_finite() && ry_sq.is_finite() && x1p_sq.is_finite() && y1p_sq.is_finite()) {
        if *segs < MAX_SVG_PATH_SEGMENTS {
            out.push(p1);
            *segs += 1;
        }
        return;
    }
    let lambda = x1p_sq / rx_sq + y1p_sq / ry_sq;
    if !lambda.is_finite() {
        if *segs < MAX_SVG_PATH_SEGMENTS {
            out.push(p1);
            *segs += 1;
        }
        return;
    }
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx_sq = rx * rx;
        ry_sq = ry * ry;
    }

    let term_a = rx_sq * ry_sq;
    let term_b = rx_sq * y1p_sq;
    let term_c = ry_sq * x1p_sq;
    let num = (term_a - term_b - term_c).max(0.0);
    let den = (term_b + term_c).max(1e-12);
    let ratio = num / den;
    if !ratio.is_finite() {
        if *segs < MAX_SVG_PATH_SEGMENTS {
            out.push(p1);
            *segs += 1;
        }
        return;
    }
    let factor = ratio.sqrt() * if large_arc == sweep { -1.0 } else { 1.0 };
    let cxp = factor * (rx * y1p) / ry;
    let cyp = factor * -(ry * x1p) / rx;

    let cx = cos_p * cxp - sin_p * cyp + (p0x + p1x) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (p0y + p1y) * 0.5;
    if !(cx.is_finite() && cy.is_finite()) {
        if *segs < MAX_SVG_PATH_SEGMENTS {
            out.push(p1);
            *segs += 1;
        }
        return;
    }

    let angle = |ux: f64, uy: f64, vx: f64, vy: f64| -> f64 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy))
            .sqrt()
            .max(1e-12);
        let sign = if ux * vy - uy * vx < 0.0 { -1.0 } else { 1.0 };
        sign * (dot / len).clamp(-1.0, 1.0).acos()
    };

    let theta1 = angle(1.0, 0.0, (x1p - cxp) / rx, (y1p - cyp) / ry);
    let mut dtheta = angle(
        (x1p - cxp) / rx,
        (y1p - cyp) / ry,
        (-x1p - cxp) / rx,
        (-y1p - cyp) / ry,
    );
    if !sweep && dtheta > 0.0 {
        dtheta -= std::f64::consts::TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += std::f64::consts::TAU;
    }
    if !(theta1.is_finite() && dtheta.is_finite()) {
        if *segs < MAX_SVG_PATH_SEGMENTS {
            out.push(p1);
            *segs += 1;
        }
        return;
    }

    let steps = ((dtheta.abs() / std::f64::consts::FRAC_PI_8).ceil() as usize).clamp(2, 24);
    for i in 1..=steps {
        if *segs >= MAX_SVG_PATH_SEGMENTS {
            return;
        }
        let t = theta1 + dtheta * (i as f64 / steps as f64);
        let (st, ct) = t.sin_cos();
        let ex = rx * ct;
        let ey = ry * st;
        let x = cos_p * ex - sin_p * ey + cx;
        let y = sin_p * ex + cos_p * ey + cy;
        if let Some(pt) = finite_pt(x, y) {
            out.push(pt);
            *segs += 1;
        }
    }
}

fn parse_svg_path_data(d: &str, segs_budget: &mut usize) -> Vec<SvgSubpath> {
    let mut scanner = PathScanner::new(d);
    let mut subpaths: Vec<SvgSubpath> = Vec::new();
    let mut current: Option<SvgSubpath> = None;
    let mut cur = [0.0f32, 0.0f32];
    let mut start = [0.0f32, 0.0f32];
    let mut last_cubic_ctrl: Option<[f32; 2]> = None;
    let mut last_quad_ctrl: Option<[f32; 2]> = None;
    let mut prev_cmd = b' ';

    let flush = |current: &mut Option<SvgSubpath>, subpaths: &mut Vec<SvgSubpath>| {
        if let Some(sp) = current.take() {
            if !sp.points.is_empty() {
                subpaths.push(sp);
            }
        }
    };

    while let Some(mut cmd) = scanner.next_cmd() {
        if *segs_budget >= MAX_SVG_PATH_SEGMENTS {
            break;
        }
        loop {
            if *segs_budget >= MAX_SVG_PATH_SEGMENTS {
                break;
            }
            match cmd {
                b'M' | b'm' => {
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    flush(&mut current, &mut subpaths);
                    let pt = if cmd == b'm' {
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        p
                    } else {
                        [x, y]
                    };
                    cur = pt;
                    start = pt;
                    current = Some(SvgSubpath {
                        points: vec![pt],
                        closed: false,
                    });
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                    prev_cmd = cmd;
                    // Subsequent pairs after M/m are treated as implicit L/l.
                    cmd = if cmd == b'm' { b'l' } else { b'L' };
                    if !scanner.peek_is_number() {
                        break;
                    }
                    continue;
                }
                b'L' | b'l' => {
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    let pt = if cmd == b'l' {
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        p
                    } else {
                        [x, y]
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    sp.points.push(pt);
                    *segs_budget += 1;
                    cur = pt;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'H' | b'h' => {
                    let Some(x) = scanner.next_num() else { break };
                    let pt = if cmd == b'h' {
                        let Some(p) =
                            finite_pt(f64::from(cur[0]) + f64::from(x), f64::from(cur[1]))
                        else {
                            break;
                        };
                        p
                    } else {
                        [x, cur[1]]
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    sp.points.push(pt);
                    *segs_budget += 1;
                    cur = pt;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'V' | b'v' => {
                    let Some(y) = scanner.next_num() else { break };
                    let pt = if cmd == b'v' {
                        let Some(p) =
                            finite_pt(f64::from(cur[0]), f64::from(cur[1]) + f64::from(y))
                        else {
                            break;
                        };
                        p
                    } else {
                        [cur[0], y]
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    sp.points.push(pt);
                    *segs_budget += 1;
                    cur = pt;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'C' | b'c' => {
                    let Some(x1) = scanner.next_num() else { break };
                    let Some(y1) = scanner.next_num() else { break };
                    let Some(x2) = scanner.next_num() else { break };
                    let Some(y2) = scanner.next_num() else { break };
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    let (c1, c2, p) = if cmd == b'c' {
                        let Some(c1) = finite_pt(
                            f64::from(cur[0]) + f64::from(x1),
                            f64::from(cur[1]) + f64::from(y1),
                        ) else {
                            break;
                        };
                        let Some(c2) = finite_pt(
                            f64::from(cur[0]) + f64::from(x2),
                            f64::from(cur[1]) + f64::from(y2),
                        ) else {
                            break;
                        };
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        (c1, c2, p)
                    } else {
                        ([x1, y1], [x2, y2], [x, y])
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    flatten_cubic(cur, c1, c2, p, &mut sp.points, segs_budget);
                    cur = p;
                    last_cubic_ctrl = Some(c2);
                    last_quad_ctrl = None;
                }
                b'S' | b's' => {
                    let Some(x2) = scanner.next_num() else { break };
                    let Some(y2) = scanner.next_num() else { break };
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    let c1 = match last_cubic_ctrl {
                        Some(prev) if matches!(prev_cmd, b'C' | b'c' | b'S' | b's') => finite_pt(
                            2.0 * f64::from(cur[0]) - f64::from(prev[0]),
                            2.0 * f64::from(cur[1]) - f64::from(prev[1]),
                        )
                        .unwrap_or(cur),
                        _ => cur,
                    };
                    let (c2, p) = if cmd == b's' {
                        let Some(c2) = finite_pt(
                            f64::from(cur[0]) + f64::from(x2),
                            f64::from(cur[1]) + f64::from(y2),
                        ) else {
                            break;
                        };
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        (c2, p)
                    } else {
                        ([x2, y2], [x, y])
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    flatten_cubic(cur, c1, c2, p, &mut sp.points, segs_budget);
                    cur = p;
                    last_cubic_ctrl = Some(c2);
                    last_quad_ctrl = None;
                }
                b'Q' | b'q' => {
                    let Some(x1) = scanner.next_num() else { break };
                    let Some(y1) = scanner.next_num() else { break };
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    let (c1, p) = if cmd == b'q' {
                        let Some(c1) = finite_pt(
                            f64::from(cur[0]) + f64::from(x1),
                            f64::from(cur[1]) + f64::from(y1),
                        ) else {
                            break;
                        };
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        (c1, p)
                    } else {
                        ([x1, y1], [x, y])
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    flatten_quad(cur, c1, p, &mut sp.points, segs_budget);
                    cur = p;
                    last_quad_ctrl = Some(c1);
                    last_cubic_ctrl = None;
                }
                b'T' | b't' => {
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    let c1 = match last_quad_ctrl {
                        Some(prev) if matches!(prev_cmd, b'Q' | b'q' | b'T' | b't') => finite_pt(
                            2.0 * f64::from(cur[0]) - f64::from(prev[0]),
                            2.0 * f64::from(cur[1]) - f64::from(prev[1]),
                        )
                        .unwrap_or(cur),
                        _ => cur,
                    };
                    let p = if cmd == b't' {
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        p
                    } else {
                        [x, y]
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    flatten_quad(cur, c1, p, &mut sp.points, segs_budget);
                    cur = p;
                    last_quad_ctrl = Some(c1);
                    last_cubic_ctrl = None;
                }
                b'A' | b'a' => {
                    let Some(rx) = scanner.next_num() else { break };
                    let Some(ry) = scanner.next_num() else { break };
                    let Some(rot) = scanner.next_num() else { break };
                    let Some(large_arc) = scanner.next_flag() else {
                        break;
                    };
                    let Some(sweep) = scanner.next_flag() else {
                        break;
                    };
                    let Some(x) = scanner.next_num() else { break };
                    let Some(y) = scanner.next_num() else { break };
                    let p = if cmd == b'a' {
                        let Some(p) = finite_pt(
                            f64::from(cur[0]) + f64::from(x),
                            f64::from(cur[1]) + f64::from(y),
                        ) else {
                            break;
                        };
                        p
                    } else {
                        [x, y]
                    };
                    let sp = current.get_or_insert_with(|| SvgSubpath {
                        points: vec![cur],
                        closed: false,
                    });
                    flatten_arc(
                        cur,
                        rx,
                        ry,
                        rot,
                        large_arc,
                        sweep,
                        p,
                        &mut sp.points,
                        segs_budget,
                    );
                    cur = p;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                }
                b'Z' | b'z' => {
                    if let Some(sp) = current.as_mut() {
                        sp.closed = true;
                    }
                    flush(&mut current, &mut subpaths);
                    cur = start;
                    last_cubic_ctrl = None;
                    last_quad_ctrl = None;
                    prev_cmd = cmd;
                    break;
                }
                _ => break,
            }
            prev_cmd = cmd;
            if !scanner.peek_is_number() {
                break;
            }
        }
    }

    flush(&mut current, &mut subpaths);
    subpaths
}

fn collect_gradients(
    node: roxmltree::Node<'_, '_>,
    gradients: &mut HashMap<String, [u8; 4]>,
    unsupported_features: &mut bool,
) {
    let mut dummy = false;
    for child in node.descendants() {
        let tag = child.tag_name().name();
        if tag == "linearGradient" || tag == "radialGradient" {
            *unsupported_features = true;
            if let Some(id) = child.attribute("id") {
                for stop in child.children() {
                    if stop.tag_name().name() == "stop" {
                        let color_str = stop.attribute("stop-color").or_else(|| {
                            stop.attribute("style").and_then(|st| {
                                st.split(';').find_map(|decl| {
                                    let (k, v) = decl.split_once(':')?;
                                    (k.trim() == "stop-color").then_some(v.trim())
                                })
                            })
                        });
                        if let Some(raw) = color_str {
                            if let Some(Some(rgba)) = parse_paint_value(raw, gradients, &mut dummy)
                            {
                                gradients.insert(id.to_owned(), rgba);
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

fn apply_presentation(
    node: roxmltree::Node<'_, '_>,
    base: InheritedPaint,
    gradients: &HashMap<String, [u8; 4]>,
    unsupported_features: &mut bool,
) -> InheritedPaint {
    let mut paint = base;
    let mut apply_kv = |k: &str, v: &str| match k.trim() {
        "fill" => {
            if let Some(parsed) = parse_paint_value(v, gradients, unsupported_features) {
                paint.fill = parsed;
            }
        }
        "stroke" => {
            if let Some(parsed) = parse_paint_value(v, gradients, unsupported_features) {
                paint.stroke = parsed;
            }
        }
        "stroke-width" => {
            if let Some(w) = parse_length(v) {
                paint.stroke_width = w;
            }
        }
        "opacity" => {
            if let Ok(op) = v.trim().parse::<f32>() {
                if op.is_finite() {
                    paint.opacity = (paint.opacity * op.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                }
            }
        }
        "fill-opacity" => {
            if let Ok(op) = v.trim().parse::<f32>() {
                if op.is_finite() {
                    paint.fill_opacity = op.clamp(0.0, 1.0);
                }
            }
        }
        "stroke-opacity" => {
            if let Ok(op) = v.trim().parse::<f32>() {
                if op.is_finite() {
                    paint.stroke_opacity = op.clamp(0.0, 1.0);
                }
            }
        }
        _ => {}
    };

    for attr in node.attributes() {
        if attr.name() != "style" {
            apply_kv(attr.name(), attr.value());
        }
    }
    if let Some(style) = node.attribute("style") {
        for decl in style.split(';') {
            if let Some((k, v)) = decl.split_once(':') {
                apply_kv(k, v);
            }
        }
    }
    paint
}

#[allow(clippy::too_many_arguments)]
fn walk_svg_node(
    node: roxmltree::Node<'_, '_>,
    depth: usize,
    parent_transform: SvgTransform,
    parent_paint: InheritedPaint,
    gradients: &HashMap<String, [u8; 4]>,
    items: &mut Vec<SvgDrawItem>,
    element_count: &mut usize,
    segs_budget: &mut usize,
    unsupported_features: &mut bool,
) {
    if !node.is_element() || *element_count >= MAX_SVG_ELEMENTS || depth > MAX_SVG_DEPTH {
        if depth > MAX_SVG_DEPTH {
            *unsupported_features = true;
        }
        return;
    }
    *element_count += 1;

    let tag = node.tag_name().name();
    match tag {
        "defs" | "title" | "desc" | "metadata" => return,
        "filter" | "text" | "tspan" | "pattern" | "image" | "mask" | "clipPath" | "use"
        | "foreignObject" | "style" => {
            *unsupported_features = true;
            return;
        }
        _ => {}
    }

    let local_tf = node
        .attribute("transform")
        .map(parse_transform_list)
        .unwrap_or_default();
    let tf = parent_transform.mul(local_tf);
    let paint_state = apply_presentation(node, parent_paint, gradients, unsupported_features);
    let paint = paint_state.to_svg_paint();

    let attr_f = |name: &str, default: f32| -> f32 {
        node.attribute(name)
            .and_then(parse_length)
            .unwrap_or(default)
    };

    match tag {
        "svg" | "g" | "a" | "switch" => {
            for child in node.children() {
                walk_svg_node(
                    child,
                    depth + 1,
                    tf,
                    paint_state,
                    gradients,
                    items,
                    element_count,
                    segs_budget,
                    unsupported_features,
                );
            }
        }
        "rect" => {
            let w = attr_f("width", 0.0).max(0.0);
            let h = attr_f("height", 0.0).max(0.0);
            if w > 0.0 && h > 0.0 {
                let mut rx = node.attribute("rx").and_then(parse_length);
                let mut ry = node.attribute("ry").and_then(parse_length);
                if rx.is_some() && ry.is_none() {
                    ry = rx;
                } else if ry.is_some() && rx.is_none() {
                    rx = ry;
                }
                items.push(SvgDrawItem {
                    shape: SvgShape::Rect {
                        x: attr_f("x", 0.0),
                        y: attr_f("y", 0.0),
                        w,
                        h,
                        rx: rx.unwrap_or(0.0).clamp(0.0, w * 0.5),
                        ry: ry.unwrap_or(0.0).clamp(0.0, h * 0.5),
                    },
                    paint,
                    transform: tf,
                });
            }
        }
        "circle" => {
            let r = attr_f("r", 0.0).max(0.0);
            if r > 0.0 {
                items.push(SvgDrawItem {
                    shape: SvgShape::Circle {
                        cx: attr_f("cx", 0.0),
                        cy: attr_f("cy", 0.0),
                        r,
                    },
                    paint,
                    transform: tf,
                });
            }
        }
        "ellipse" => {
            let rx = attr_f("rx", 0.0).max(0.0);
            let ry = attr_f("ry", 0.0).max(0.0);
            if rx > 0.0 && ry > 0.0 {
                items.push(SvgDrawItem {
                    shape: SvgShape::Ellipse {
                        cx: attr_f("cx", 0.0),
                        cy: attr_f("cy", 0.0),
                        rx,
                        ry,
                    },
                    paint,
                    transform: tf,
                });
            }
        }
        "line" => {
            items.push(SvgDrawItem {
                shape: SvgShape::Line {
                    x1: attr_f("x1", 0.0),
                    y1: attr_f("y1", 0.0),
                    x2: attr_f("x2", 0.0),
                    y2: attr_f("y2", 0.0),
                },
                paint,
                transform: tf,
            });
        }
        "polyline" | "polygon" => {
            if *segs_budget >= MAX_SVG_PATH_SEGMENTS {
                return;
            }
            let remaining = MAX_SVG_PATH_SEGMENTS.saturating_sub(*segs_budget);
            let mut points = node
                .attribute("points")
                .map(parse_points_list)
                .unwrap_or_default();
            if points.len() > remaining {
                points.truncate(remaining);
            }
            *segs_budget = segs_budget.saturating_add(points.len());
            if points.len() >= 2 {
                items.push(SvgDrawItem {
                    shape: SvgShape::Polyline {
                        points,
                        closed: tag == "polygon",
                    },
                    paint,
                    transform: tf,
                });
            }
        }
        "path" => {
            if let Some(d) = node.attribute("d") {
                let subpaths = parse_svg_path_data(d, segs_budget);
                if !subpaths.is_empty() {
                    items.push(SvgDrawItem {
                        shape: SvgShape::Path { subpaths },
                        paint,
                        transform: tf,
                    });
                }
            }
        }
        _ => {}
    }
}

#[allow(dead_code)]
pub(crate) fn parse_svg(source: &str) -> SvgDocument {
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        ..Default::default()
    };
    let doc = match roxmltree::Document::parse_with_options(source, options) {
        Ok(d) => d,
        Err(err) => {
            return SvgDocument {
                view_box: [0.0, 0.0, 100.0, 100.0],
                width: 100.0,
                height: 100.0,
                items: Vec::new(),
                unsupported_features: false,
                parse_error: Some(err.to_string()),
                precomputed_fills: Vec::new(),
            };
        }
    };

    let root = doc.root_element();
    if root.tag_name().name() != "svg" {
        return SvgDocument {
            view_box: [0.0, 0.0, 100.0, 100.0],
            width: 100.0,
            height: 100.0,
            items: Vec::new(),
            unsupported_features: false,
            parse_error: Some(String::from("Root element is not <svg>")),
            precomputed_fills: Vec::new(),
        };
    }

    let vb = root.attribute("viewBox").and_then(parse_view_box);
    let attr_w = root.attribute("width").and_then(parse_length);
    let attr_h = root.attribute("height").and_then(parse_length);

    let width = attr_w
        .or_else(|| vb.map(|v| v[2]))
        .unwrap_or(100.0)
        .max(1.0);
    let height = attr_h
        .or_else(|| vb.map(|v| v[3]))
        .unwrap_or(100.0)
        .max(1.0);
    let view_box = vb.unwrap_or([0.0, 0.0, width, height]);

    let mut gradients = HashMap::new();
    let mut unsupported_features = false;
    collect_gradients(root, &mut gradients, &mut unsupported_features);

    let mut items = Vec::new();
    let mut element_count = 0usize;
    let mut segs_budget = 0usize;

    walk_svg_node(
        root,
        0,
        SvgTransform::default(),
        InheritedPaint::default(),
        &gradients,
        &mut items,
        &mut element_count,
        &mut segs_budget,
        &mut unsupported_features,
    );

    if element_count >= MAX_SVG_ELEMENTS || segs_budget >= MAX_SVG_PATH_SEGMENTS {
        unsupported_features = true;
    }

    let precomputed_fills = items.iter().map(precompute_item_fills).collect();

    SvgDocument {
        view_box,
        width,
        height,
        items,
        unsupported_features,
        parse_error: None,
        precomputed_fills,
    }
}

fn to_color32(rgba: [u8; 4]) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

fn cross_2d(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f64 {
    (f64::from(b[0]) - f64::from(a[0])) * (f64::from(c[1]) - f64::from(a[1]))
        - (f64::from(b[1]) - f64::from(a[1])) * (f64::from(c[0]) - f64::from(a[0]))
}

fn polygon_signed_area_f64(pts: &[[f32; 2]]) -> f64 {
    let mut sum = 0.0f64;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        sum += f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1]);
    }
    sum * 0.5
}

fn point_in_triangle_f64(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let d1 = cross_2d(a, b, p);
    let d2 = cross_2d(b, c, p);
    let d3 = cross_2d(c, a, p);
    d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0
}

fn is_convex_ccw_or_cw(pts: &[[f32; 2]]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0i8;
    for i in 0..n {
        let c = cross_2d(pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        if c.abs() <= 1e-9 {
            continue;
        }
        let s = if c > 0.0 { 1 } else { -1 };
        if sign == 0 {
            sign = s;
        } else if sign != s {
            return false;
        }
    }
    sign != 0
}

fn decimate_polygon_for_fill(pts: Vec<[f32; 2]>, max_verts: usize) -> Vec<[f32; 2]> {
    if pts.len() <= max_verts {
        return pts;
    }
    let step = (pts.len() as f64) / (max_verts as f64);
    let mut out = Vec::with_capacity(max_verts);
    let mut acc = 0.0f64;
    while (acc as usize) < pts.len() && out.len() < max_verts {
        out.push(pts[acc as usize]);
        acc += step;
    }
    out
}

fn triangulate_polygon_2d(raw_pts: &[[f32; 2]]) -> SvgFillMesh {
    let mut pts: Vec<[f32; 2]> = Vec::with_capacity(raw_pts.len());
    for &p in raw_pts {
        if !(p[0].is_finite() && p[1].is_finite()) {
            continue;
        }
        if let Some(&last) = pts.last() {
            let dx = f64::from(p[0]) - f64::from(last[0]);
            let dy = f64::from(p[1]) - f64::from(last[1]);
            if dx * dx + dy * dy <= 1e-12 {
                continue;
            }
        }
        pts.push(p);
    }
    if pts.len() >= 2 {
        let first = pts[0];
        let last = pts[pts.len() - 1];
        let dx = f64::from(first[0]) - f64::from(last[0]);
        let dy = f64::from(first[1]) - f64::from(last[1]);
        if dx * dx + dy * dy <= 1e-12 {
            pts.pop();
        }
    }
    if pts.len() < 3 {
        return SvgFillMesh {
            points: Vec::new(),
            indices: Vec::new(),
        };
    }

    // Fast O(n) fan triangulation for convex polygons (handles 25k+ vertices in < 1 ms).
    if is_convex_ccw_or_cw(&pts) {
        let mut indices = Vec::with_capacity((pts.len() - 2) * 3);
        for i in 1..(pts.len() - 1) {
            indices.push(0);
            indices.push(i as u32);
            indices.push((i + 1) as u32);
        }
        return SvgFillMesh {
            points: pts,
            indices,
        };
    }

    // Concave polygon: cap ear-clipping input via uniform decimation so large
    // paths never stall parsing while retaining the full closed silhouette.
    const MAX_CONCAVE_FILL_VERTS: usize = 2_000;
    let mut pts = decimate_polygon_for_fill(pts, MAX_CONCAVE_FILL_VERTS);
    if pts.len() < 3 {
        return SvgFillMesh {
            points: Vec::new(),
            indices: Vec::new(),
        };
    }
    if polygon_signed_area_f64(&pts) < 0.0 {
        pts.reverse();
    }

    let n = pts.len();
    let mut prev: Vec<usize> = (0..n).map(|i| if i == 0 { n - 1 } else { i - 1 }).collect();
    let mut next: Vec<usize> = (0..n).map(|i| (i + 1) % n).collect();
    let mut alive = vec![true; n];
    let mut reflex: Vec<bool> = (0..n)
        .map(|i| cross_2d(pts[prev[i]], pts[i], pts[next[i]]) <= 0.0)
        .collect();

    let mut reflex_list: Vec<usize> = (0..n).filter(|&i| reflex[i]).collect();
    let mut indices = Vec::with_capacity((n - 2) * 3);
    let mut remaining = n;
    let mut curr = 0usize;
    let mut steps_since_clip = 0usize;

    while remaining > 2 && steps_since_clip < remaining * 2 {
        if !alive[curr] {
            curr = next[curr];
            continue;
        }
        let p = prev[curr];
        let nx = next[curr];
        let a = pts[p];
        let b = pts[curr];
        let c = pts[nx];
        let cross = cross_2d(a, b, c);
        if cross > 1e-9 {
            let min_x = a[0].min(b[0]).min(c[0]);
            let max_x = a[0].max(b[0]).max(c[0]);
            let min_y = a[1].min(b[1]).min(c[1]);
            let max_y = a[1].max(b[1]).max(c[1]);
            let has_inside = reflex_list.iter().any(|&k| {
                if !alive[k] || k == p || k == curr || k == nx {
                    return false;
                }
                let pk = pts[k];
                pk[0] >= min_x
                    && pk[0] <= max_x
                    && pk[1] >= min_y
                    && pk[1] <= max_y
                    && point_in_triangle_f64(pk, a, b, c)
            });
            if !has_inside {
                indices.push(p as u32);
                indices.push(curr as u32);
                indices.push(nx as u32);
                alive[curr] = false;
                next[p] = nx;
                prev[nx] = p;
                remaining -= 1;
                reflex[p] = cross_2d(pts[prev[p]], pts[p], pts[next[p]]) <= 0.0;
                reflex[nx] = cross_2d(pts[prev[nx]], pts[nx], pts[next[nx]]) <= 0.0;
                if reflex_list.len() > remaining.saturating_mul(2) {
                    reflex_list.retain(|&idx| alive[idx] && reflex[idx]);
                }
                curr = nx;
                steps_since_clip = 0;
                continue;
            }
        }
        curr = nx;
        steps_since_clip += 1;
    }

    // Fallback for degenerate/self-intersecting rings: close remaining ring as fan.
    if remaining > 2 && indices.is_empty() {
        for i in 1..(pts.len() - 1) {
            indices.push(0);
            indices.push(i as u32);
            indices.push((i + 1) as u32);
        }
    }

    SvgFillMesh {
        points: pts,
        indices,
    }
}

fn precompute_item_fills(item: &SvgDrawItem) -> Vec<SvgFillMesh> {
    let has_fill = item.paint.fill.is_some_and(|rgba| rgba[3] > 0);
    if !has_fill {
        return Vec::new();
    }
    match &item.shape {
        SvgShape::Line { .. } => Vec::new(),
        SvgShape::Rect { x, y, w, h, rx, ry } => {
            let pts = sample_rect_points(*x, *y, *w, *h, *rx, *ry);
            vec![triangulate_polygon_2d(&pts)]
        }
        SvgShape::Circle { cx, cy, r } => {
            let pts = sample_ellipse_points(*cx, *cy, *r, *r);
            vec![triangulate_polygon_2d(&pts)]
        }
        SvgShape::Ellipse { cx, cy, rx, ry } => {
            let pts = sample_ellipse_points(*cx, *cy, *rx, *ry);
            vec![triangulate_polygon_2d(&pts)]
        }
        SvgShape::Polyline { points, closed } => {
            if *closed && points.len() >= 3 {
                vec![triangulate_polygon_2d(points)]
            } else {
                Vec::new()
            }
        }
        SvgShape::Path { subpaths } => subpaths
            .iter()
            .filter(|sp| sp.points.len() >= 3)
            .map(|sp| triangulate_polygon_2d(&sp.points))
            .collect(),
    }
}

fn sample_rect_points(x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) -> Vec<[f32; 2]> {
    let x = f64::from(x);
    let y = f64::from(y);
    let w = f64::from(w);
    let h = f64::from(h);
    if rx <= 0.01 && ry <= 0.01 {
        return [
            finite_pt(x, y),
            finite_pt(x + w, y),
            finite_pt(x + w, y + h),
            finite_pt(x, y + h),
        ]
        .into_iter()
        .flatten()
        .collect();
    }
    let rx = f64::from(rx).min(w * 0.5);
    let ry = f64::from(ry).min(h * 0.5);
    let mut pts = Vec::with_capacity(32);
    let corners = [
        (x + w - rx, y + ry, -std::f64::consts::FRAC_PI_2, 0.0),
        (x + w - rx, y + h - ry, 0.0, std::f64::consts::FRAC_PI_2),
        (
            x + rx,
            y + h - ry,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
        ),
        (
            x + rx,
            y + ry,
            std::f64::consts::PI,
            std::f64::consts::PI * 1.5,
        ),
    ];
    for (cx, cy, a0, a1) in corners {
        for i in 0..=6 {
            let t = a0 + (a1 - a0) * (i as f64 / 6.0);
            if let Some(pt) = finite_pt(cx + rx * t.cos(), cy + ry * t.sin()) {
                pts.push(pt);
            }
        }
    }
    pts
}

fn sample_ellipse_points(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<[f32; 2]> {
    const STEPS: usize = 36;
    let cx = f64::from(cx);
    let cy = f64::from(cy);
    let rx = f64::from(rx);
    let ry = f64::from(ry);
    (0..STEPS)
        .filter_map(|i| {
            let a = std::f64::consts::TAU * (i as f64 / STEPS as f64);
            finite_pt(cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

#[derive(Clone, Copy)]
struct SvgViewport {
    vx: f64,
    vy: f64,
    scale: f64,
    ox: f64,
    oy: f64,
}

fn paint_precomputed_mesh(
    painter: &egui::Painter,
    fill_mesh: &SvgFillMesh,
    fill: egui::Color32,
    tf: SvgTransform,
    vp: SvgViewport,
) {
    if fill_mesh.points.len() < 3 || fill_mesh.indices.len() < 3 || fill.a() == 0 {
        return;
    }
    let mut mesh = egui::Mesh::default();
    mesh.vertices.reserve(fill_mesh.points.len());
    for &pt in &fill_mesh.points {
        let Some(tp) = tf.apply(pt) else {
            return;
        };
        let sx = (vp.ox + (f64::from(tp[0]) - vp.vx) * vp.scale) as f32;
        let sy = (vp.oy + (f64::from(tp[1]) - vp.vy) * vp.scale) as f32;
        if !(sx.is_finite() && sy.is_finite()) {
            return;
        }
        mesh.colored_vertex(egui::pos2(sx, sy), fill);
    }
    mesh.indices.extend_from_slice(&fill_mesh.indices);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paint a parsed `SvgDocument` scaled uniformly into `rect`.
#[allow(dead_code)]
pub(crate) fn paint_svg(ui: &mut egui::Ui, doc: &SvgDocument, rect: egui::Rect, palette: &Palette) {
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    if let Some(err) = doc.parse_error.as_deref() {
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            err,
            egui::TextStyle::Small.resolve(ui.style()),
            palette.danger,
        );
        return;
    }

    let vx = f64::from(doc.view_box[0]);
    let vy = f64::from(doc.view_box[1]);
    let vw = f64::from(doc.view_box[2]).max(1.0);
    let vh = f64::from(doc.view_box[3]).max(1.0);
    if !(vx.is_finite() && vy.is_finite() && vw.is_finite() && vh.is_finite()) {
        return;
    }
    let scale = (f64::from(rect.width()) / vw).min(f64::from(rect.height()) / vh);
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let drawn_w = vw * scale;
    let drawn_h = vh * scale;
    let ox = f64::from(rect.min.x) + (f64::from(rect.width()) - drawn_w) * 0.5;
    let oy = f64::from(rect.min.y) + (f64::from(rect.height()) - drawn_h) * 0.5;
    if !(ox.is_finite() && oy.is_finite()) {
        return;
    }
    let vp = SvgViewport {
        vx,
        vy,
        scale,
        ox,
        oy,
    };

    let map_pt = |tf: SvgTransform, p: [f32; 2]| -> Option<egui::Pos2> {
        let tp = tf.apply(p)?;
        let sx = (vp.ox + (f64::from(tp[0]) - vp.vx) * vp.scale) as f32;
        let sy = (vp.oy + (f64::from(tp[1]) - vp.vy) * vp.scale) as f32;
        (sx.is_finite() && sy.is_finite()).then_some(egui::pos2(sx, sy))
    };

    let painter = ui.painter().with_clip_rect(rect);

    for (idx, item) in doc.items.iter().enumerate() {
        let fill_color = item.paint.fill.map(to_color32);
        let stroke = item.paint.stroke.and_then(|rgba| {
            let raw_w = f64::from(item.paint.stroke_width)
                * scale
                * f64::from(item.transform.approx_scale());
            let w = if raw_w.is_finite() {
                (raw_w as f32).clamp(0.5, 512.0)
            } else {
                1.0
            };
            (rgba[3] > 0 && item.paint.stroke_width > 0.0)
                .then(|| egui::Stroke::new(w, to_color32(rgba)))
        });

        if let Some(fc) = fill_color {
            if let Some(meshes) = doc.precomputed_fills.get(idx) {
                for fill_mesh in meshes {
                    paint_precomputed_mesh(&painter, fill_mesh, fc, item.transform, vp);
                }
            }
        }

        let Some(st) = stroke else {
            continue;
        };

        match &item.shape {
            SvgShape::Line { x1, y1, x2, y2 } => {
                if let (Some(p0), Some(p1)) = (
                    map_pt(item.transform, [*x1, *y1]),
                    map_pt(item.transform, [*x2, *y2]),
                ) {
                    painter.line_segment([p0, p1], st);
                }
            }
            SvgShape::Rect { x, y, w, h, rx, ry } => {
                let raw = sample_rect_points(*x, *y, *w, *h, *rx, *ry);
                let pts: Vec<egui::Pos2> = raw
                    .into_iter()
                    .filter_map(|p| map_pt(item.transform, p))
                    .collect();
                if pts.len() >= 2 {
                    painter.add(egui::Shape::closed_line(pts, st));
                }
            }
            SvgShape::Circle { cx, cy, r } => {
                let raw = sample_ellipse_points(*cx, *cy, *r, *r);
                let pts: Vec<egui::Pos2> = raw
                    .into_iter()
                    .filter_map(|p| map_pt(item.transform, p))
                    .collect();
                if pts.len() >= 2 {
                    painter.add(egui::Shape::closed_line(pts, st));
                }
            }
            SvgShape::Ellipse { cx, cy, rx, ry } => {
                let raw = sample_ellipse_points(*cx, *cy, *rx, *ry);
                let pts: Vec<egui::Pos2> = raw
                    .into_iter()
                    .filter_map(|p| map_pt(item.transform, p))
                    .collect();
                if pts.len() >= 2 {
                    painter.add(egui::Shape::closed_line(pts, st));
                }
            }
            SvgShape::Polyline { points, closed } => {
                let pts: Vec<egui::Pos2> = points
                    .iter()
                    .filter_map(|&p| map_pt(item.transform, p))
                    .collect();
                if pts.len() >= 2 {
                    if *closed {
                        painter.add(egui::Shape::closed_line(pts, st));
                    } else {
                        painter.add(egui::Shape::line(pts, st));
                    }
                }
            }
            SvgShape::Path { subpaths } => {
                for sp in subpaths {
                    let pts: Vec<egui::Pos2> = sp
                        .points
                        .iter()
                        .filter_map(|&p| map_pt(item.transform, p))
                        .collect();
                    if pts.len() >= 2 {
                        if sp.closed {
                            painter.add(egui::Shape::closed_line(pts, st));
                        } else {
                            painter.add(egui::Shape::line(pts, st));
                        }
                    }
                }
            }
        }
    }
}
