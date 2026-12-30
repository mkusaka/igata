//! Geographic values use canonical WKT. SQL overloads and implicit
//! argument conversions are selected by the pinned guest analyzer.
use super::*;
use geo::{Geometry as G, Point, LineString, Polygon, CoordsIter, Centroid, BoundingRect, ConvexHull, Distance, Geodesic};
use wkt::{TryFromWkt, ToWkt};
use std::f64::consts::TAU;
type P = Point<f64>;
const R: f64 = 6371008.8;
const HASH: &[u8] = b"0123456789bcdefghjkmnpqrstuvwxyz";

fn real(v:&Value)->ResultOf<f64>{
    match v { Double(x) if x.get().is_finite()=>Ok(x.get()),Int(n)=>Ok(*n as f64),_=>Err("expected finite coordinate".into()) }
}
fn point(x:f64,y:f64)->ResultOf<P>{
    if !x.is_finite() || !(-90.0..=90.0).contains(&y){return Err("invalid geographic coordinate".into())}
    let mut x=x%360.0;
    if x>180.0{x-=360.0}
    if x<=-180.0{x+=360.0}
    Ok(Point::new(if y.abs()==90.0{0.0}else{x+0.0},y+0.0))
}
fn single(g:&G)->ResultOf<P>{if let G::Point(p)=g{Ok(*p)}else{Err("expected a single point".into())}}
fn parse(s:&str)->ResultOf<G>{
    if s.len()>1<<22{return Err("geography input too large".into())}
    let mut depth=0;
    for b in s.bytes(){
        if b==b'('||b==b'['||b==b'{'{depth+=1;if depth>32{return Err("geography nesting limit".into())}}
        if b==b')'||b==b']'||b==b'}'{depth-=1;if depth<0{return Err("invalid geography".into())}}
    }
    if depth!=0{return Err("invalid geography".into())}
    if s.trim_start().starts_with('{'){
        let geo=s.parse::<geojson::Geometry>().map_err(|e|e.to_string())?;
        return G::try_from(geo).map_err(|e|e.to_string())
    }
    G::try_from_wkt_str(s).map_err(|e|e.to_string())
}
fn read(v:&Value)->ResultOf<G>{
    if let Geography(s)=v {parse(s)}else{Err("expected geography".into())}
}
fn output(g:impl Into<G>)->ResultOf<Value>{
    use geo::MapCoords;
    let g=g.into().try_map_coords(|c|point(c.x,c.y).map(|p|p.0))?;
    Ok(Geography(g.wkt_string()))
}
pub(super) fn from_text(s:&str)->ResultOf<Value>{output(parse(s)?)}
fn dist(a:P,b:P)->f64{
    let y=a.y().to_radians();let z=b.y().to_radians();
    let h=((z-y)/2.0).sin().powi(2)+y.cos()*z.cos()*((b.x()-a.x()).to_radians()/2.0).sin().powi(2);
    2.0*R*h.clamp(0.0,1.0).sqrt().asin()
}
fn bearing(a:P,b:P)->Option<f64>{
    let dl=(b.x()-a.x()).to_radians();
    let y=a.y().to_radians();let z=b.y().to_radians();
    if a==b || (a.y()==-b.y() && ((a.x()-b.x()).abs()==180.0 || a.y().abs()==90.0)){return None}
    Some((dl.sin()*z.cos()).atan2(y.cos()*z.sin()-y.sin()*z.cos()*dl.cos()).rem_euclid(TAU))
}
fn along(p:P,az:f64,len:f64)->ResultOf<P>{
    let (s,c)=(len/R).sin_cos();
    let (sy,cy)=p.y().to_radians().sin_cos();
    let lat=(sy*c+cy*s*az.cos()).clamp(-1.0,1.0).asin();
    let lon=(az.sin()*s*cy).atan2(c-sy*lat.sin());
    point(p.x()+lon.to_degrees(),lat.to_degrees())
}
fn length(line:&LineString)->f64{line.lines().map(|l|dist(l.start.into(),l.end.into())).sum()}
fn hash(p:P,n:usize)->String{
    let mut bounds=[(-180.,180.),(-90.,90.)];let xy=[p.x(),p.y()];let mut h=String::new();let mut v=0;
    for i in 0..n*5{let (lo,hi)=&mut bounds[i%2];let mid=(*lo+*hi)/2.;v*=2;
        if xy[i%2]>=mid{*lo=mid;v+=1}else{*hi=mid}
        if i%5==4{h.push(HASH[v] as char);v=0}
    }h
}
fn unhash(s:&str)->ResultOf<P>{
    if s.is_empty()||s.len()>20{return Err("invalid geohash length".into())}
    let mut bounds=[(-180.,180.),(-90.,90.)];let mut i=0;
    for b in s.bytes(){
        let v=HASH.iter().position(|x|*x==b.to_ascii_lowercase()).ok_or("invalid geohash")?;
        for j in (0..5).rev(){let (lo,hi)=&mut bounds[i%2];let m=(*lo+*hi)/2.;
            if v>>j&1==1{*lo=m}else{*hi=m}i+=1;
        }
    }
    point((bounds[0].0+bounds[0].1)/2.,(bounds[1].0+bounds[1].1)/2.)
}

