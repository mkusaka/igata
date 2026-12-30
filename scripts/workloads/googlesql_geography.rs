//! Geographic values use canonical WKT. SQL overloads and implicit
//! argument conversions are selected by the pinned guest analyzer.
use super::*;
use geo::{
    BoundingRect, Centroid, ConvexHull, CoordsIter, Distance, Geodesic, Geometry as G, LineString,
    Point, Polygon,
};
use std::f64::consts::TAU;
use wkt::{ToWkt, TryFromWkt};
type P = Point<f64>;
const R: f64 = 6371008.8;
const HASH: &[u8] = b"0123456789bcdefghjkmnpqrstuvwxyz";

fn real(v: &Value) -> ResultOf<f64> {
    match v {
        Double(x) if x.get().is_finite() => Ok(x.get()),
        Int(n) => Ok(*n as f64),
        _ => Err("expected finite coordinate".into()),
    }
}
fn point(x: f64, y: f64) -> ResultOf<P> {
    if !x.is_finite() || !(-90.0..=90.0).contains(&y) {
        return Err("invalid geographic coordinate".into());
    }
    let mut x = x % 360.0;
    if x > 180.0 {
        x -= 360.0
    }
    if x <= -180.0 {
        x += 360.0
    }
    Ok(Point::new(
        if y.abs() == 90.0 { 0.0 } else { x + 0.0 },
        y + 0.0,
    ))
}
fn single(g: &G) -> ResultOf<P> {
    if let G::Point(p) = g {
        Ok(*p)
    } else {
        Err("expected a single point".into())
    }
}
fn parse(s: &str) -> ResultOf<G> {
    if s.len() > 1 << 22 {
        return Err("geography input too large".into());
    }
    let mut depth = 0;
    for b in s.bytes() {
        if b == b'(' || b == b'[' || b == b'{' {
            depth += 1;
            if depth > 32 {
                return Err("geography nesting limit".into());
            }
        }
        if b == b')' || b == b']' || b == b'}' {
            depth -= 1;
            if depth < 0 {
                return Err("invalid geography".into());
            }
        }
    }
    if depth != 0 {
        return Err("invalid geography".into());
    }
    if s.trim_start().starts_with('{') {
        let geo = s.parse::<geojson::Geometry>().map_err(|e| e.to_string())?;
        return G::try_from(geo).map_err(|e| e.to_string());
    }
    G::try_from_wkt_str(s).map_err(|e| e.to_string())
}
fn read(v: &Value) -> ResultOf<G> {
    if let Geography(s) = v {
        parse(s)
    } else {
        Err("expected geography".into())
    }
}
fn output(g: impl Into<G>) -> ResultOf<Value> {
    let mut g = g.into();
    fn canonical(g: &mut G) {
        fn small(p: &mut Polygon) {
            if signed_area(p.exterior()) < 0. {
                p.exterior_mut(|l| l.0.reverse())
            }
        }
        match g {
            G::Polygon(p) => small(p),
            G::MultiPolygon(m) => m.0.iter_mut().for_each(small),
            G::GeometryCollection(c) => c.0.iter_mut().for_each(canonical),
            _ => {}
        }
    }
    canonical(&mut g);
    oriented_output(g)
}
// Default constructors use positive exterior rings for small interiors.
fn oriented_output(g: impl Into<G>) -> ResultOf<Value> {
    use geo::MapCoords;
    let g = g.into().try_map_coords(|c| point(c.x, c.y).map(|p| p.0))?;
    Ok(Geography(g.wkt_string()))
}
pub(super) fn from_text(s: &str) -> ResultOf<Value> {
    output(parse(s)?)
}
// A planar edge and the shortest spherical arc between its endpoints
// can be far apart at high latitude. Bisect until the midpoint error
// fits the ten-metre tolerance. Limit both recursion and total output.
fn planar_segment(
    a: P,
    b: P,
    depth: u8,
    budget: &mut usize,
    out: &mut Vec<geo::Coord>,
) -> ResultOf<()> {
    let m = point((a.x() + b.x()) * 0.5, (a.y() + b.y()) * 0.5)?;
    let arc = along(a, bearing(a, b).unwrap_or(0.0), dist(a, b) * 0.5)?;
    if (a.x() - b.x()).abs() > 90. || (a.y() - b.y()).abs() > 90. || dist(m, arc) > 9.0 {
        if depth >= 24 {
            return Err("planar subdivision limit".into());
        }
        planar_segment(a, m, depth + 1, budget, out)?;
        return planar_segment(m, b, depth + 1, budget, out);
    }
    *budget = budget
        .checked_sub(1)
        .ok_or("planar vertex budget exhausted")?;
    out.push(b.0);
    Ok(())
}
fn normalize_edges(g: G, planar: bool, repair: bool, budget: &mut usize) -> ResultOf<G> {
    use geo::BooleanOps;
    let mut line = |l: LineString| -> ResultOf<LineString> {
        if !planar || l.0.is_empty() {
            return Ok(l);
        }
        let mut out = vec![l.0[0]];
        for pair in l.lines() {
            planar_segment(
                point(pair.start.x, pair.start.y)?,
                point(pair.end.x, pair.end.y)?,
                0,
                budget,
                &mut out,
            )?;
        }
        Ok(LineString(out))
    };
    Ok(match g {
        G::LineString(l) => G::LineString(line(l)?),
        G::Polygon(p) => {
            let (outer, holes) = p.into_inner();
            let polygon = Polygon::new(
                line(outer)?,
                holes.into_iter().map(line).collect::<ResultOf<_>>()?,
            );
            if !repair {
                G::Polygon(polygon)
            } else {
                let mut result = polygon.union(&geo::MultiPolygon::<f64>(vec![]));
                if result.0.len() == 1 {
                    G::Polygon(result.0.remove(0))
                } else {
                    G::MultiPolygon(result)
                }
            }
        }
        G::MultiLineString(lines) => G::MultiLineString(geo::MultiLineString(
            lines.0.into_iter().map(line).collect::<ResultOf<_>>()?,
        )),
        G::MultiPolygon(polygons) => {
            let mut result = vec![];
            for p in polygons.0 {
                match normalize_edges(G::Polygon(p), planar, repair, budget)? {
                    G::Polygon(p) => result.push(p),
                    G::MultiPolygon(ps) => result.extend(ps.0),
                    _ => unreachable!(),
                }
            }
            G::MultiPolygon(geo::MultiPolygon(result))
        }
        G::GeometryCollection(mut c) => {
            for child in &mut c.0 {
                *child = normalize_edges(child.clone(), planar, repair, budget)?;
            }
            G::GeometryCollection(c)
        }
        g => g,
    })
}
fn dist(a: P, b: P) -> f64 {
    let y = a.y().to_radians();
    let z = b.y().to_radians();
    let h = ((z - y) / 2.0).sin().powi(2)
        + y.cos() * z.cos() * ((b.x() - a.x()).to_radians() / 2.0).sin().powi(2);
    2.0 * R * h.clamp(0.0, 1.0).sqrt().asin()
}
fn bearing(a: P, b: P) -> Option<f64> {
    let dl = (b.x() - a.x()).to_radians();
    let y = a.y().to_radians();
    let z = b.y().to_radians();
    if a == b || (a.y() == -b.y() && ((a.x() - b.x()).abs() == 180.0 || a.y().abs() == 90.0)) {
        return None;
    }
    Some(
        (dl.sin() * z.cos())
            .atan2(y.cos() * z.sin() - y.sin() * z.cos() * dl.cos())
            .rem_euclid(TAU),
    )
}
fn along(p: P, az: f64, len: f64) -> ResultOf<P> {
    let (s, c) = (len / R).sin_cos();
    let (sy, cy) = p.y().to_radians().sin_cos();
    let lat = (sy * c + cy * s * az.cos()).clamp(-1.0, 1.0).asin();
    let lon = (az.sin() * s * cy).atan2(c - sy * lat.sin());
    point(p.x() + lon.to_degrees(), lat.to_degrees())
}
fn length(line: &LineString) -> f64 {
    line.lines()
        .map(|l| dist(l.start.into(), l.end.into()))
        .sum()
}
fn hash(p: P, n: usize) -> String {
    let mut bounds = [(-180., 180.), (-90., 90.)];
    let xy = [p.x(), p.y()];
    let mut h = String::new();
    let mut v = 0;
    for i in 0..n * 5 {
        let (lo, hi) = &mut bounds[i % 2];
        let mid = (*lo + *hi) / 2.;
        v *= 2;
        if xy[i % 2] >= mid {
            *lo = mid;
            v += 1
        } else {
            *hi = mid
        }
        if i % 5 == 4 {
            h.push(HASH[v] as char);
            v = 0
        }
    }
    h
}
fn unhash(s: &str) -> ResultOf<P> {
    if s.is_empty() || s.len() > 20 {
        return Err("invalid geohash length".into());
    }
    let mut bounds = [(-180., 180.), (-90., 90.)];
    let mut i = 0;
    for b in s.bytes() {
        let v = HASH
            .iter()
            .position(|x| *x == b.to_ascii_lowercase())
            .ok_or("invalid geohash")?;
        for j in (0..5).rev() {
            let (lo, hi) = &mut bounds[i % 2];
            let m = (*lo + *hi) / 2.;
            if v >> j & 1 == 1 {
                *lo = m
            } else {
                *hi = m
            }
            i += 1;
        }
    }
    point(
        (bounds[0].0 + bounds[0].1) / 2.,
        (bounds[1].0 + bounds[1].1) / 2.,
    )
}

