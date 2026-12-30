//! The Value ABI has no map iterator. Serialize folded literals into
//! one reusable guest ValueProto and traverse its typed children.
use super::*;
impl Analyzer {
    pub(super) fn map_literal(&mut self,v:&[u8])->ResultOf<Value>{
        let ty=self.read("w_1570_157",v)?;
        let ty=self.declared_type(&ty)?;
        if self.value_proto.is_empty(){
            self.value_proto=register(&mut self.vm,"w_1572_0",&[])?;
        }
        let mut req=v.to_vec();
        req.extend(encode(18,&self.value_proto));
        let root=encode(10,&self.value_proto);
        self.read("w_1570_102",&req)?;
        let result=self.proto_value(&root,ty);
        self.read("w_1572_2",&root)?;
        result
    }
    fn proto_value(&mut self,p:&[u8],ty:Type)->ResultOf<Value>{
        if self.num("w_1572_183",p)?==1{return Ok(Null)}
        Ok(match ty {
            Type::Numeric|Type::BigNumeric=>{
                let big=ty==Type::BigNumeric;
                let data=self.read(if big{"w_1572_12"}else{"w_1572_108"},p)?;
                let bytes=if data.is_empty(){&[][..]}else{take_field(10,&data)?.0};
                Value::Numeric(Numeric::from_coefficient(bytes,big)?)
            }
            Type::Time=>{
                let packed=self.num("w_1572_160",p)?;
                let nanos=packed&0x3fffffff;
                if !nanos.is_multiple_of(1000){return Err("submicrosecond time unsupported".into())}
                Time(TimeOfDay::packed(((packed>>30)<<20)+nanos/1000)?)
            }
            Type::DateTime=>{
                let data=self.read("w_1572_49",p)?;
                let seconds=self.num("w_1575_10",&data)?;
                let nanos=self.num("w_1575_15",&data)?;
                if !nanos.is_multiple_of(1000){return Err("submicrosecond datetime unsupported".into())}
                DateTime(CivilDateTime::packed((seconds<<20)+nanos/1000)?)
            }
            Type::Interval=>{
                let data=self.read("w_1572_87",p)?;
                let bytes=take_field(10,&data)?.0;
                if bytes.len()!=16{return Err("invalid interval field".into())}
                let us=i64::from_le_bytes(bytes[..8].try_into().unwrap());
                let days=i32::from_le_bytes(bytes[8..12].try_into().unwrap());
                let bits=u32::from_le_bytes(bytes[12..].try_into().unwrap());
                if bits&1023!=0{return Err("submicrosecond interval unsupported".into())}
                let months=i64::from((bits&0x7fffffff)>>13)*if bits>>31==0{1}else{-1};
                Interval(SqlInterval::new(months,i64::from(days),us)?)
            }
            Type::Int64=>Int(self.num("w_1572_86",p)? as i64),
            Type::Bool=>Bool(self.num("w_1572_13",p)?!=0),
            Type::Date=>Date(CivilDate::from_days(self.num("w_1572_48",p)? as i32 as i64)?),
            Type::String=>Text(string(&self.read("w_1572_158",p)?)?),
            Type::Bytes=>{
                let bytes=self.read("w_1572_14",p)?;
                Bytes(if bytes.is_empty(){vec![]}else{take_field(10,&bytes)?.0.to_vec()})
            }
            Type::Double=>{
                let b=self.read("w_1572_50",p)?;
                values::ieee(if b.is_empty(){0.}else{f64::from_le_bytes(b[1..].try_into().map_err(|_|"invalid double")?)})
            }
            Type::Json=>Value::Json(string(&self.read("w_1572_88",p)?)?.parse()?),
            Type::Array(ty)=>{
                let array=self.read("w_1572_11",p)?;
                let mut values=vec![];
                for i in 0..self.num("w_1573_13",&array)?{
                    let elem=self.read("w_1573_12",&argument(array.clone(),i))?;
                    values.push(self.proto_value(&elem,*ty)?)
                }
                Array(values)
            }
            Type::Struct(fields)=>{
                let st=self.read("w_1572_159",p)?;
                let mut output=vec![];
                if self.num("w_1579_13",&st)? as usize!=fields.len(){return Err("map field count mismatch".into())}
                for (i,(name,ty))in fields.iter().enumerate(){
                    let elem=self.read("w_1579_12",&argument(st.clone(),i as u64))?;
                    output.push(((*name).into(),self.proto_value(&elem,*ty)?))
                }
                Struct(output)
            }
            Type::Map(k,v)=>{
                let m=self.read("w_1572_89",p)?;
                let mut out=BTreeMap::new();
                for i in 0..self.num("w_1576_13",&m)?{
                    let item=self.read("w_1576_12",&argument(m.clone(),i))?;
                    let key=self.read("w_1577_14",&item)?;
                    let value=self.read("w_1577_25",&item)?;
                    out.insert(self.proto_value(&key,*k)?,self.proto_value(&value,*v)?);
                }
                Map(out)
            }
            Type::Range(t)=>{
                let range=self.read("w_1572_109",p)?;
                let start=self.read("w_1578_21",&range)?;
                let end=self.read("w_1578_12",&range)?;
                Range(Box::new(SqlRange::new(self.proto_value(&start,*t)?,self.proto_value(&end,*t)?)?))
            }
            Type::Timestamp => return Err("use MAP_FROM_ARRAY for a folded timestamp map".into()),
        })
    }
}