pub(super) fn eval(name:&str,args:&[Value])->ResultOf<Value>{
    if args.contains(&Null){return Ok(Null)}
    match (name,args){
        ("st_geogpoint",[x,y])=>return output(point(real(x)?,real(y)?)?),
        ("st_geogfromtext"|"st_geogfromgeojson"|"st_geogfrom",[Text(s),opts @ ..]) if opts.iter().all(|v|v==&Bool(false))=>return from_text(s),
        ("st_geogpointfromgeohash",[Text(s)])=>return output(unhash(s)?),
        ("st_makeline",a)=>{
            let values=match a{[Array(v)]=>v.as_slice(),_=>a};
            let mut pts=vec![];
            for v in values{
                match read(v)?{G::Point(p)=>pts.push(p.0),G::LineString(l)=>pts.extend(l.0),_=>return Err("invalid line input".into())}
            }
            pts.dedup();return match pts.as_slice(){[p]=>output(P::from(*p)),_=>output(LineString(pts))}
        }
        _=>{}
    }
    let (first,rest)=args.split_first().ok_or("missing geography")?;
    let g=read(first)?;
    let p=||single(&g);
    let line=||if let G::LineString(l)=&g{Ok(l)}else{Err("expected linestring".to_owned())};
    match (name,rest){
        ("st_area",[])|("st_area",[Bool(false)])=>{
            let mut all=vec![];parts(&g,&mut all);
            number(all.iter().map(|part|if let G::Polygon(p)=part{ring_area(p.exterior())-p.interiors().iter().map(ring_area).sum::<f64>()}else{0.}).sum())
        }
        ("st_dump",opts)=>{
            let mut all=vec![];parts(&g,&mut all);let dim=match opts{[Int(d)]=>*d,_=>-1};
            Ok(Array(all.into_iter().filter(|g|dim<0||dim==match g{G::Point(_)=>0,G::LineString(_)=>1,_=>2}).map(output).collect::<ResultOf<_>>()?))
        }
        ("st_dumppoints",[])=>Ok(Array(g.coords_iter().map(|c|output(P::from(c))).collect::<ResultOf<_>>()?)),
        ("st_linelocatepoint",[v])=>number(nearest(line()?,single(&read(v)?)?)?.2),
        ("st_closestpoint",[v,..])=>match g{
            G::Point(p)=>output(p),G::LineString(l)=>output(nearest(&l,single(&read(v)?)?)?.1),_=>Err("expected point or line".into())
        },
        ("st_intersects"|"st_contains"|"st_within"|"st_covers"|"st_coveredby"|"st_equals"|"st_disjoint"|"st_touches"|"st_union"|"st_difference"|"st_intersection",[v])=>topology(name,&g,&read(v)?),
        ("st_snaptogrid",[d])=>{
            use geo::MapCoords;
            let step=real(d)?.abs();if step==0.{return output(g)}
            let unit=10f64.powf(step.log10().round().clamp(-10.,0.));
            output(g.map_coords(|c|geo::Coord{x:(c.x/unit).round()*unit,y:(c.y/unit).round()*unit}))
        }
        ("st_buffer"|"st_bufferwithtolerance",[d,opts @ ..])=>{
            let d=real(d)?;let o=p()?;
            if d<0.{return output(geo::GeometryCollection::<f64>::default())}
            if d==0.{return output(o)}
            let n=match opts.first(){
                Some(v) if name=="st_bufferwithtolerance"=>{
                    let tol=real(v)?;if tol<=0.{return Err("expected a positive tolerance".into())}
                    (std::f64::consts::PI/(1.-tol/d).clamp(-1.,1.).acos()).ceil().max(3.)
                }
                Some(v)=>(real(v)?*4.).ceil(),None=>32.
            };
            if !(3.0..=100000.).contains(&n){return Err("invalid buffer vertex count".into())}
            let mut points=(0..n as usize).map(|i|along(o,-TAU*i as f64/n,d).map(|p|p.0)).collect::<ResultOf<Vec<_>>>()?;
            points.push(points[0]);output(Polygon::new(LineString(points),vec![]))
        }
        ("st_x",[])=>number(p()?.x()),("st_y",[])=>number(p()?.y()),
        ("st_astext",[])=>Ok(Text(g.wkt_string().replace("POINT(","POINT (").replace("LINESTRING(","LINESTRING (").replace("POLYGON(","POLYGON (").replace(',',", "))),
        ("st_asgeojson",[])=>Ok(Text(geojson::Geometry::new(geojson::Value::from(&g)).to_string())),
        ("st_geohash",opts)=>{
            let n=match opts{[Int(n)] if (1..=20).contains(n)=>*n as usize,_=>20};
            Ok(Text(hash(p()?,n)))
        }
        ("s2_cellidfrompoint",opts)=>{
            use s2::{cellid::CellID,latlng::LatLng};
            let p=p()?;let level=match opts{[Int(n)] if (0..=30).contains(n)=>*n as u64,[]=>30,_=>return Err("invalid S2 level".into())};
            Ok(Int(CellID::from(LatLng::from_degrees(p.y(),p.x())).parent(level).0 as i64))
        }
        ("st_distance"|"st_maxdistance",[b,opts @ ..])=>{
            let a=p()?;let b=single(&read(b)?)?;
            number(if opts==[Bool(true)]{Geodesic.distance(a,b)}else{dist(a,b)})
        }
        ("st_dwithin",[b,d,..])=>Ok(Bool(dist(p()?,single(&read(b)?)?)<=real(d)?)),
        ("st_azimuth",[b])=>bearing(p()?,single(&read(b)?)?).map_or(Ok(Null),number),
        ("st_angle",[b,c])=>{
            let b=single(&read(b)?)?;let c=single(&read(c)?)?;
            match (bearing(b,p()?),bearing(b,c)){(Some(x),Some(y))=>number((y-x).rem_euclid(TAU)),_=>Ok(Null)}
        }
        ("st_numpoints",[])=>Ok(Int(g.coords_count() as i64)),
        ("st_isempty",[])=>Ok(Bool(g.coords_count()==0)),
        ("st_isclosed",[])=>Ok(Bool(match &g{G::LineString(l)=>l.is_closed(),G::Polygon(_)=>false,_=>true})),
        ("st_isring",[])=>Ok(Bool(matches!(&g,G::LineString(l) if l.is_closed()&&l.0.len()>=4))),
        ("st_dimension",[])=>Ok(Int(if g.coords_count()==0{-1}else{match g{G::Point(_)|G::MultiPoint(_)=>0,G::LineString(_)|G::MultiLineString(_)=>1,_=>2}})),
        ("st_geometrytype",[])=>Ok(Text(format!("ST_{}",match g{G::Point(_)=>"Point",G::MultiPoint(_)=>"MultiPoint",G::LineString(_)=>"LineString",G::MultiLineString(_)=>"MultiLineString",G::Polygon(_)=>"Polygon",G::MultiPolygon(_)=>"MultiPolygon",_=>"GeometryCollection"}))),
        ("st_numgeometries"|"st_iscollection",[])=>{
            let n=match &g{G::MultiPoint(m)=>m.0.len(),G::MultiLineString(m)=>m.0.len(),G::MultiPolygon(m)=>m.0.len(),G::GeometryCollection(m)=>m.0.len(),_=>usize::from(g.coords_count()!=0)};
            Ok(if name=="st_iscollection"{Bool(n>1)}else{Int(n as i64)})
        }
        ("st_startpoint"|"st_endpoint"|"st_pointn",idx)=>{
            let l=line()?;let i=match (name,idx){("st_startpoint",_)=>1,("st_endpoint",_)=>-1,(_,[Int(i)])=>*i,_=>0};
            let pos=if i<0{l.0.len() as i64+i}else{i-1};
            output(P::from(*l.0.get(pos as usize).ok_or("invalid point index")?))
        }
        ("st_length",[])|("st_length",[Bool(false)])=>number(match &g{G::LineString(l)=>length(l),G::MultiLineString(m)=>m.0.iter().map(length).sum(),_=>0.}),
        ("st_perimeter",[])|("st_perimeter",[Bool(false)])=>number(match &g{G::Polygon(poly)=>length(poly.exterior())+poly.interiors().iter().map(length).sum::<f64>(),_=>0.}),
        ("st_makepolygon",[])=>output(Polygon::new(line()?.clone(),vec![])),
        ("st_exteriorring",[])=>if let G::Polygon(poly)=g{output(poly.exterior().clone())}else{Err("expected polygon".into())},
        ("st_interiorrings",[])=>if let G::Polygon(poly)=g{Ok(Array(poly.interiors().iter().cloned().map(output).collect::<ResultOf<_>>()?))}else{Err("expected polygon".into())},
        ("st_centroid",[])=>g.centroid().map_or(Ok(Null),output),
        ("st_convexhull",[])=>output(g.convex_hull()),
        ("st_boundingbox",[])=>if let Some(r)=g.bounding_rect(){Ok(Struct(vec![("xmin".into(),number(r.min().x)?),("ymin".into(),number(r.min().y)?),("xmax".into(),number(r.max().x)?),("ymax".into(),number(r.max().y)?)]))}else{Ok(Null)},
        ("st_lineinterpolatepoint",[f])=>{
            let l=line()?;let f=real(f)?;if !(0.0..=1.).contains(&f){return Err("invalid fraction".into())}
            let mut d=f*length(l);for edge in l.lines(){let a=edge.start.into();let b=edge.end.into();let n=dist(a,b);if d<=n{return output(along(a,bearing(a,b).ok_or("undefined azimuth")?,d)?)}d-=n}
            output(P::from(*l.0.last().ok_or("empty line")?))
        }
        _=>Err(format!("unsupported geographic signature {name}")),
    }
}