pub(super) fn eval(name: &str, args: &[Value]) -> ResultOf<Value> {
    if args.contains(&Null) {
        return Ok(Null);
    }
    match (name, args) {
        ("st_geogfromwkb" | "st_geogfrom", [Bytes(bytes), opts @ ..]) => {
            return binary_options(bytes, opts);
        }
        ("st_geogfromwkb" | "st_geogfrom", [Text(s), opts @ ..])
            if s.as_bytes().first() == Some(&b'0') =>
        {
            if !s.len().is_multiple_of(2) || s.len() > 1 << 23 || !s.is_ascii() {
                return Err("invalid WKB hex".into());
            }
            let bytes = (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&s[i..i + 2], 16).map_err(|e| e.to_string()))
                .collect::<ResultOf<Vec<_>>>()?;
            return binary_options(&bytes, opts);
        }
        ("st_asbinary", [v]) => {
            let mut out = vec![];
            write_binary(&read(v)?, &mut out)?;
            return Ok(Bytes(out));
        }
        ("st_union", [Array(values)]) => return combine(values),
        ("st_geogfromkml", [Text(s)]) => return from_kml(s),
        ("st_makepolygonoriented", [Array(rings)]) => {
            let mut lines = rings
                .iter()
                .map(|v| match read(v)? {
                    G::LineString(l) => Ok(l),
                    _ => Err("expected polygon ring".to_owned()),
                })
                .collect::<ResultOf<Vec<_>>>()?;
            if lines.is_empty() {
                return Err("no polygon rings".into());
            }
            return oriented_output(Polygon::new(lines.remove(0), lines));
        }
        ("st_geogpoint", [x, y]) => return output(point(real(x)?, real(y)?)?),
        ("st_geogfromtext" | "st_geogfromgeojson" | "st_geogfrom", [Text(s), opts @ ..]) => {
            let flag = |i: usize| opts.get(i) == Some(&Bool(true));
            let json = name == "st_geogfromgeojson"
                || name == "st_geogfrom" && s.trim_start().starts_with('{');
            let oriented = !json && flag(0);
            let planar = json || flag(1);
            let repair = flag(if json { 0 } else { 2 });
            if oriented && (planar || repair) {
                return Err("incompatible geography options".into());
            }
            if oriented {
                return oriented_output(parse(s)?);
            }
            if !planar && !repair {
                return from_text(s);
            }
            return output(normalize_edges(parse(s)?, planar, repair, &mut 200_000)?);
        }
        ("st_geogpointfromgeohash", [Text(s)]) => return output(unhash(s)?),
        ("st_makeline", a) => {
            let values = match a {
                [Array(v)] => v.as_slice(),
                _ => a,
            };
            let mut pts = vec![];
            for v in values {
                match read(v)? {
                    G::Point(p) => pts.push(p.0),
                    G::LineString(l) => pts.extend(l.0),
                    _ => return Err("invalid line input".into()),
                }
            }
            pts.dedup();
            return match pts.as_slice() {
                [p] => output(P::from(*p)),
                _ => output(LineString(pts)),
            };
        }
        _ => {}
    }
    let (first, rest) = args.split_first().ok_or("missing geography")?;
    let g = read(first)?;
    let p = || single(&g);
    let line = || {
        if let G::LineString(l) = &g {
            Ok(l)
        } else {
            Err("expected linestring".to_owned())
        }
    };
    match (name, rest) {
        ("st_area", []) | ("st_area", [Bool(false)]) => {
            let mut all = vec![];
            parts(&g, &mut all);
            number(
                all.iter()
                    .map(|part| {
                        if let G::Polygon(p) = part {
                            exterior_area(p.exterior())
                                - p.interiors().iter().map(ring_area).sum::<f64>()
                        } else {
                            0.
                        }
                    })
                    .sum(),
            )
        }
        ("st_dump", opts) => {
            let mut all = vec![];
            parts(&g, &mut all);
            let dim = match opts {
                [Int(d)] => *d,
                _ => -1,
            };
            Ok(Array(
                all.into_iter()
                    .filter(|g| {
                        dim < 0
                            || dim
                                == match g {
                                    G::Point(_) => 0,
                                    G::LineString(_) => 1,
                                    _ => 2,
                                }
                    })
                    .map(output)
                    .collect::<ResultOf<_>>()?,
            ))
        }
        ("st_dumppoints", []) => Ok(Array(
            g.coords_iter()
                .map(|c| output(P::from(c)))
                .collect::<ResultOf<_>>()?,
        )),
        ("st_linelocatepoint", [v]) => number(nearest(line()?, single(&read(v)?)?)?.2),
        ("st_closestpoint", [v] | [v, Bool(false)]) => {
            let other = read(v)?;
            if g.coords_count() == 0 || other.coords_count() == 0 {
                return Ok(Null);
            }
            match g {
                G::Point(p) => output(p),
                _ => output(closest_to(single(&other)?, &g)?.1),
            }
        }
        (
            "st_intersects" | "st_contains" | "st_within" | "st_covers" | "st_coveredby"
            | "st_equals" | "st_disjoint" | "st_touches" | "st_union" | "st_difference"
            | "st_intersection",
            [v],
        ) => topology(name, &g, &read(v)?),
        ("st_snaptogrid", [d]) => {
            use geo::MapCoords;
            let step = real(d)?.abs();
            if step == 0. {
                return output(g);
            }
            let unit = 10f64.powf(step.log10().round().clamp(-10., 0.));
            output(g.map_coords(|c| geo::Coord {
                x: (c.x / unit).round() * unit,
                y: (c.y / unit).round() * unit,
            }))
        }
        ("st_buffer" | "st_bufferwithtolerance", [d, opts @ ..]) => {
            let d = real(d)?;
            if d == 0. {
                return output(g);
            }
            if opts.get(1) == Some(&Bool(true)) {
                return Err("spheroid buffer unsupported".into());
            }
            let flat = match opts.get(2) {
                None => false,
                Some(Text(v)) if v.eq_ignore_ascii_case("round") => false,
                Some(Text(v)) if v.eq_ignore_ascii_case("flat") => true,
                _ => return Err("invalid endcap".into()),
            };
            let side = match opts.get(3) {
                None => 0.,
                Some(Text(s)) if s.eq_ignore_ascii_case("both") => 0.,
                Some(Text(s)) if s.eq_ignore_ascii_case("left") => 1.,
                Some(Text(s)) if s.eq_ignore_ascii_case("right") => -1.,
                _ => return Err("invalid buffer side".into()),
            };
            let n = match opts.first() {
                Some(v) if name == "st_bufferwithtolerance" => {
                    let tol = real(v)?;
                    if tol <= 0. {
                        return Err("expected a positive tolerance".into());
                    }
                    (std::f64::consts::PI / (1. - tol / d.abs()).clamp(-1., 1.).acos())
                        .ceil()
                        .max(3.)
                }
                Some(v) => (real(v)? * 4.).ceil(),
                None => 32.,
            };
            if !(3.0..=100000.).contains(&n) {
                return Err("invalid buffer vertex count".into());
            }
            if !matches!(g, G::Point(_)) {
                use geo::{
                    Buffer,
                    algorithm::buffer::{BufferStyle, LineCap, LineJoin},
                };
                if d.abs() >= R * TAU / 4. {
                    return Err("buffer exceeds projection range".into());
                }
                if g.coords_count().saturating_mul(n as usize) > 4_000_000 {
                    return Err("buffer vertex budget exceeded".into());
                }
                let center = origin_for(&g, &g)?;
                let angle = TAU / n;
                let cap = if flat {
                    LineCap::Butt
                } else {
                    LineCap::Round(angle)
                };
                let style = BufferStyle::new((d / R).tan())
                    .line_join(LineJoin::Round(angle))
                    .line_cap(cap);
                let projected = project(&g, center, false)?;
                let mut result = if side == 0. {
                    projected.buffer_with_style(style)
                } else {
                    sided_buffer(&projected, (d / R).tan(), angle, flat, side)?
                };
                let shape = if result.0.len() == 1 {
                    G::Polygon(result.0.remove(0))
                } else {
                    G::MultiPolygon(result)
                };
                return output(project(&shape, center, true)?);
            }
            if d < 0. {
                return output(G::GeometryCollection(
                    geo::GeometryCollection::<f64>::default(),
                ));
            }
            let o = p()?;
            let mut points = (0..n as usize)
                .map(|i| along(o, -TAU * i as f64 / n, d).map(|p| p.0))
                .collect::<ResultOf<Vec<_>>>()?;
            points.push(points[0]);
            output(Polygon::new(LineString(points), vec![]))
        }
        ("st_askml", []) => Ok(Text(kml(&g)?)),
        ("st_boundary", []) => boundary(&g),
        ("s2_coveringcellids", opts) => covering(&g, opts),
        ("st_unaryunion", []) => combine(std::slice::from_ref(first)),
        ("st_intersectsbox", [west, south, east, north]) => {
            let (x, y, x1, y1) = (real(west)?, real(south)?, real(east)?, real(north)?);
            if y > y1 || y < -90. || y1 > 90. || x1 < x || x1 - x > 360. {
                return Err("invalid geographic bounds".into());
            }
            if let G::Point(p) = g {
                return Ok(Bool(
                    (p.x() - x).rem_euclid(360.) <= x1 - x && (y..=y1).contains(&p.y()),
                ));
            }
            let r = LineString::from(vec![(x, y), (x1, y), (x1, y1), (x, y1), (x, y)]);
            topology("st_intersects", &g, &G::Polygon(Polygon::new(r, vec![])))
        }
        ("st_simplify", [t]) => {
            use geo::Simplify;
            let d = real(t)?;
            if d < 0. {
                return Err("negative simplification tolerance".into());
            }
            let o = origin_for(&g, &g)?;
            let simplified = match project(&g, o, false)? {
                G::LineString(l) => G::LineString(l.simplify(d / R)),
                G::Polygon(p) => G::Polygon(p.simplify(d / R)),
                other => other,
            };
            output(project(&simplified, o, true)?)
        }
        ("st_makepolygon", [Array(holes)]) => {
            let rings = holes
                .iter()
                .map(|v| match read(v)? {
                    G::LineString(l) => Ok(l),
                    _ => Err("expected hole ring".to_string()),
                })
                .collect::<ResultOf<Vec<_>>>()?;
            output(Polygon::new(line()?.clone(), rings))
        }
        ("st_x", []) => number(p()?.x()),
        ("st_y", []) => number(p()?.y()),
        ("st_astext", []) => Ok(Text(
            g.wkt_string()
                .replace("POINT(", "POINT (")
                .replace("LINESTRING(", "LINESTRING (")
                .replace("POLYGON(", "POLYGON (")
                .replace(',', ", "),
        )),
        ("st_asgeojson", []) => Ok(Text(
            geojson::Geometry::new(geojson::Value::from(&g)).to_string(),
        )),
        ("st_geohash", opts) => {
            let n = match opts {
                [Int(n)] if (1..=20).contains(n) => *n as usize,
                _ => 20,
            };
            Ok(Text(hash(p()?, n)))
        }
        ("s2_cellidfrompoint", opts) => {
            use s2::{cellid::CellID, latlng::LatLng};
            let p = p()?;
            let level = match opts {
                [Int(n)] if (0..=30).contains(n) => *n as u64,
                [] => 30,
                _ => return Err("invalid S2 level".into()),
            };
            Ok(Int(CellID::from(LatLng::from_degrees(p.y(), p.x()))
                .parent(level)
                .0 as i64))
        }
        (
            "st_distance"
            | "st_maxdistance"
            | "st_hausdorffdistance"
            | "st_dwithin"
            | "st_hausdorffdwithin",
            [v, opts @ ..],
        ) => {
            let other = read(v)?;
            let within = name.ends_with("within");
            if g.coords_count() == 0 || other.coords_count() == 0 {
                return Ok(if within { Bool(false) } else { Null });
            }
            let flag = opts.last() == Some(&Bool(true));
            let distance = if name == "st_distance" && flag {
                Geodesic.distance(p()?, single(&other)?)
            } else {
                metric(name, &g, &other, flag && name.starts_with("st_hausdorff"))?
            };
            if within {
                Ok(Bool(
                    distance <= real(opts.first().ok_or("missing threshold")?)?,
                ))
            } else {
                number(distance)
            }
        }
        ("st_linesubstring", [a, b]) => sliced(line()?, real(a)?, real(b)?),
        ("st_azimuth", [b]) => bearing(p()?, single(&read(b)?)?).map_or(Ok(Null), number),
        ("st_angle", [b, c]) => {
            let b = single(&read(b)?)?;
            let c = single(&read(c)?)?;
            match (bearing(b, p()?), bearing(b, c)) {
                (Some(x), Some(y)) => number((y - x).rem_euclid(TAU)),
                _ => Ok(Null),
            }
        }
        ("st_numpoints", []) => Ok(Int(g.coords_count() as i64)),
        ("st_isempty", []) => Ok(Bool(g.coords_count() == 0)),
        ("st_isclosed", []) => Ok(Bool(match &g {
            G::LineString(l) => l.is_closed(),
            G::Polygon(_) => false,
            _ => true,
        })),
        ("st_isring", []) => Ok(Bool(
            matches!(&g,G::LineString(l) if l.is_closed()&&l.0.len()>=4),
        )),
        ("st_dimension", []) => Ok(Int(if g.coords_count() == 0 {
            -1
        } else {
            match g {
                G::Point(_) | G::MultiPoint(_) => 0,
                G::LineString(_) | G::MultiLineString(_) => 1,
                _ => 2,
            }
        })),
        ("st_geometrytype", []) => Ok(Text(format!(
            "ST_{}",
            match g {
                G::Point(_) => "Point",
                G::MultiPoint(_) => "MultiPoint",
                G::LineString(_) => "LineString",
                G::MultiLineString(_) => "MultiLineString",
                G::Polygon(_) => "Polygon",
                G::MultiPolygon(_) => "MultiPolygon",
                _ => "GeometryCollection",
            }
        ))),
        ("st_numgeometries" | "st_iscollection", []) => {
            let n = match &g {
                G::MultiPoint(m) => m.0.len(),
                G::MultiLineString(m) => m.0.len(),
                G::MultiPolygon(m) => m.0.len(),
                G::GeometryCollection(m) => m.0.len(),
                _ => usize::from(g.coords_count() != 0),
            };
            Ok(if name == "st_iscollection" {
                Bool(n > 1)
            } else {
                Int(n as i64)
            })
        }
        ("st_startpoint" | "st_endpoint" | "st_pointn", idx) => {
            let l = line()?;
            let i = match (name, idx) {
                ("st_startpoint", _) => 1,
                ("st_endpoint", _) => -1,
                (_, [Int(i)]) => *i,
                _ => 0,
            };
            let pos = if i < 0 { l.0.len() as i64 + i } else { i - 1 };
            output(P::from(
                *l.0.get(pos as usize).ok_or("invalid point index")?,
            ))
        }
        ("st_length", []) | ("st_length", [Bool(false)]) => number(match &g {
            G::LineString(l) => length(l),
            G::MultiLineString(m) => m.0.iter().map(length).sum(),
            _ => 0.,
        }),
        ("st_perimeter", []) | ("st_perimeter", [Bool(false)]) => number(match &g {
            G::Polygon(poly) => {
                length(poly.exterior()) + poly.interiors().iter().map(length).sum::<f64>()
            }
            _ => 0.,
        }),
        ("st_makepolygon", []) => output(Polygon::new(line()?.clone(), vec![])),
        ("st_exteriorring", []) => {
            if let G::Polygon(poly) = g {
                output(poly.exterior().clone())
            } else {
                Err("expected polygon".into())
            }
        }
        ("st_interiorrings", []) => {
            if let G::Polygon(poly) = g {
                Ok(Array(
                    poly.interiors()
                        .iter()
                        .cloned()
                        .map(output)
                        .collect::<ResultOf<_>>()?,
                ))
            } else {
                Err("expected polygon".into())
            }
        }
        ("st_centroid", []) => center(&g),
        ("st_convexhull", []) => output(g.convex_hull()),
        ("st_boundingbox", []) => {
            if let Some(r) = g.bounding_rect() {
                let (mut west, mut east, mut lo, mut hi) =
                    (r.min().x, r.max().x, r.min().y, r.max().y);
                if east - west > 180. {
                    let mut xs = g.coords_iter().map(|c| c.x).collect::<Vec<_>>();
                    xs.sort_by(f64::total_cmp);
                    let mut gap = 360. - east + west;
                    for w in xs.windows(2) {
                        if w[1] - w[0] > gap {
                            gap = w[1] - w[0];
                            west = w[1];
                            east = w[0] + 360.;
                        }
                    }
                }
                if let G::Polygon(poly) = &g {
                    if polygon_position(poly, P::new(0., 90.)) >= 0 {
                        hi = 90.;
                        west = -180.;
                        east = 180.
                    }
                    if polygon_position(poly, P::new(0., -90.)) >= 0 {
                        lo = -90.;
                        west = -180.;
                        east = 180.
                    }
                }
                Ok(Struct(vec![
                    ("xmin".into(), number(west)?),
                    ("ymin".into(), number(lo)?),
                    ("xmax".into(), number(east)?),
                    ("ymax".into(), number(hi)?),
                ]))
            } else {
                Ok(Null)
            }
        }
        ("st_lineinterpolatepoint", [f]) => {
            let l = line()?;
            let f = real(f)?;
            if !(0.0..=1.).contains(&f) {
                return Err("invalid fraction".into());
            }
            let mut d = f * length(l);
            for edge in l.lines() {
                let a = edge.start.into();
                let b = edge.end.into();
                let n = dist(a, b);
                if d <= n {
                    return output(along(a, bearing(a, b).ok_or("undefined azimuth")?, d)?);
                }
                d -= n
            }
            output(P::from(*l.0.last().ok_or("empty line")?))
        }
        _ => Err(format!("unsupported geographic signature {name}")),
    }
}

