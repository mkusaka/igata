//! Explicit provider boundary for anonymization and differential privacy.
//! Only the provider can release output. A missing provider, a refusal, or
//! an invalid result never falls through to ordinary aggregation.
use super::*;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum PrivacyMode{Anonymization,DifferentialPrivacy}

/// One guest-resolved aggregate in output order.
pub struct PrivacyCall{
    pub name:String,
    pub output:Type,
    pub distinct:bool,
}

/// Input row with one evaluated argument tuple per aggregate. Privacy unit
/// identifiers may contain sensitive data. No input type implements Debug.
pub struct Contribution{
    pub unit:Option<Value>,
    pub group:Vec<Value>,
    pub arguments:Vec<Vec<Value>>,
}

/// All groups enter one invocation so the provider can apply contribution
/// bounds, selection, composition and release policy across the query.
pub struct PrivacyRequest{
    pub mode:PrivacyMode,
    pub options:BTreeMap<String,Value>,
    pub grouping:Vec<Type>,
    pub calls:Vec<PrivacyCall>,
    pub rows:Vec<Contribution>,
}

/// Trusted, caller-selected implementation. Return grouping columns followed
/// by aggregates in request order. Return None to refuse a release. Preparing
/// a statement retains its provider. Each execution is a separate invocation.
pub trait PrivacyProvider{
    fn release(&self,request:&PrivacyRequest)->Option<Vec<Vec<Value>>>;
}
impl Database{
    pub fn set_privacy_provider(&mut self,provider:Option<Rc<dyn PrivacyProvider>>){
        Rc::make_mut(&mut self.routines.session).privacy=provider;
        self.analyzer.session=self.routines.session.clone();
    }
}