#[test]
fn geographic_guest() -> ResultOf<()> {
    let mut db = Database::new(vec![])?;
    let r=db.query("SELECT ST_X(ST_GEOGPOINT(361,2)), ST_Y(ST_GEOGPOINT(-56,-22)), ST_GEOHASH(ST_GEOGPOINT(-5.6,42.6),5), ST_AStext(ST_GEOGFROMTEXT('POINT (1 2)')), ST_NUMPOINTS(ST_MAKELINE(ST_GEOGPOINT(1,2),ST_GEOGPOINT(3,4)))")?;
    assert_eq!(r.rows,[vec![number(1.)?,number(-22.)?,Text("ezs42".into()),Text("POINT (1 2)".into()),Int(2)]]);
    let r=db.query("SELECT ST_DISTANCE(ST_GEOGPOINT(179,0),ST_GEOGPOINT(-179,0)),ST_AZIMUTH(ST_GEOGPOINT(0,0),ST_GEOGPOINT(1,0)),ST_X(ST_LINEINTERPOLATEPOINT(ST_GEOGFROMTEXT('LINESTRING(0 0,20 0)'),0.5))")?;
    for (v,want) in r.rows[0].iter().zip([222390.16,TAU/4.,10.]){assert!((real(v)?-want).abs()<0.01,"{v:?}")}
    Ok(())
}

