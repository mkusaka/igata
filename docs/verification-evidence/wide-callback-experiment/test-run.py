"""Synthetic verification of strict report/parser controls; no candidate or guest run."""
import importlib.util, json, tempfile, unittest
from pathlib import Path
import run
GOODMAP=(
    '#[doc(hidden)]pub const TABLE_CALLBACK_FULL_TYPES:[Option<usize>;3]=[Some(10), Some(17), Some(23)];\n'
    'TABLE_CALLBACK_FULL_TYPES[rt.table_callback_full(id)?.signature.index()]\n'
    'pub fn install_typed_table_callback(')
GOODLIB='''"wide"=>Some(0),
static FUNCS:&[Func]=&[
Func::scalar(2,1,4,Some(f0)),
];
self.rt.tick(1)?;
                match self.invoke_import(m, n, &f, base) {
                        self.rt.tick(0)?;
'''
GOODPART='''const N0:usize=4;pub fn f0(rt:&mut Runtime)->Result<Step,Trap>{rt.tick(3)?;let dest=indirect_at(rt.table_get_at(0,x[3])?,1,rt)?;return Ok(Step::Call(dest,2,3));rt.tick(1)?;return Ok(Step::Return);}
'''
class Strict(unittest.TestCase):
    def test_mapping(self):
        self.assertEqual(run.mapping(GOODMAP,'wide'),['Some(10)','Some(17)','Some(23)'])
        self.assertEqual(run.mapping(GOODMAP.replace('Some(23)','None'),'legacy-only'),['Some(10)','Some(17)','None'])
        self.assertIsNone(run.mapping('fn unrelated() {}','no-api'))
        for data,mode in [(GOODMAP.replace('Some(23)','Some(17)'),'wide'),(GOODMAP.replace('signature.index()','signature.params().len()'),'wide'),(GOODMAP,'legacy-only'),(GOODMAP,'no-api'),(GOODMAP+'\n'+GOODMAP,'wide'),(GOODMAP.replace('fn install_typed_table_callback(','fn absent('),'wide')]:
            with self.subTest(data=data,mode=mode),self.assertRaises(RuntimeError):run.mapping(data,mode)
    def test_exact_fuel(self):
        with tempfile.TemporaryDirectory() as temp:
            p=Path(temp);(p/'src').mkdir();l=p/'src/lib.rs';b=p/'src/part0.rs';l.write_text(GOODLIB);b.write_text(GOODPART)
            self.assertEqual(run.exact_fuel_shape(p)['total_success_fuel'],5)
            for a,content in [(l,GOODLIB.replace('Some(f0)','Some(f1)')),(b,GOODPART.replace('tick(3)','tick(2)')),(b,GOODPART.replace('indirect_at','direct_at'))]:
                before=a.read_text();a.write_text(content)
                with self.assertRaises(RuntimeError):run.exact_fuel_shape(p)
                a.write_text(before)
            (p/'src/part1.rs').write_text(GOODPART)
            with self.assertRaises(RuntimeError):run.exact_fuel_shape(p)
    def test_inventory(self):
        listing='alpha: test\nbeta: test\n'
        actual='test alpha ... ok\ntest beta ... ignored, deliberate\ntest result: ok. 1 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s\n'
        self.assertEqual(run.tests_result(listing,actual,1,['beta'])['passed'],1)
        for mutated in [actual.replace('alpha ... ok','gamma ... ok'),actual.replace('0 filtered','1 filtered'),actual.replace('0 failed','1 failed'),actual.replace('beta ... ignored','beta ... FAILED'),actual+actual]:
            with self.assertRaises(RuntimeError):run.tests_result(listing,mutated,1,['beta'])
    def test_graph(self):
        with tempfile.TemporaryDirectory() as temp:
            p=Path(temp);m={'packages':[{'name':'igata-guest','source':None,'manifest_path':str(p/'Cargo.toml')}]}
            observation={}
            self.assertEqual(run.actual_graph(json.dumps(m),p,0,observation),['igata-guest'])
            self.assertEqual(observation,{'expected':['igata-guest'],'actual':['igata-guest'],'package_count':1,'local_count':1,'all_local':True})
            m3={'packages':[{'name':n,'source':None,'manifest_path':str(p/n/'Cargo.toml')} for n in ('igata-guest','igata-support','igata-group0','igata-group1','igata-group2')]}
            self.assertEqual(len(run.actual_graph(json.dumps(m3),p,3)),5)
            missing={'packages':m3['packages'][:-1]}
            observation={}
            with self.assertRaises(RuntimeError):run.actual_graph(json.dumps(missing),p,3,observation)
            self.assertEqual(observation['package_count'],4)
            self.assertEqual(observation['local_count'],4)
            m3['packages'][0]['name']='unexpected-package'
            with self.assertRaises(RuntimeError):run.actual_graph(json.dumps(m3),p,3,observation)
            self.assertIn('<unexpected>',observation['actual'])
            m['packages'][0]['source']='registry'
            with self.assertRaises(RuntimeError):run.actual_graph(json.dumps(m),p,0)
            m['packages'][0]['source']=None;m['packages'][0]['manifest_path']=str(p.parent/'Cargo.toml')
            with self.assertRaises(RuntimeError):run.actual_graph(json.dumps(m),p,0)
    def test_abi_pin_reject(self):
        p=Path(__file__).with_name('binding-abi-serial.py')
        spec=importlib.util.spec_from_file_location('serial',p);mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
        with self.assertRaises(AssertionError):mod.serial_source(b"CARGO_BUILD_JOBS='2'")
if __name__=='__main__':unittest.main()