struct Projection{
    id:Column,
    ty:Type,
    expr:Expr,
}
struct Call{
    id:Column,
    ty:Type,
    aggregate:Aggregate,
}
pub(in super::super) struct PrivateScan{
    input:Box<Scan>,
    provider:Rc<dyn PrivacyProvider>,
    mode:PrivacyMode,
    unit:Option<Expr>,
    options:BTreeMap<String,Expr>,
    groups:Vec<Projection>,
    calls:Vec<Call>,
}
impl Analyzer{
    pub(super) fn private_scan(&mut self,node:&[u8],kind:u64)->ResultOf<Op>{
        let provider=self.session.privacy.clone().ok_or("private aggregation requires an explicit provider")?;
        let (mode,method,threshold)=if kind==222{
            (PrivacyMode::DifferentialPrivacy,"w_1031_13","w_1031_9")
        }else{
            (PrivacyMode::Anonymization,"w_873_9","w_873_13")
        };
        if !self.read(threshold,node)?.is_empty()||!self.list("w_802_30",node)?.is_empty()||!self.list("w_802_26",node)?.is_empty(){
            return Err("unsupported rewritten private aggregation".into())
        }
        for c in self.list("w_802_18",node)?{
            if self.collation(&c)?{return Err("unsupported collated private grouping".into())}
        }
        let mut unit=None;
        let mut options=BTreeMap::new();
        for option in self.list(method,node)?{
            let name=string(&self.read("w_1301_10",&option)?)?.to_ascii_lowercase();
            let value=self.read("w_1301_21",&option)?;
            let value=self.expr(&value)?;
            let duplicate=if name=="privacy_unit_column"{
                unit.replace(value).is_some()
            }else{options.insert(name,value).is_some()};
            if duplicate{return Err("duplicate private aggregation option".into())}
        }
        let mut groups=vec![];
        for (id,expr) in self.computed("w_802_22",node)?{
            let ty=self.read("w_1075_10",&expr)?;
            groups.push(Projection{id,ty:self.declared_type(&ty)?,expr:self.expr(&expr)?})
        }
        let mut calls=vec![];
        for (id,expr) in self.computed("w_802_14",node)?{
            let ty=self.read("w_1075_10",&expr)?;
            let aggregate=self.aggregate(&expr,0)?;
            if aggregate.safe||aggregate.level.is_some()||aggregate.having.is_some()||aggregate.filter.is_some()||
                aggregate.collated||!aggregate.order.is_empty()||aggregate.limit.is_some()||aggregate.user.is_some()||
                aggregate.group_rows.is_some()||aggregate.deferred.is_some(){
                return Err("unsupported private aggregate modifiers".into())
            }
            calls.push(Call{id,ty:self.declared_type(&ty)?,aggregate})
        }
        Ok(Op::Private(Box::new(PrivateScan{input:self.input("w_802_34",node)?,mode,provider,groups,calls,unit,options})))
    }
}
impl PrivateScan{
    pub(in super::super) fn run(&self,db:&Execution<'_>,outer:&Row,recursive:Option<(&[Column],&[Row])>)->ResultOf<Vec<Row>>{
        let options=self.options.iter().map(|(name,e)|Ok((name.clone(),e.eval(outer,db)?))).collect::<ResultOf<_>>()?;
        let input=self.input.rows_with(db,outer,recursive)?;
        let width=self.calls.iter().map(|c|c.aggregate.args.len()).sum::<usize>()+self.groups.len()+1;
        db.work(input.len().saturating_mul(width))?;
        db.bytes(input.len().saturating_mul(width).saturating_mul(std::mem::size_of::<Value>()))?;
        let mut rows=Vec::with_capacity(input.len());
        for row in input{
            let eval=|expr:&Expr|expr.eval(&row,db);
            let unit=self.unit.as_ref().map(eval).transpose()?;
            let group=self.groups.iter().map(|g|eval(&g.expr)).collect::<ResultOf<_>>()?;
            let arguments=self.calls.iter().map(|c|c.aggregate.args.iter().map(eval).collect::<ResultOf<_>>()).collect::<ResultOf<_>>()?;
            rows.push(Contribution{unit,group,arguments});
        }
        let request=PrivacyRequest{
            mode:self.mode,options,rows,
            grouping:self.groups.iter().map(|g|g.ty).collect(),
            calls:self.calls.iter().map(|c|PrivacyCall{name:c.aggregate.name.clone(),output:c.ty,distinct:c.aggregate.distinct}).collect(),
        };
        let released=self.provider.release(&request).ok_or("private aggregation provider refused release")?;
        let columns=self.groups.iter().map(|g|(g.id,g.ty)).chain(self.calls.iter().map(|c|(c.id,c.ty))).collect::<Vec<_>>();
        db.rows(released.len())?;
        db.work(released.len().saturating_mul(columns.len()))?;
        let mut output=Vec::with_capacity(released.len());
        for selected in released{
            if selected.len()!=columns.len(){return Err("invalid private result width".into())}
            let mut row=outer.clone();
            for (value,&(id,ty)) in selected.into_iter().zip(&columns){
                if !ty.accepts(&value){return Err("invalid private result type".into())}
                db.payload(&value)?;
                row.insert(id,value)
            }
            output.push(row)
        }
        Ok(output)
    }
}
#[test]
fn explicit_privacy_provider()->ResultOf<()>{
    struct TestProvider(u8);
    impl PrivacyProvider for TestProvider{
        fn release(&self,r:&PrivacyRequest)->Option<Vec<Vec<Value>>>{
            if self.0==0{return None}
            if self.0==1{return Some(vec![vec![]])}
            if self.0==2{return Some(vec![vec![Text("wrong".into())]])}
            if r.mode==PrivacyMode::Anonymization{
                assert_eq!(r.calls[0].name,"$anon_count_star");
                return Some(vec![vec![Int(17)]])
            }
            assert_eq!(r.options.get("epsilon"),Some(&number(1.0).ok()?));
            assert_eq!(r.calls[0].name,"$differential_privacy_count_star");
            assert_eq!(r.rows.len(),3);
            assert_eq!(r.rows[0].unit,Some(Int(1)));
            if !r.grouping.is_empty(){
                assert_eq!(r.calls.len(),2);
                assert_eq!(r.calls[1].name,"$differential_privacy_sum");
                assert_eq!(r.rows[0].group,[Int(1)]);
                assert_eq!(r.rows[0].arguments[1][0],Int(1));
                return Some(vec![vec![Int(1),Int(7),Int(8)]])
            }
            Some(vec![vec![Int(41)]])
        }
    }
    let mut db=Database::new(vec![])?;
    let sql="SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) COUNT(*) FROM UNNEST([1,2,3]) x";
    assert!(db.query(sql).is_err());
    for i in 0..3{
        db.set_privacy_provider(Some(Rc::new(TestProvider(i))));
        assert!(db.query(sql).is_err())
    }
    db.set_privacy_provider(Some(Rc::new(TestProvider(3))));
    let p=db.prepare(sql)?;
    let r=db.query("SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) MOD(x,2) k, COUNT(*) n, SUM(x,contribution_bounds_per_group=>(0,5)) s FROM UNNEST([1,2,3]) x GROUP BY k")?;
    assert_eq!(r.rows,[vec![Int(1),Int(7),Int(8)]]);
    assert_eq!(db.query("SELECT WITH ANONYMIZATION OPTIONS(epsilon=1,delta=0.01) ANON_COUNT(*) FROM UNNEST([1,2]) x")?.rows,[vec![Int(17)]]);
    db.set_privacy_provider(None);
    assert!(db.query(sql).is_err());
    assert_eq!(p.execute(&[])?.rows,[vec![Int(41)]]);
    Ok(())
}