#[test]
fn geographic_guest() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_X(ST_GEOGPOINT(361,2)), ST_Y(ST_GEOGPOINT(-56,-22)), ST_GEOHASH(ST_GEOGPOINT(-5.6,42.6),5), ST_AStext(ST_GEOGFROMTEXT('POINT (1 2)')), ST_NUMPOINTS(ST_MAKELINE(ST_GEOGPOINT(1,2),ST_GEOGPOINT(3,4)))")?;
    assert_eq!(
        r.rows,
        [vec![
            number(1.)?,
            number(-22.)?,
            Text("ezs42".into()),
            Text("POINT (1 2)".into()),
            Int(2)
        ]]
    );
    let r=db.query("SELECT ST_DISTANCE(ST_GEOGPOINT(179,0),ST_GEOGPOINT(-179,0)),ST_AZIMUTH(ST_GEOGPOINT(0,0),ST_GEOGPOINT(1,0)),ST_X(ST_LINEINTERPOLATEPOINT(ST_GEOGFROMTEXT('LINESTRING(0 0,20 0)'),0.5))")?;
    for (v, want) in r.rows[0].iter().zip([222390.16, TAU / 4., 10.]) {
        assert!((real(v)? - want).abs() < 0.01, "{v:?}")
    }
    Ok(())
}