// Gnomonic projection maps every minor geodesic arc within the
// selected open hemisphere to a straight segment. Longitude wrapping
// at the antimeridian does not split polygons in this coordinate system.
fn project(g:&G,origin:P,inverse:bool)->ResultOf<G>{
    use geo::MapCoords;
    let (sy,cy)=origin.y().to_radians().sin_cos();
    g.try_map_coords(|c|{
        if inverse{
            let r=c.x.hypot(c.y);
            if r==0.{return Ok(origin.0)}
            return along(origin,c.x.atan2(c.y),r.atan()*R).map(|p|p.0)
        }
        let (s,cx)=(c.x-origin.x()).to_radians().sin_cos();
        let (y,z)=c.y.to_radians().sin_cos();
        let den=sy*y+cy*z*cx;
        if den<=1e-10{return Err("geometry outside projection hemisphere".to_string())}
        Ok(geo::Coord{x:z*s/den,y:(cy*y-sy*z*cx)/den})
    })
}
fn origin_for(a:&G,b:&G)->ResultOf<P>{
    let mut v=[0.;3];
    for c in a.coords_iter().chain(b.coords_iter()){
        let (s,x)=c.x.to_radians().sin_cos();let (y,z)=c.y.to_radians().sin_cos();
        v[0]+=x*z;v[1]+=s*z;v[2]+=y;
    }
    point(v[1].atan2(v[0]).to_degrees(),v[2].atan2(v[0].hypot(v[1])).to_degrees())
}
fn topology(name:&str,a:&G,b:&G)->ResultOf<Value>{
    use geo::{Relate,BooleanOps};
    if let (G::Point(x),G::Point(y))=(a,b){
        return match name{
            "st_disjoint"=>Ok(Bool(x!=y)),
            "st_touches"=>Ok(Bool(false)),
            "st_union" if x!=y=>output(geo::MultiPoint(vec![*x,*y])),
            "st_intersection" if x!=y=>output(geo::GeometryCollection::<f64>::default()),
            "st_difference" if x==y=>output(geo::GeometryCollection::<f64>::default()),
            "st_union"|"st_intersection"|"st_difference"=>output(*x),
            _=>Ok(Bool(x==y))
        }
    }
    let origin=origin_for(a,b)?;
    let a=project(a,origin,false)?;let b=project(b,origin,false)?;
    if matches!(name,"st_union"|"st_intersection"|"st_difference"){
        let polys=|g|match g{G::Polygon(p)=>Ok(geo::MultiPolygon(vec![p])),G::MultiPolygon(p)=>Ok(p),_=>Err("expected polygon operands")};
        let a=polys(a)?;let b=polys(b)?;
        let mut out=match name{"st_union"=>a.union(&b),"st_difference"=>a.difference(&b),_=>a.intersection(&b)};
        let g=if out.0.len()==1{G::Polygon(out.0.remove(0))}else{G::MultiPolygon(out)};
        return output(project(&g,origin,true)?)
    }
    let m=a.relate(&b);
    Ok(Bool(match name {
        "st_equals"=>m.is_equal_topo(),"st_touches"=>m.is_touches(),
        "st_contains"=>m.is_contains(),"st_within"=>m.is_within(),
        "st_covers"=>m.is_covers(),"st_coveredby"=>m.is_coveredby(),
        "st_disjoint"=>m.is_disjoint(),_=>m.is_intersects()
    }))
}
fn ring_area(l:&LineString)->f64{
    fn xyz(c:geo::Coord)->[f64;3]{
        let (s,x)=c.x.to_radians().sin_cos();let (y,z)=c.y.to_radians().sin_cos();[x*z,s*z,y]
    }
    let dot=|a:[f64;3],b:[f64;3]|a[0]*b[0]+a[1]*b[1]+a[2]*b[2];
    let Some(&first)=l.0.first() else{return 0.};
    let a=xyz(first);
    l.lines().map(|edge|{
        let b=xyz(edge.start);let c=xyz(edge.end);
        let cross=[b[1]*c[2]-b[2]*c[1],b[2]*c[0]-b[0]*c[2],b[0]*c[1]-b[1]*c[0]];
        2.*dot(a,cross).atan2(1.+dot(a,b)+dot(b,c)+dot(c,a))
    }).sum::<f64>().abs()*R*R
}
fn nearest(line:&LineString,p:P)->ResultOf<(f64,P,f64)>{
    let mut best=(f64::INFINITY,p,0.);
    let mut offset=0.;
    for edge in line.lines(){
        let a=edge.start.into();let b=edge.end.into();
        let n=dist(a,b);
        let az=bearing(a,b).unwrap_or_default();
        let d=dist(a,p)/R;
        let x=(d.sin()*(bearing(a,p).unwrap_or_default()-az).cos()).atan2(d.cos())*R;
        let x=if x<0. && dist(b,p)<dist(a,p){n}else{x.clamp(0.,n)};
        let q=if x==0.{a}else if x==n{b}else{along(a,az,x)?};let distance=dist(p,q);
        if distance<best.0{best=(distance,q,offset+x)}
        offset+=n;
    }
    if offset==0.{return Err("empty or zero-length line".into())}
    best.2/=offset;Ok(best)
}
fn parts(g:&G,out:&mut Vec<G>){
    match g {
        G::MultiPoint(v)=>out.extend(v.0.iter().copied().map(G::Point)),
        G::MultiLineString(v)=>out.extend(v.0.iter().cloned().map(G::LineString)),
        G::MultiPolygon(v)=>out.extend(v.0.iter().cloned().map(G::Polygon)),
        G::GeometryCollection(v)=>for g in &v.0{parts(g,out)},
        _ if g.coords_count()!=0=>out.push(g.clone()),
        _=>{}
    }
}

#[test]
fn geographic_topology() -> ResultOf<()> {
    let mut db=Database::new(vec![])?;
    let r=db.query("SELECT ST_CONTAINS(ST_GEOGFROMTEXT('POLYGON((179 -1,-179 -1,-179 1,179 1,179 -1))'),ST_GEOGPOINT(180,0)),ST_Numpoints(ST_BUFFER(ST_GEOGPOINT(0,0),100)), ST_ISCLOSED(ST_GEOGFROMTEXT('LINESTRING(0 0,1 1)'))")?;
    assert_eq!(r.rows,[vec![Bool(true),Int(33),Bool(false)]]);
    Ok(())
}