/// Experimental adapter to OpenDP for one ungrouped bounded COUNT(*).
/// The caller fixes a ceiling on epsilon and each unit's contribution.
/// One instance may authorize one invocation. This is not a privacy
/// guarantee for SQL, the data source, or multiple independent instances.
#[cfg(feature="opendp")]
pub struct OpenDpCount{
    epsilon_ceiling:f64,
    per_unit:i64,
    used:Cell<bool>,
}
#[cfg(feature="opendp")]
impl OpenDpCount{
    pub fn new(epsilon_ceiling:f64,per_unit:i64)->ResultOf<Self>{
        if !epsilon_ceiling.is_finite()||epsilon_ceiling<=0.0||!(1..=1_000_000).contains(&per_unit){return Err("invalid OpenDP count policy".into())}
        Ok(Self{epsilon_ceiling,per_unit,used:Cell::new(false)})
    }
}
#[cfg(feature="opendp")]
impl PrivacyProvider for OpenDpCount{
    fn release(&self,r:&PrivacyRequest)->Option<Vec<Vec<Value>>>{
        use opendp::{measurements::make_laplace,metrics::AbsoluteDistance,domains::AtomDomain,measures::MaxDivergence};
        if self.used.get() || r.mode!=PrivacyMode::DifferentialPrivacy||!r.grouping.is_empty(){return None}
        let [call]=r.calls.as_slice() else{return None};
        if call.name!="$differential_privacy_count_star"||call.output!=Type::Int64||call.distinct{return None}
        if !r.options.keys().all(|k|matches!(k.as_str(),"epsilon"|"delta"|"max_rows_contributed")){return None}
        let Double(epsilon)=r.options.get("epsilon")? else{return None};
        let epsilon=epsilon.get();
        if !epsilon.is_finite()||epsilon<=0.0||epsilon>self.epsilon_ceiling{return None}
        if let Some(delta)=r.options.get("delta") && !matches!(delta,Double(n) if (0.0..1.0).contains(&n.get())){return None}
        let cap=match r.options.get("max_rows_contributed"){
            None=>self.per_unit,Some(Int(n)) if (1..=self.per_unit).contains(n)=>*n,_=>return None
        };
        let mut totals=BTreeMap::new();
        for row in &r.rows{
            let unit=row.unit.as_ref()?;
            if !matches!(unit,Int(_)|Text(_)|Bytes(_)){return None}
            let [args]=row.arguments.as_slice() else{return None};
            if !args.iter().all(|v|v==&Null){return None}
            let count=totals.entry(unit).or_insert(0i64);
            if *count<cap{*count+=1}
        }
        let count=totals.into_values().sum::<i64>();
        let scale=(cap as f64/epsilon).next_up();
        if !scale.is_finite(){return None}
        let m=make_laplace::<_,_,MaxDivergence>(AtomDomain::<i64>::default(),AbsoluteDistance::<i64>::default(),scale,None).ok()?;
        if !m.check(&cap,&epsilon).ok()?{return None}
        self.used.set(true);
        Some(vec![vec![Int(m.invoke(&count).ok()?)]])
    }
}
#[cfg(feature="opendp")]
#[test]
fn private_count_opendp()->ResultOf<()>{
    let mut db=Database::new(vec![])?;
    db.set_privacy_provider(Some(Rc::new(OpenDpCount::new(1.0,1)?)));
    let sql="SELECT WITH DIFFERENTIAL_PRIVACY OPTIONS(epsilon=1,delta=0.01,privacy_unit_column=x) COUNT(*) FROM UNNEST([1,1,2]) x";
    assert!(db.query(&sql.replace("epsilon=1","epsilon=2")).is_err());
    let result=db.query(sql)?;
    assert!(matches!(result.rows[0][0],Int(_)));
    assert!(db.query(sql).is_err());
    Ok(())
}