// Gnomonic projection maps every minor geodesic arc within the
// selected open hemisphere to a straight segment. Longitude wrapping
// at the antimeridian does not split polygons in this coordinate system.
fn project(g: &G, origin: P, inverse: bool) -> ResultOf<G> {
    use geo::MapCoords;
    let (sy, cy) = origin.y().to_radians().sin_cos();
    g.try_map_coords(|c| {
        if inverse {
            let r = c.x.hypot(c.y);
            if r == 0. {
                return Ok(origin.0);
            }
            return along(origin, c.x.atan2(c.y), r.atan() * R).map(|p| p.0);
        }
        let (s, cx) = (c.x - origin.x()).to_radians().sin_cos();
        let (y, z) = c.y.to_radians().sin_cos();
        let den = sy * y + cy * z * cx;
        if den <= 1e-10 {
            return Err("geometry outside projection hemisphere".to_string());
        }
        Ok(geo::Coord {
            x: z * s / den,
            y: (cy * y - sy * z * cx) / den,
        })
    })
}
fn origin_for(a: &G, b: &G) -> ResultOf<P> {
    let mut v = [0.; 3];
    for c in a.coords_iter().chain(b.coords_iter()) {
        let (s, x) = c.x.to_radians().sin_cos();
        let (y, z) = c.y.to_radians().sin_cos();
        v[0] += x * z;
        v[1] += s * z;
        v[2] += y;
    }
    point(
        v[1].atan2(v[0]).to_degrees(),
        v[2].atan2(v[0].hypot(v[1])).to_degrees(),
    )
}
fn mixed_shapes(a: &G, b: &G) -> Option<(geo::MultiPolygon, geo::MultiLineString, bool)> {
    for (surface, curve, reverse) in [(a, b, true), (b, a, false)] {
        let polygon = match surface {
            G::Polygon(p) => geo::MultiPolygon(vec![p.clone()]),
            G::MultiPolygon(p) => p.clone(),
            _ => continue,
        };
        let lines = match curve {
            G::LineString(l) => geo::MultiLineString(vec![l.clone()]),
            G::MultiLineString(l) => l.clone(),
            _ => continue,
        };
        return Some((polygon, lines, reverse));
    }
    None
}
fn exterior_area(l: &LineString) -> f64 {
    let a = signed_area(l);
    if a < 0. { 2. * TAU * R * R + a } else { a }
}
// Sum signed changes in bearing around the query point. At its
// antipode the winding has the opposite sign.
fn ring_position(ring: &LineString, p: P) -> i8 {
    let mut winding = 0.;
    for edge in ring.lines() {
        let (a, b) = (P::from(edge.start), P::from(edge.end));
        let (ap, bp) = (dist(a, p), dist(b, p));
        if ap < 1e-7 || bp < 1e-7 {
            return 0;
        }
        if let (Some(x), Some(y)) = (bearing(p, a), bearing(p, b)) {
            let (s, c) = (x - y).sin_cos();
            if c < 0. && s.abs() < 1e-11 && ap + bp <= TAU * R / 2. {
                return 0;
            }
            winding += s.atan2(c);
        }
    }
    if winding.abs() > TAU / 2. && winding.signum() == signed_area(ring).signum() {
        1
    } else {
        -1
    }
}
fn polygon_position(polygon: &Polygon, p: P) -> i8 {
    let mut location = ring_position(polygon.exterior(), p);
    if signed_area(polygon.exterior()) < 0. {
        location = -location
    }
    if location == 1 {
        for hole in polygon.interiors() {
            let pos = ring_position(hole, p);
            if pos >= 0 {
                return -pos;
            }
        }
    }
    location
}
fn topology(name: &str, a: &G, b: &G) -> ResultOf<Value> {
    if let (G::Polygon(poly), G::Point(pt)) | (G::Point(pt), G::Polygon(poly)) = (a, b) {
        let location = polygon_position(poly, *pt);
        let first = matches!(a, G::Polygon(_));
        return match name {
            "st_contains" => Ok(Bool(first && location == 1)),
            "st_within" => Ok(Bool(!first && location == 1)),
            "st_covers" => Ok(Bool(first && location >= 0)),
            "st_coveredby" => Ok(Bool(!first && location >= 0)),
            "st_disjoint" => Ok(Bool(location < 0)),
            "st_touches" => Ok(Bool(location == 0)),
            "st_intersects" => Ok(Bool(location >= 0)),
            "st_equals" => Ok(Bool(false)),
            "st_intersection" if location >= 0 => output(*pt),
            "st_difference" if first => oriented_output(poly.clone()),
            "st_difference" if location < 0 => output(*pt),
            "st_union" if location >= 0 => oriented_output(poly.clone()),
            "st_union" => oriented_output(G::GeometryCollection(geo::GeometryCollection(vec![
                a.clone(),
                b.clone(),
            ]))),
            _ => output(G::GeometryCollection(geo::GeometryCollection(vec![]))),
        };
    }
    use geo::{BooleanOps, Relate};
    if let (G::Point(x), G::Point(y)) = (a, b) {
        return match name {
            "st_disjoint" => Ok(Bool(x != y)),
            "st_touches" => Ok(Bool(false)),
            "st_union" if x != y => output(geo::MultiPoint(vec![*x, *y])),
            "st_intersection" if x != y => output(G::GeometryCollection(
                geo::GeometryCollection::<f64>::default(),
            )),
            "st_difference" if x == y => output(G::GeometryCollection(geo::GeometryCollection::<
                f64,
            >::default())),
            "st_union" | "st_intersection" | "st_difference" => output(*x),
            _ => Ok(Bool(x == y)),
        };
    }
    let origin = origin_for(a, b)?;
    let a = project(a, origin, false)?;
    let b = project(b, origin, false)?;
    if matches!(name, "st_union" | "st_intersection" | "st_difference") {
        // Operations on a point reduce to membership and never need a
        // polygon overlay. A removed zero-dimensional feature does not
        // puncture the interior of a closed line or surface.
        if matches!(a, G::Point(_)) || matches!(b, G::Point(_)) {
            let (point, shape) = if matches!(a, G::Point(_)) {
                (&a, &b)
            } else {
                (&b, &a)
            };
            let inside = shape.relate(point).is_covers();
            let result = match name {
                "st_union" if inside => shape.clone(),
                "st_union" => G::GeometryCollection(geo::GeometryCollection(vec![
                    shape.clone(),
                    point.clone(),
                ])),
                "st_intersection" if inside => point.clone(),
                "st_difference" if !inside || !matches!(a, G::Point(_)) => a,
                _ => G::GeometryCollection(geo::GeometryCollection(vec![])),
            };
            return output(project(&result, origin, true)?);
        }
        if let Some((polygon, lines, reverse)) = mixed_shapes(&a, &b) {
            if reverse && name == "st_difference" {
                return output(project(&a, origin, true)?);
            }
            let mut clipped = polygon.clip(&lines, name != "st_intersection");
            let mut result = vec![];
            if name == "st_union" {
                result.extend(polygon.0.into_iter().map(G::Polygon))
            }
            result.extend(clipped.0.drain(..).map(G::LineString));
            let shape = if result.len() == 1 {
                result.remove(0)
            } else {
                G::GeometryCollection(geo::GeometryCollection(result))
            };
            return output(project(&shape, origin, true)?);
        }
        let polys = |g| match g {
            G::Polygon(p) => Ok(geo::MultiPolygon(vec![p])),
            G::MultiPolygon(p) => Ok(p),
            _ => Err("expected polygon operands"),
        };
        let a = polys(a)?;
        let b = polys(b)?;
        let mut out = match name {
            "st_union" => a.union(&b),
            "st_difference" => a.difference(&b),
            _ => a.intersection(&b),
        };
        let g = if out.0.len() == 1 {
            G::Polygon(out.0.remove(0))
        } else {
            G::MultiPolygon(out)
        };
        return output(project(&g, origin, true)?);
    }
    let m = a.relate(&b);
    Ok(Bool(match name {
        "st_equals" => m.is_equal_topo(),
        "st_touches" => m.is_touches(),
        "st_contains" => m.is_contains(),
        "st_within" => m.is_within(),
        "st_covers" => m.is_covers(),
        "st_coveredby" => m.is_coveredby(),
        "st_disjoint" => m.is_disjoint(),
        _ => m.is_intersects(),
    }))
}
fn ring_area(l: &LineString) -> f64 {
    signed_area(l).abs()
}
fn signed_area(l: &LineString) -> f64 {
    fn xyz(c: geo::Coord) -> [f64; 3] {
        let (s, x) = c.x.to_radians().sin_cos();
        let (y, z) = c.y.to_radians().sin_cos();
        [x * z, s * z, y]
    }
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let Some(&first) = l.0.first() else { return 0. };
    let a = xyz(first);
    l.lines()
        .map(|edge| {
            let b = xyz(edge.start);
            let c = xyz(edge.end);
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            2. * dot(a, cross).atan2(1. + dot(a, b) + dot(b, c) + dot(c, a))
        })
        .sum::<f64>()
        * R
        * R
}
fn nearest(line: &LineString, p: P) -> ResultOf<(f64, P, f64)> {
    let mut best = (f64::INFINITY, p, 0.);
    let mut offset = 0.;
    for edge in line.lines() {
        let a = edge.start.into();
        let b = edge.end.into();
        let n = dist(a, b);
        let az = bearing(a, b).unwrap_or_default();
        let d = dist(a, p) / R;
        let x = (d.sin() * (bearing(a, p).unwrap_or_default() - az).cos()).atan2(d.cos()) * R;
        let x = if x < 0. && dist(b, p) < dist(a, p) {
            n
        } else {
            x.clamp(0., n)
        };
        let q = if x == 0. {
            a
        } else if x == n {
            b
        } else {
            along(a, az, x)?
        };
        let distance = dist(p, q);
        if distance < best.0 {
            best = (distance, q, offset + x)
        }
        offset += n;
    }
    if offset == 0. {
        return Err("empty or zero-length line".into());
    }
    best.2 /= offset;
    Ok(best)
}
fn parts(g: &G, out: &mut Vec<G>) {
    match g {
        G::MultiPoint(v) => out.extend(v.0.iter().copied().map(G::Point)),
        G::MultiLineString(v) => out.extend(v.0.iter().cloned().map(G::LineString)),
        G::MultiPolygon(v) => out.extend(v.0.iter().cloned().map(G::Polygon)),
        G::GeometryCollection(v) => {
            for g in &v.0 {
                parts(g, out)
            }
        }
        _ if g.coords_count() != 0 => out.push(g.clone()),
        _ => {}
    }
}

#[test]
fn geographic_topology() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_CONTAINS(ST_GEOGFROMTEXT('POLYGON((179 -1,-179 -1,-179 1,179 1,179 -1))'),ST_GEOGPOINT(180,0)),ST_Numpoints(ST_BUFFER(ST_GEOGPOINT(0,0),100)), ST_ISCLOSED(ST_GEOGFROMTEXT('LINESTRING(0 0,1 1)'))")?;
    assert_eq!(r.rows, [vec![Bool(true), Int(33), Bool(false)]]);
    Ok(())
}

