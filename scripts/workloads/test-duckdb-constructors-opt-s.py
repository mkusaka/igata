#!/usr/bin/env python3
"""Synthetic fail-closed gates for one isolated opt-s giant constructor attempt."""
import copy,importlib.util,json,pathlib,tempfile,unittest
spec=importlib.util.spec_from_file_location('driver',pathlib.Path(__file__).with_name('duckdb-constructors-opt-s.py'));m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m)
class Gates(unittest.TestCase):
    def test_pinned_representative_receipt_and_tamper(self):
        d=m.prelim();self.assertEqual(d['selected_groups'],[0,240,23]);self.assertTrue(d['not_a_giant_link_proof'])
        with tempfile.TemporaryDirectory() as t:
            p=pathlib.Path(t)/'changed.json';p.write_bytes(m.PRELIM.read_bytes()+b'\n')
            with self.assertRaisesRegex(RuntimeError,'identity changed'):m.prelim(p)
    def test_exact_local_graph_and_rejections(self):
        with tempfile.TemporaryDirectory() as t:
            guest=pathlib.Path(t);names=['igata-guest','igata-support','igata-group0','igata-group1'];pkgs=[];nodes=[]
            for i,name in enumerate(names):
                file=guest/(name+'.toml');file.write_text('synthetic')
                pkgs.append({'id':name,'name':name,'manifest_path':str(file),'source':None,'targets':[{'kind':['lib']}]})
                nodes.append({'id':name,'dependencies':names[1:] if i==0 else (['igata-support'] if i>1 else [])})
            meta={'packages':pkgs,'resolve':{'nodes':nodes,'root':'igata-guest'}};path=guest/'metadata.json';path.write_text(json.dumps(meta))
            self.assertEqual(set(m.metadata_graph(path,guest,2).values()),set(names))
            bad=[]
            for key,value in [('source','registry+https://example.invalid'),('name','outside'),('id','igata-guest'),('targets',[])]:
                x=copy.deepcopy(meta);x['packages'][1][key]=value;bad.append(x)
            x=copy.deepcopy(meta);x['resolve']['nodes'][0]['dependencies'].pop();bad.append(x)
            x=copy.deepcopy(meta);x['resolve']['nodes'][2]['dependencies'].append('igata-group1');bad.append(x)
            x=copy.deepcopy(meta);x['resolve']['root']='igata-group0';bad.append(x)
            x=copy.deepcopy(meta);x['resolve']['nodes'].append(x['resolve']['nodes'][1]);bad.append(x)
            for x in bad:
                path.write_text(json.dumps(x))
                with self.assertRaises(RuntimeError):m.metadata_graph(path,guest,2)
    def test_profile_gate_requires_real_opt_s_all_packages_exact_test(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);target=root/'target';target.mkdir();ids={'id0':'igata-guest','id1':'igata-support','id2':'igata-group0','id3':'igata-group1'}
            rows=[];profile={'opt_level':'s','debuginfo':0,'debug_assertions':True,'overflow_checks':True,'test':False}
            for id,name in ids.items():
                f=target/(name+'.rlib');f.write_bytes(name.encode());rows.append({'reason':'compiler-artifact','package_id':id,'profile':profile.copy(),'fresh':False,'target':{'kind':['lib'],'name':name},'filenames':[str(f)],'executable':None})
            test=target/'test';test.write_bytes(b'actual test');rows.append({'reason':'compiler-artifact','package_id':'id0','profile':{**profile,'test':True},'fresh':False,'target':{'kind':['test'],'name':m.TEST},'filenames':[str(test)],'executable':str(test)})
            rows.append({'reason':'build-finished','success':True});path=root/'cargo.jsonl'
            def write(v):path.write_text('\n'.join(json.dumps(x) for x in v)+'\n')
            write(rows);r=m.profile_gate(path,target,ids,m.TEST);self.assertEqual(len(r['libraries']),4);self.assertEqual(r['test_binary_sha256'],m.digest(test));self.assertEqual(r['profile']['opt_level'],'s')
            bad=[]
            for key,val in [('opt_level','0'),('debuginfo',2),('debug_assertions',False),('overflow_checks',False),('test',True)]:
                x=copy.deepcopy(rows);x[0]['profile'][key]=val;bad.append(x)
            for key,val in [('fresh',True),('package_id','outside'),('filenames',[])]:
                x=copy.deepcopy(rows);x[0][key]=val;bad.append(x)
            x=copy.deepcopy(rows);x[-2]['target']['name']='wrong';bad.append(x)
            x=copy.deepcopy(rows);x[-2]['executable']=str(root/'external');bad.append(x)
            x=copy.deepcopy(rows);x[-1]['success']=False;bad.append(x)
            bad.extend([rows[:-1],rows[1:],[*rows[:-1],rows[0],rows[-1]],[*rows[:-1],rows[-2],rows[-1]]])
            for x in bad:
                write(x)
                with self.assertRaises(RuntimeError):m.profile_gate(path,target,ids,m.TEST)
    def test_exact_unfiltered_oracle(self):
        with tempfile.TemporaryDirectory() as t:
            p=pathlib.Path(t)/'test.log';names=[m.CASE,*[f'helper{i}' for i in range(6)]];good='\n'.join(f'test {n} ... ok' for n in names)+'\n\ntest result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 1.00s\n';p.write_text(good)
            r=m.exact_test(p,m.CASE,7);self.assertEqual(r['passed'],7);self.assertEqual(r['test_names'],names)
            for bad in [good.replace('0 ignored','1 ignored'),good.replace('0 filtered out','1 filtered out'),good.replace(m.CASE,'wrong'),good.replace('test helper0 ... ok\n',''),good.replace('test helper1','test helper0')]:
                p.write_text(bad)
                with self.assertRaises(RuntimeError):m.exact_test(p,m.CASE,7)
    def test_failure_excerpt_bounded_and_guard_constants(self):
        self.assertEqual(m.PROFILE,'s');self.assertEqual(m.GIANT_BUDGET,7200);self.assertEqual(m.GIANT_CAP,16*1024**3)
        with tempfile.TemporaryDirectory() as t:
            p=pathlib.Path(t);log=p/'error.log';log.write_text('mold: R_X86_64_PC32 out of range '+str(p)+'\n')
            e=m.compact_failure(log,p,p);self.assertIn('R_X86_64_PC32 out of range',e['isolated_relocation_or_linker_excerpt']);self.assertNotIn(str(p),e['isolated_relocation_or_linker_excerpt'])
if __name__=='__main__':unittest.main()