// Read either byte order independently for every member of a collection.
// Bound counts against the remaining payload before reserving storage.
struct Wkb<'a>(&'a [u8], bool);
impl Wkb<'_> {
    fn take<const N: usize>(&mut self) -> ResultOf<[u8; N]> {
        let (head, rest) = self.0.split_at_checked(N).ok_or("short WKB")?;
        self.0 = rest;
        let mut out = [0; N];
        out.copy_from_slice(head);
        if !self.1 {
            out.reverse()
        }
        Ok(out)
    }
    fn u32(&mut self) -> ResultOf<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn count(&mut self, min: usize) -> ResultOf<usize> {
        let n = self.u32()? as usize;
        if n > self.0.len() / min {
            return Err("invalid WKB count".into());
        }
        Ok(n)
    }
    fn coord(&mut self) -> ResultOf<geo::Coord> {
        let x = f64::from_le_bytes(self.take()?);
        let y = f64::from_le_bytes(self.take()?);
        Ok(point(x, y)?.0)
    }
    fn line(&mut self) -> ResultOf<LineString> {
        Ok(LineString(
            (0..self.count(16)?)
                .map(|_| self.coord())
                .collect::<ResultOf<_>>()?,
        ))
    }
    fn geometry(&mut self, depth: u8) -> ResultOf<G> {
        if depth > 32 {
            return Err("WKB nesting limit".into());
        }
        self.1 = match self.take::<1>()? {
            [1] => true,
            [0] => false,
            _ => return Err("invalid WKB byte order".into()),
        };
        let tag = self.u32()?;
        Ok(match tag {
            1 => G::Point(P::from(self.coord()?)),
            2 => G::LineString(self.line()?),
            3 => {
                let n = self.count(4)?;
                let outer = if n == 0 {
                    LineString(vec![])
                } else {
                    self.line()?
                };
                let holes = (1..n).map(|_| self.line()).collect::<ResultOf<_>>()?;
                G::Polygon(Polygon::new(outer, holes))
            }
            4..=7 => {
                let mut points = vec![];
                let mut lines = vec![];
                let mut polys = vec![];
                let mut all = vec![];
                for _ in 0..self.count(5)? {
                    match (tag, self.geometry(depth + 1)?) {
                        (4, G::Point(p)) => points.push(p),
                        (5, G::LineString(l)) => lines.push(l),
                        (6, G::Polygon(p)) => polys.push(p),
                        (7, g) => all.push(g),
                        _ => return Err("invalid WKB collection member".into()),
                    }
                }
                match tag {
                    4 => G::MultiPoint(geo::MultiPoint(points)),
                    5 => G::MultiLineString(geo::MultiLineString(lines)),
                    6 => G::MultiPolygon(geo::MultiPolygon(polys)),
                    _ => G::GeometryCollection(geo::GeometryCollection(all)),
                }
            }
            _ => return Err("expected two-dimensional WKB".into()),
        })
    }
}
fn binary_options(bytes: &[u8], opts: &[Value]) -> ResultOf<Value> {
    if opts.iter().all(|v| v == &Bool(false)) {
        return binary_geometry(bytes);
    }
    if opts.first() == Some(&Bool(true)) {
        if opts.iter().skip(1).any(|v| v == &Bool(true)) {
            return Err("incompatible geography options".into());
        }
        return oriented_output(decode_binary(bytes)?);
    }
    let g = read(&binary_geometry(bytes)?)?;
    output(normalize_edges(
        g,
        opts.get(1) == Some(&Bool(true)),
        opts.get(2) == Some(&Bool(true)),
        &mut 200_000,
    )?)
}
fn binary_geometry(bytes: &[u8]) -> ResultOf<Value> {
    output(decode_binary(bytes)?)
}
fn decode_binary(bytes: &[u8]) -> ResultOf<G> {
    if bytes.len() > 1 << 22 {
        return Err("WKB too large".into());
    }
    let mut r = Wkb(bytes, true);
    let g = r.geometry(0)?;
    if !r.0.is_empty() {
        return Err("trailing WKB bytes".into());
    }
    Ok(g)
}
fn write_binary(g: &G, out: &mut Vec<u8>) -> ResultOf<()> {
    fn word(out: &mut Vec<u8>, n: usize) {
        out.extend((n as u32).to_le_bytes())
    }
    fn write_coord(out: &mut Vec<u8>, c: geo::Coord) {
        out.extend(c.x.to_le_bytes());
        out.extend(c.y.to_le_bytes())
    }
    fn write_line(out: &mut Vec<u8>, l: &LineString) {
        word(out, l.0.len());
        for &c in &l.0 {
            write_coord(out, c)
        }
    }
    out.push(1);
    match g {
        G::Point(p) => {
            word(out, 1);
            write_coord(out, p.0)
        }
        G::LineString(l) => {
            word(out, 2);
            write_line(out, l)
        }
        G::Polygon(p) => {
            word(out, 3);
            if p.exterior().0.is_empty() {
                word(out, 0)
            } else {
                word(out, 1 + p.interiors().len());
                write_line(out, p.exterior());
                for ring in p.interiors() {
                    write_line(out, ring)
                }
            }
        }
        G::GeometryCollection(c) => {
            word(out, 7);
            word(out, c.0.len());
            for member in &c.0 {
                write_binary(member, out)?
            }
        }
        _ => {
            let tag = match g {
                G::MultiPoint(_) => 4,
                G::MultiLineString(_) => 5,
                G::MultiPolygon(_) => 6,
                _ => return Err("unsupported WKB geometry".into()),
            };
            let mut all = vec![];
            parts(g, &mut all);
            word(out, tag);
            word(out, all.len());
            for member in &all {
                write_binary(member, out)?
            }
        }
    }
    Ok(())
}
#[test]
fn geographic_binary_roundtrip() -> ResultOf<()> {
    for s in [
        "POINT(-1.25 3.5)",
        "MULTIPOINT((1 2),(3 4))",
        "LINESTRING(179 0,-179 0)",
        "POLYGON((0 0,1 0,1 1,0 0))",
        "GEOMETRYCOLLECTION(POINT(0 1),LINESTRING(0 0,1 1))",
    ] {
        let g = parse(s)?;
        let mut buf = vec![];
        write_binary(&g, &mut buf)?;
        assert_eq!(binary_geometry(&buf)?, output(g)?);
        for n in 0..buf.len() {
            assert!(binary_geometry(&buf[..n]).is_err())
        }
    }
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_X(ST_GEOGFROMWKB('00000000013FF00000000000004000000000000000')),ST_Y(ST_GEOGFROMWKB(ST_ASBINARY(ST_GEOGPOINT(3,4))))")?;
    assert_eq!(r.rows, [vec![number(1.)?, number(4.)?]]);
    Ok(())
}

fn combine(values: &[Value]) -> ResultOf<Value> {
    let mut gs = vec![];
    for v in values {
        if v != &Null {
            parts(&read(v)?, &mut gs)
        }
    }
    if gs.is_empty() {
        return output(G::GeometryCollection(geo::GeometryCollection(vec![])));
    }
    if gs.iter().all(|g| matches!(g, G::Point(_))) {
        let mut pts = gs
            .into_iter()
            .map(|g| single(&g))
            .collect::<ResultOf<Vec<_>>>()?;
        pts.sort_unstable_by(|a, b| a.x().total_cmp(&b.x()).then(a.y().total_cmp(&b.y())));
        pts.dedup();
        if pts.len() == 1 {
            return output(pts[0]);
        }
        return output(geo::MultiPoint(pts));
    }
    // Balanced overlay keeps a long list of disjoint regions shallow.
    while gs.len() > 1 {
        let mut next = Vec::with_capacity(gs.len().div_ceil(2));
        let mut it = gs.into_iter();
        while let Some(a) = it.next() {
            next.push(if let Some(b) = it.next() {
                read(&topology("st_union", &a, &b)?)?
            } else {
                a
            });
        }
        gs = next;
    }
    output(gs.remove(0))
}

pub(super) fn aggregate(name: &str, items: &Value) -> ResultOf<Value> {
    let Array(values) = items else {
        return Ok(Null);
    };
    if name == "st_union_agg" {
        return combine(values);
    }
    let mut all = vec![];
    for v in values {
        parts(&read(v)?, &mut all)
    }
    if all.is_empty() {
        return Ok(Null);
    }
    let g = G::GeometryCollection(geo::GeometryCollection(all));
    if name == "st_extent" {
        return eval("st_boundingbox", &[output(g)?]);
    }
    center(&g)
}
fn center(g: &G) -> ResultOf<Value> {
    if g.coords_count() == 0 {
        return Ok(Null);
    }
    let mut flat = vec![];
    parts(g, &mut flat);
    // An identity centroid must preserve the input coordinates exactly.
    if let [G::Point(p)] = flat.as_slice() {
        return output(*p);
    }
    let o = origin_for(g, g)?;
    if flat.iter().all(|x| matches!(x, G::Point(_))) {
        return output(o);
    }
    let local = project(g, o, false)?;
    let c = local.centroid().ok_or("undefined centroid")?;
    output(project(&G::Point(c), o, true)?)
}
fn locate(l: &LineString, f: f64) -> ResultOf<P> {
    if !(0.0..=1.).contains(&f) {
        return Err("fraction outside [0,1]".into());
    }
    let mut d = f * length(l);
    for edge in l.lines() {
        let a = edge.start.into();
        let b = edge.end.into();
        let n = dist(a, b);
        if d == 0. {
            return Ok(a);
        }
        if d == n {
            return Ok(b);
        }
        if d < n {
            return along(a, bearing(a, b).ok_or("undefined azimuth")?, d);
        }
        d -= n
    }
    Ok(P::from(*l.0.last().ok_or("empty line")?))
}
fn sliced(l: &LineString, start: f64, end: f64) -> ResultOf<Value> {
    if start > end {
        return Err("reversed substring bounds".into());
    }
    let a = locate(l, start)?;
    if start == end {
        return output(a);
    }
    let b = locate(l, end)?;
    let mut line = vec![a.0];
    let mut d = 0.;
    let len = length(l);
    for e in l.lines() {
        d += dist(e.start.into(), e.end.into());
        if d > start * len && d < end * len {
            line.push(e.end)
        }
    }
    line.push(b.0);
    output(LineString(line))
}
fn closest_to(p: P, g: &G) -> ResultOf<(f64, P)> {
    let line_point = |line: &LineString| -> ResultOf<_> {
        let (distance, point, _) = nearest(line, p)?;
        Ok((distance, point))
    };
    let nearer = |best: (f64, P), candidate: (f64, P)| {
        if candidate.0 < best.0 {
            candidate
        } else {
            best
        }
    };
    match g {
        G::Point(q) => Ok((dist(p, *q), *q)),
        G::LineString(l) => line_point(l),
        G::Polygon(poly) => {
            if topology("st_covers", g, &G::Point(p))? == Bool(true) {
                return Ok((0., p));
            }
            let mut best = line_point(poly.exterior())?;
            for hole in poly.interiors() {
                best = nearer(best, line_point(hole)?);
            }
            Ok(best)
        }
        G::MultiPoint(_) | G::MultiLineString(_) | G::MultiPolygon(_) | G::GeometryCollection(_) => {
            let mut flat = vec![];
            parts(g, &mut flat);
            let mut best = (f64::INFINITY, p);
            for member in flat.into_iter().filter(|member| member.coords_count() != 0) {
                best = nearer(best, closest_to(p, &member)?);
            }
            Ok(best)
        }
        _ => Err("unsupported closest-point geometry".into()),
    }
}
fn distance_to(p: P, g: &G) -> ResultOf<f64> {
    Ok(closest_to(p, g)?.0)
}

#[test]
fn closest_point_on_polygons_and_collections() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        "WITH t AS (
            SELECT ST_GEOGFROMTEXT('POLYGON((-1 -1,1 -1,1 1,-1 1,-1 -1))') AS polygon,
              ST_GEOGFROMTEXT('MULTIPOINT((2 0),(5 0))') AS points,
              ST_GEOGPOINT(0,0) AS origin,
              ST_GEOGFROMKML('<MultiGeometry></MultiGeometry>') AS empty_geog
        )
        SELECT ST_EQUALS(ST_CLOSESTPOINT(polygon, origin), origin),
          ST_X(ST_CLOSESTPOINT(points, origin)),
          ST_CLOSESTPOINT(origin, empty_geog) IS NULL,
          ST_CLOSESTPOINT(empty_geog, origin) IS NULL
        FROM t",
    )?;
    assert_eq!(r.rows, [vec![Bool(true), number(2.)?, Bool(true), Bool(true)]]);
    Ok(())
}

#[test]
fn closest_point_in_polygon_hole() -> ResultOf<()> {
    let g = parse("POLYGON((-5 -5,5 -5,5 5,-5 5,-5 -5),(-1 -2,-1 2,3 2,3 -2,-1 -2))")?;
    let (distance, nearest) = closest_to(point(0., 0.)?, &g)?;
    assert!((111_000.0..112_000.0).contains(&distance));
    assert!((nearest.x() + 1.).abs() < 1e-9);
    assert!(nearest.y().abs() < 1e-9);
    Ok(())
}

#[test]
fn closest_point_collection_skips_empty_members_and_keeps_tie_order() -> ResultOf<()> {
    let origin = point(0., 0.)?;
    let west = point(-1., 0.)?;
    let east = point(1., 0.)?;
    let far = point(5., 0.)?;
    let empty = G::MultiLineString(geo::MultiLineString(vec![LineString(vec![])]));
    for (first, second) in [(west, east), (east, west)] {
        let group = G::GeometryCollection(geo::GeometryCollection(vec![
            G::Point(far),
            empty.clone(),
            G::Point(first),
            G::Point(second),
        ]));
        assert_eq!(closest_to(origin, &group)?.1, first);
    }
    let unsupported = G::Line(geo::Line::new(west.0, east.0));
    assert!(closest_to(origin, &unsupported).is_err());
    Ok(())
}

fn metric(name: &str, a: &G, b: &G, directed: bool) -> ResultOf<f64> {
    if a.coords_count().saturating_mul(b.coords_count()) > 2_000_000 {
        return Err("geographic comparison budget exceeded".into());
    }
    if name == "st_maxdistance" {
        let mut d = 0.0_f64;
        for x in a.coords_iter() {
            for y in b.coords_iter() {
                d = d.max(dist(x.into(), y.into()))
            }
        }
        return Ok(d);
    }
    let hausdorff = name.starts_with("st_hausdorff");
    if !hausdorff
        && !matches!(a, G::Point(_))
        && !matches!(b, G::Point(_))
        && topology("st_intersects", a, b)? == Bool(true)
    {
        return Ok(0.);
    }
    let mut d = if hausdorff { 0.0 } else { f64::INFINITY };
    for (u, v) in [(a, b), (b, a)] {
        for c in u.coords_iter() {
            let n = distance_to(c.into(), v)?;
            d = if hausdorff { d.max(n) } else { d.min(n) }
        }
        if directed {
            break;
        }
    }
    Ok(d)
}
#[test]
fn geographic_groups() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_X(ST_CENTROID_AGG(ST_GEOGPOINT(x,0))),ST_NUMGEOMETRIES(ST_UNION_AGG(ST_GEOGPOINT(x,0))) FROM UNNEST([-10,10,-10,10]) x")?;
    assert_eq!(r.rows, [vec![number(0.)?, Int(2)]]);
    let r=db.query("SELECT ST_NUMPOINTS(ST_LINESUBSTRING(ST_GEOGFROMTEXT('LINESTRING(0 0,10 0,20 0)'),0.25,0.75)),ST_DWITHIN(ST_GEOGPOINT(10,0),ST_GEOGFROMTEXT('LINESTRING(0 0,20 0)'),1)")?;
    assert_eq!(r.rows, [vec![Int(3), Bool(true)]]);
    Ok(())
}

// Expand density-connected core points once per partition. The queue
// carries row indices rather than a quadratic adjacency matrix.
pub(super) fn clusters(func: &Aggregate, rows: &[Row], db: &Execution<'_>) -> ResultOf<Vec<Value>> {
    let [expr, epsilon, min_points] = func.args.as_slice() else {
        return Err("invalid clustering arguments".into());
    };
    let Some(first) = rows.first() else {
        return Ok(vec![]);
    };
    let radius = real(&epsilon.eval(first, db)?)?;
    let Int(min_points) = min_points.eval(first, db)? else {
        return Err("expected cluster size".into());
    };
    if min_points < 0 || radius < 0. {
        return Err("negative clustering parameter".into());
    }
    db.bytes(
        rows.len()
            .saturating_mul(std::mem::size_of::<G>() + std::mem::size_of::<Value>() + 32),
    )?;
    let mut values = Vec::with_capacity(rows.len());
    for row in rows {
        let v = expr.eval(row, db)?;
        values.push(if v == Null { None } else { Some(read(&v)?) });
    }
    let neighbors = |i: usize| -> ResultOf<Vec<usize>> {
        let mut group = vec![];
        if let Some(a) = &values[i] {
            let size = a.coords_count();
            if size != 0 {
                for (j, b) in values.iter().enumerate() {
                    let Some(b) = b else { continue };
                    db.work(size.saturating_mul(b.coords_count()).max(1))?;
                    if b.coords_count() != 0 && metric("st_distance", a, b, false)? <= radius {
                        group.push(j)
                    }
                }
            }
        }
        Ok(group)
    };
    let mut labels = vec![Null; values.len()];
    let mut seen = vec![false; values.len()];
    let mut id = 0;
    for i in 0..values.len() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        let group = neighbors(i)?;
        if group.is_empty() || group.len() < min_points as usize {
            continue;
        }
        let mut queue = std::collections::VecDeque::new();
        for j in group {
            if labels[j] == Null {
                labels[j] = Int(id);
                queue.push_back(j)
            }
        }
        while let Some(next) = queue.pop_front() {
            if seen[next] {
                continue;
            }
            seen[next] = true;
            let group = neighbors(next)?;
            if group.len() >= min_points as usize {
                for j in group {
                    if labels[j] == Null {
                        labels[j] = Int(id);
                        queue.push_back(j)
                    }
                }
            }
        }
        id += 1;
    }
    Ok(labels)
}
#[test]
fn geographic_clusters() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_CLUSTERDBSCAN(ST_GEOGPOINT(x,0),120000,3) OVER() FROM UNNEST([0,1,2,10,11,12,100]) x WITH OFFSET i ORDER BY i")?;
    assert_eq!(
        r.rows,
        [
            vec![Int(0)],
            vec![Int(0)],
            vec![Int(0)],
            vec![Int(1)],
            vec![Int(1)],
            vec![Int(1)],
            vec![Null]
        ]
    );
    Ok(())
}

fn kml(g: &G) -> ResultOf<String> {
    fn coords(l: &LineString) -> String {
        l.0.iter()
            .map(|p| format!("{},{}", p.x, p.y))
            .collect::<Vec<_>>()
            .join(" ")
    }
    fn ring(l: &LineString) -> String {
        format!(
            "<LinearRing><coordinates>{}</coordinates></LinearRing>",
            coords(l)
        )
    }
    Ok(match g {
        G::Point(p) => format!(
            "<Point><coordinates>{},{}</coordinates></Point>",
            p.x(),
            p.y()
        ),
        G::LineString(l) => format!(
            "<LineString><coordinates>{}</coordinates></LineString>",
            coords(l)
        ),
        G::Polygon(p) => {
            let mut s = format!(
                "<Polygon><outerBoundaryIs>{}</outerBoundaryIs>",
                ring(p.exterior())
            );
            for hole in p.interiors() {
                s.push_str(&format!(
                    "<innerBoundaryIs>{}</innerBoundaryIs>",
                    ring(hole)
                ))
            }
            s.push_str("</Polygon>");
            s
        }
        _ => {
            let mut children = vec![];
            parts(g, &mut children);
            let mut s = String::from("<MultiGeometry>");
            for c in children {
                s.push_str(&kml(&c)?)
            }
            s.push_str("</MultiGeometry>");
            s
        }
    })
}
fn from_kml(src: &str) -> ResultOf<Value> {
    if src.len() > 1 << 22 {
        return Err("KML size limit".into());
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 200_000,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(src, options).map_err(|e| e.to_string())?;
    output(kml_element(doc.root_element(), 0)?)
}

type Kml<'a> = roxmltree::Node<'a, 'a>;

fn kml_children<'a>(node: Kml<'a>) -> ResultOf<Vec<Kml<'a>>> {
    let mut children = Vec::new();
    for child in node.children() {
        if child.is_element() {
            if child.tag_name().namespace() != node.tag_name().namespace() {
                return Err("invalid KML namespace".into());
            }
            children.push(child);
        } else if child.is_text() && !child.text().unwrap_or_default().trim().is_empty() {
            return Err("unexpected KML text".into());
        }
    }
    Ok(children)
}

fn kml_only<'a>(node: Kml<'a>, tag: &str) -> ResultOf<Kml<'a>> {
    match kml_children(node)?.as_slice() {
        [n] if n.tag_name().name() == tag => Ok(*n),
        _ => Err(format!("expected one KML {tag}")),
    }
}

fn kml_coordinates(node: Kml<'_>) -> ResultOf<LineString> {
    let coords = kml_only(node, "coordinates")?;
    if coords.children().any(|child| child.is_element()) {
        return Err("invalid coordinate element".into());
    }
    let text = coords
        .children()
        .filter(|c| c.is_text())
        .filter_map(|c| c.text())
        .collect::<String>();
    let mut points = Vec::new();
    for tuple in text.split_whitespace() {
        let mut values = tuple.split(',');
        let mut read = || {
            values
                .next()
                .ok_or("missing KML coordinate")?
                .parse::<f64>()
                .map_err(|e| e.to_string())
        };
        points.push(point(read()?, read()?)?.0);
        if let Some(altitude) = values.next()
            && !altitude.parse::<f64>().is_ok_and(f64::is_finite)
        {
            return Err("invalid KML altitude".into());
        }
        if values.next().is_some() {
            return Err("extra KML ordinate".into());
        }
    }
    Ok(LineString(points))
}

fn kml_element(node: Kml<'_>, depth: usize) -> ResultOf<G> {
    if depth >= 32 {
        return Err("KML nesting limit".into());
    }
    if !matches!(
        node.tag_name().namespace(),
        None | Some("http://www.opengis.net/kml/2.2" | "http://earth.google.com/kml/2.1")
    ) {
        return Err("unsupported KML namespace".into());
    }
    match node.tag_name().name() {
        "MultiGeometry" => Ok(G::GeometryCollection(geo::GeometryCollection(
            kml_children(node)?
                .into_iter()
                .map(|n| kml_element(n, depth + 1))
                .collect::<ResultOf<_>>()?,
        ))),
        "Point" => match kml_coordinates(node)?.0.as_slice() {
            [p] => Ok(G::Point(P::from(*p))),
            _ => Err("expected one KML point".into()),
        },
        "LineString" => {
            let line = kml_coordinates(node)?;
            if line.0.len() < 2 {
                return Err("short KML line".into());
            }
            Ok(G::LineString(line))
        }
        "Polygon" => {
            let mut exterior = None;
            let mut holes = Vec::new();
            for child in kml_children(node)? {
                let ring = kml_coordinates(kml_only(child, "LinearRing")?)?;
                if ring.0.len() < 4 || !ring.is_closed() {
                    return Err("invalid KML polygon ring".into());
                }
                match child.tag_name().name() {
                    "outerBoundaryIs" if exterior.is_none() => exterior = Some(ring),
                    "innerBoundaryIs" => holes.push(ring),
                    _ => return Err("invalid polygon boundary".into()),
                }
            }
            Ok(G::Polygon(Polygon::new(
                exterior.ok_or("missing polygon exterior")?,
                holes,
            )))
        }
        _ => Err("expected a KML geometry".into()),
    }
}
fn boundary(g: &G) -> ResultOf<Value> {
    let mut all = vec![];
    parts(g, &mut all);
    let mut points = vec![];
    let mut lines = vec![];
    for part in all {
        match part {
            G::LineString(l) if !l.is_closed() && !l.0.is_empty() => {
                for p in [l.0[0], *l.0.last().unwrap()] {
                    let p = P::from(p);
                    if let Some(i) = points.iter().position(|x| *x == p) {
                        points.swap_remove(i);
                    } else {
                        points.push(p)
                    }
                }
            }
            G::Polygon(p) => {
                lines.push(p.exterior().clone());
                lines.extend(p.interiors().iter().cloned())
            }
            _ => {}
        }
    }
    if points.is_empty() && lines.len() == 1 {
        return output(lines.remove(0));
    }
    if points.is_empty() && lines.is_empty() {
        return output(G::GeometryCollection(geo::GeometryCollection(vec![])));
    }
    if lines.is_empty() {
        return output(geo::MultiPoint(points));
    }
    if points.is_empty() {
        return output(geo::MultiLineString(lines));
    }
    output(G::GeometryCollection(geo::GeometryCollection(vec![
        G::MultiPoint(geo::MultiPoint(points)),
        G::MultiLineString(geo::MultiLineString(lines)),
    ])))
}
fn covering(g: &G, opts: &[Value]) -> ResultOf<Value> {
    use s2::{cap::Cap, latlng::LatLng, point::Point as SP, region::RegionCoverer};
    let mut args = [0, 30, 8];
    for (slot, v) in args.iter_mut().zip(opts) {
        let Int(i) = v else {
            return Err("invalid cell option".into());
        };
        *slot = *i
    }
    let [lo, hi, max] = args;
    let buffer = opts.get(3).map(real).transpose()?.unwrap_or_default();
    if !(0..=30).contains(&lo)
        || !(lo..=30).contains(&hi)
        || !(1..=4096).contains(&max)
        || buffer < 0.
    {
        return Err("invalid S2 covering".into());
    }
    if g.coords_count() == 0 {
        return Ok(Array(vec![]));
    }
    let p = origin_for(g, g)?;
    let radius = buffer
        + g.coords_iter()
            .map(|x| dist(p, x.into()))
            .fold(0., f64::max);
    if radius > TAU * R / 4. || radius / R * 2f64.powi(lo as i32) > 128. {
        return Err("S2 cover exceeds budget".into());
    }
    let area = TAU * (1. - (radius / R).cos());
    let cap = Cap::from_center_area(&SP::from(LatLng::from_degrees(p.y(), p.x())), area);
    let rc = RegionCoverer {
        min_level: lo as u8,
        max_level: hi as u8,
        level_mod: 1,
        max_cells: max as usize,
    };
    Ok(Array(
        rc.covering(&cap)
            .0
            .into_iter()
            .map(|id| Int(id.0 as i64))
            .collect(),
    ))
}

#[test]
fn geographic_formats() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_X(ST_GEOGFROMKML(ST_ASKML(ST_GEOGPOINT(2,4)))),ST_NUMPOINTS(ST_BOUNDARY(ST_GEOGFROMTEXT('LINESTRING(0 0,1 1,2 2)'))),ST_INTERSECTSBOX(ST_GEOGPOINT(-179,2),175,-5,190,5)")?;
    assert_eq!(r.rows, [vec![number(2.)?, Int(2), Bool(true)]]);
    Ok(())
}

pub(super) fn neighbor(
    out: &mut Value,
    v: Value,
    left: Value,
    right: Value,
    k: Value,
    db: &Execution<'_>,
) -> ResultOf<()> {
    let Int(k) = k else {
        return Err("invalid neighbor count".into());
    };
    if k < 0 {
        return Err("negative neighbor count".into());
    }
    if left == Null || right == Null {
        return Ok(());
    }
    let a = read(&left)?;
    let b = read(&right)?;
    if a.coords_count() == 0 || b.coords_count() == 0 {
        return Ok(());
    }
    db.work(a.coords_count().saturating_mul(b.coords_count()))?;
    let d = number(metric("st_distance", &a, &b, false)?)?;
    if *out == Null {
        *out = Array(vec![])
    }
    let Array(items) = out else {
        return Err("invalid neighbor state".into());
    };
    let pos = items.partition_point(|item| matches!(item,Struct(fields) if fields[1].1<=d));
    if pos < k as usize {
        db.work(items.len() - pos)?;
        let item = Struct(vec![("neighbor".into(), v), ("distance".into(), d)]);
        db.payload(&item)?;
        items.insert(pos, item);
        items.truncate(k as usize)
    }
    Ok(())
}
#[test]
fn geographic_neighbors() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_NEAREST_NEIGHBORS(x,ST_GEOGPOINT(x,0),ST_GEOGPOINT(1,0),2) FROM UNNEST([5,2,1]) x")?;
    let Array(items) = &r.rows[0][0] else {
        panic!()
    };
    assert_eq!(items.len(), 2);
    for (i, item) in items.iter().enumerate() {
        let Struct(v) = item else { panic!() };
        assert_eq!(v[0].1, Int(i as i64 + 1))
    }
    Ok(())
}

#[test]
fn geographic_catalog_and_predicates() -> ResultOf<()> {
    let mut db = Database::new(vec![Table {
        name: "places".into(),
        columns: vec![("p".into(), Type::Geography)],
        rows: vec![vec![from_text("POINT (1 2)")?]],
    }])?;
    let r=db.query("SELECT ST_X(ST_CENTROID(p)),ST_Y(p),ST_ISCLOSED(p),ST_GEOMETRYTYPE(p),ST_DIMENSION(p),ST_ISEMPTY(ST_BOUNDARY(p)) FROM places")?;
    assert_eq!(
        r.rows,
        [vec![
            number(1.)?,
            number(2.)?,
            Bool(true),
            Text("ST_Point".into()),
            Int(0),
            Bool(true)
        ]]
    );
    let r=db.query("WITH t AS (SELECT ST_GEOGFROMTEXT('POLYGON ((0 0,4 0,4 4,0 4,0 0))') AS g,ST_GEOGPOINT(1,2) AS p)
        SELECT ST_INTERSECTS(g,p),ST_COVERS(g,p),ST_COVEREDBY(p,g),ST_WITHIN(p,g),ST_TOUCHES(p,g),ST_DISJOINT(p,g),ST_EQUALS(p,p),ST_INTERSECTSBOX(p,0,0,2,3),ST_ISCOLLECTION(g),ST_AREA(g)>0,ST_PERIMETER(g)>0,ST_ISRING(ST_EXTERIORRING(g)),ARRAY_LENGTH(ST_INTERIORRINGS(g)) FROM t")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(false),
            Bool(true),
            Bool(true),
            Bool(false),
            Bool(true),
            Bool(true),
            Bool(true),
            Int(0)
        ]]
    );
    Ok(())
}

#[test]
fn geographic_line_metrics() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT ST_GEOGFROMTEXT('LINESTRING(0 0,2 0,4 0)') g,ST_GEOGPOINT(2,1) p)
        SELECT ST_X(ST_STARTPOINT(g)),ST_X(ST_ENDPOINT(g)),ST_X(ST_POINTN(g,-2)),ST_LENGTH(g),ST_LINELOCATEPOINT(g,p),ST_X(ST_CLOSESTPOINT(g,p)),ST_MAXDISTANCE(g,p),ST_HAUSDORFFDISTANCE(g,g),ST_HAUSDORFFDWITHIN(g,g,1),ST_NUMPOINTS(ST_SIMPLIFY(g,100)),ARRAY_LENGTH(ST_DUMPPOINTS(g)),ST_DISTANCE(g,p) FROM t")?;
    let v = &r.rows[0];
    for (i, want) in [
        (0, 0.),
        (1, 4.),
        (2, 2.),
        (3, 444780.32),
        (4, 0.5),
        (5, 2.),
        (7, 0.),
        (11, 111195.08),
    ] {
        assert!((real(&v[i])? - want).abs() < 0.05, "{i} {:?}", v[i]);
    }
    assert_eq!(&v[8..11], &[Bool(true), Int(2), Int(3)]);
    Ok(())
}
#[test]
fn geographic_cover_and_encodings() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT ST_GEOGPOINT(1,2) p)
        SELECT ST_EQUALS(p,ST_GEOGFROM(ST_ASBINARY(p))),ST_EQUALS(p,ST_GEOGFROMGEOJSON(ST_ASGEOJSON(p))),ST_DWITHIN(p,ST_GEOGPOINTFROMGEOHASH(ST_GEOHASH(p,12)),1), ST_EQUALS(p,ST_SNAPTOGRID(p,0.1)), S2_CELLIDFROMPOINT(p)!=0, ARRAY_LENGTH(S2_COVERINGCELLIDS(p))>0, ST_AREA(ST_BUFFERWITHTOLERANCE(p,100,1))>0, ST_ANGLE(ST_GEOGPOINT(1,3),p,ST_GEOGPOINT(2,2))>0 FROM t")?;
    assert_eq!(r.rows, [vec![Bool(true); 8]]);
    Ok(())
}

#[test]
fn geographic_polygon_operations() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH t AS (SELECT ST_GEOGFROMTEXT('LINESTRING (0 0,4 0,4 4,0 4,0 0)') AS ring),
        p AS (SELECT ST_MAKEPOLYGON(ring) a,ST_MAKEPOLYGONORIENTED([ring]) b FROM t)
        SELECT ST_EQUALS(a,b),ST_AREA(ST_UNION(a,b))>0,ST_AREA(ST_INTERSECTION(a,b))>0,ST_ISEMPTY(ST_DIFFERENCE(a,b)), ST_AREA(ST_UNARYUNION(a))>0,
        ST_AREA(ST_CONVEXHULL(a))>0,ARRAY_LENGTH(ST_DUMP(a)),ST_BOUNDINGBOX(a).xmax FROM p")?;
    assert_eq!(
        r.rows,
        [vec![
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Bool(true),
            Int(1),
            number(4.)?
        ]]
    );
    let r = db.query("SELECT ST_EXTENT(ST_GEOGPOINT(x,2)).xmax FROM UNNEST([0,1,2,3]) x")?;
    assert_eq!(r.rows, [vec![number(3.)?]]);
    Ok(())
}

#[test]
fn geographic_nonpoint_buffer() -> ResultOf<()> {
    // One degree near the equator spans 111.195 km. Removing 100 m
    // on each side leaves roughly 12,320 square km.
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_CONTAINS(ST_BUFFER(ST_GEOGFROMTEXT('LINESTRING(179.99 0,-179.99 0)'),100),ST_GEOGPOINT(180,0)), ST_AREA(ST_BUFFERWITHTOLERANCE(ST_GEOGFROMTEXT('POLYGON((0 0,1 0,1 1,0 1,0 0))'),-100,1)) BETWEEN 1.231e10 AND 1.233e10,ST_ISEMPTY(ST_BUFFER(ST_GEOGFROMTEXT('LINESTRING(0 0,1 1)'),-10))")?;
    assert_eq!(r.rows, [vec![Bool(true); 3]]);
    Ok(())
}
#[test]
fn geographic_kml_collections() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_NUMGEOMETRIES(ST_GEOGFROMKML(ST_ASKML(ST_GEOGFROMTEXT('MULTIPOINT((2 3),(4 5))')))),ST_ISEMPTY(ST_GEOGFROMKML('<MultiGeometry></MultiGeometry>'))")?;
    assert_eq!(r.rows, [vec![Int(2), Bool(true)]]);
    for bad in [
        "<MultiGeometry>",
        "<MultiGeometry></MultiGeometry>extra",
        &"<MultiGeometry>".repeat(33),
    ] {
        assert!(from_kml(bad).is_err())
    }
    Ok(())
}

#[test]
fn geographic_planar_and_repaired_edges() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        r#"SELECT ST_NUMPOINTS(ST_GEOGFROMTEXT('LINESTRING(0 60,10 60)',planar=>true))>2,
      ST_NUMPOINTS(ST_GEOGFROMGEOJSON('{"type":"LineString","coordinates":[[0,60],[10,60]]}'))>2,
      ST_NUMGEOMETRIES(ST_GEOGFROMTEXT('POLYGON((0 0,1 1,1 0,0 1,0 0))',make_valid=>true))"#,
    )?;
    assert_eq!(r.rows, [vec![Bool(true), Bool(true), Int(2)]]);
    Ok(())
}

#[test]
fn geographic_mixed_overlay() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("WITH s AS (SELECT ST_GEOGFROMTEXT('POLYGON((-1 -1,1 -1,1 1,-1 1,-1 -1))') p,ST_GEOGFROMTEXT('LINESTRING(-2 0,2 0)') l,ST_GEOGPOINT(0,0) q) SELECT ST_LENGTH(ST_INTERSECTION(p,l)) BETWEEN 222000 AND 223000,ST_NUMGEOMETRIES(ST_DIFFERENCE(l,p)),ST_ISEMPTY(ST_DIFFERENCE(q,p)),ST_NUMGEOMETRIES(ST_UNION(q,p)),ST_NUMPOINTS(ST_GEOGFROMWKB(ST_ASBINARY(ST_GEOGFROMTEXT('LINESTRING(0 60,10 60)')),planar=>true))>2 FROM s")?;
    assert_eq!(
        r.rows,
        [vec![Bool(true), Int(2), Bool(true), Int(1), Bool(true)]]
    );
    Ok(())
}

#[test]
fn geographic_large_interior() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let result=db.query("WITH s AS (SELECT ST_GEOGFROMTEXT('POLYGON((-1 -1,-1 1,1 1,1 -1,-1 -1))',oriented=>true) p, ST_GEOGFROMTEXT('POLYGON((-1 -1,-1 1,1 1,1 -1,-1 -1))') q, ST_GEOGPOINT(0,0) a,ST_GEOGPOINT(180,0) b) SELECT ST_AREA(p)>5e14,ST_AREA(q)<5e10,ST_CONTAINS(p,b),ST_CONTAINS(q,a),ST_DISJOINT(p,a),ST_DISJOINT(q,b),ST_COVERS(p,ST_GEOGPOINT(1,1)),ST_BOUNDINGBOX(ST_GEOGFROMTEXT('LINESTRING(179 0,-179 1)')).xmax FROM s")?;
    let mut expected = vec![Bool(true); 7];
    expected.push(number(181.)?);
    assert_eq!(result.rows, [expected]);
    Ok(())
}

// Work in the same tangent plane as the symmetric buffer. Build a strip
// per segment, fill only the outside joins, then merge in a balanced tree.
fn sided_buffer(
    g: &G,
    radius: f64,
    step: f64,
    flat: bool,
    side: f64,
) -> ResultOf<geo::MultiPolygon<f64>> {
    use geo::{
        BooleanOps, Buffer, Coord, MultiPolygon,
        algorithm::buffer::{BufferStyle, LineJoin},
    };
    let mut pieces = Vec::new();
    let mut members = Vec::new();
    parts(g, &mut members);
    for geom in members {
        let G::LineString(line) = geom else {
            pieces.push(
                geom.buffer_with_style(BufferStyle::new(radius).line_join(LineJoin::Round(step))),
            );
            continue;
        };
        if radius <= 0.0 {
            continue;
        }
        let mut prev: Option<f64> = None;
        let arc = |center: Coord<f64>, from: f64, sweep: f64| {
            let count = (sweep.abs() / step).ceil().max(1.) as usize;
            let mut ring = vec![center];
            for k in 0..=count {
                let angle = from + sweep * (k as f64 / count as f64);
                ring.push(Coord {
                    x: center.x + radius * angle.cos(),
                    y: center.y + radius * angle.sin(),
                });
            }
            ring.push(center);
            Polygon::new(LineString(ring), vec![])
        };
        let closed = line.0.first() == line.0.last();
        let mut first = None;
        for pair in line.0.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let normal = (b.y - a.y).atan2(b.x - a.x) + side * TAU / 4.;
            first.get_or_insert(normal);
            let offset = Coord {
                x: radius * normal.cos(),
                y: radius * normal.sin(),
            };
            pieces.push(MultiPolygon(vec![Polygon::new(
                LineString(vec![a, b, b + offset, a + offset, a]),
                vec![],
            )]));
            if let Some(last) = prev {
                let turn = (normal - last + TAU / 2.).rem_euclid(TAU) - TAU / 2.;
                if turn * side < 0. {
                    pieces.push(MultiPolygon(vec![arc(a, last, turn)]));
                }
            } else if !flat && !closed {
                pieces.push(MultiPolygon(vec![arc(a, normal, side * TAU / 4.)]));
            }
            prev = Some(normal);
        }
        if let (Some(&end), Some(last), Some(start)) = (line.0.last(), prev, first) {
            if closed {
                let turn = (start - last + TAU / 2.).rem_euclid(TAU) - TAU / 2.;
                if turn * side < 0. {
                    pieces.push(MultiPolygon(vec![arc(end, last, turn)]));
                }
            } else if !flat {
                pieces.push(MultiPolygon(vec![arc(end, last, -side * TAU / 4.)]));
            }
        }
    }
    while pieces.len() > 1 {
        let mut iter = pieces.into_iter();
        pieces = Vec::new();
        while let Some(left) = iter.next() {
            pieces.push(if let Some(right) = iter.next() {
                left.union(&right)
            } else {
                left
            });
        }
    }
    Ok(pieces.pop().unwrap_or_else(|| MultiPolygon(Vec::new())))
}

#[test]
fn geographic_directional_buffer() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r = db.query(
        "WITH t AS (SELECT ST_GEOGFROMTEXT('LINESTRING(0 0,0.02 0)') AS l)
        SELECT ST_CONTAINS(ST_BUFFER(l,100,side=>'LEFT'),ST_GEOGPOINT(0.01,0.0004)),
        ST_CONTAINS(ST_BUFFER(l,100,side=>'RIGHT'),ST_GEOGPOINT(0.01,0.0004)),
        ST_CONTAINS(ST_BUFFERWITHTOLERANCE(l,100,1,side=>'RIGHT'),ST_GEOGPOINT(0.01,-0.0004)),
        ST_AREA(ST_BUFFER(l,100,endcap=>'FLAT',side=>'LEFT')) BETWEEN 221000 AND 223000 FROM t",
    )?;
    assert_eq!(
        r.rows,
        [vec![Bool(true), Bool(false), Bool(true), Bool(true)]]
    );
    Ok(())
}

#[test]
fn kml_namespace_and_geometry_validation() -> ResultOf<()> {
    let p = from_kml(
        r#"<k:Point xmlns:k="http://www.opengis.net/kml/2.2"><k:coordinates>2,3,4</k:coordinates></k:Point>"#,
    )?;
    assert_eq!(
        p,
        from_kml("<Point><coordinates>2,3</coordinates></Point>")?
    );
    for bad in [
        "<Point><coordinates>2,3,4,5</coordinates></Point>",
        "<Polygon><coordinates>0,0</coordinates></Polygon>",
        "<LineString><coordinates>1,2</coordinates></LineString>",
        "<Point><name>x</name><coordinates>1,2</coordinates></Point>",
        "<!DOCTYPE Point><Point><coordinates>1,2</coordinates></Point>",
    ] {
        assert!(from_kml(bad).is_err(), "{bad}");
    }
    Ok(())
}
