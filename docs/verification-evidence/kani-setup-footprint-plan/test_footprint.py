"""Tiny synthetic inventory and strict resource/OOM boundary tests only."""
import os,pathlib,tempfile,unittest
from footprint import snapshot,category,STABLE,BETA
from run import FootprintRunner
from guard import MIN_FREE,MIN_RAM,MAX_FS_GROWTH
class Tests(unittest.TestCase):
    def test_component_categories(self):
        self.assertEqual(category(('rustup','toolchains',STABLE,'bin','rustc')),'stable-rust');self.assertEqual(category(('rustup','toolchains',BETA,'bin','rustc')),'beta-rust');self.assertEqual(category(('kani-bundle.tar.gz',)),'bundle');self.assertEqual(category(('rustup','downloads','abc')),'rust-downloads')
    def test_unique_inode_hardlinks_and_symlink_never_followed(self):
        with tempfile.TemporaryDirectory() as t:
            base=pathlib.Path(t);root=base/'scratch';root.mkdir();a=root/'cargo-home';b=root/'kani-home';a.mkdir();b.mkdir();f=a/'one';f.write_bytes(b'x'*8192);os.link(f,b/'alias');outside=base/'outside';outside.write_bytes(b'x'*16384);(b/'outside-link').symlink_to(outside)
            s=snapshot(root);self.assertTrue(s['complete']);self.assertEqual(s['components']['cargo-home']['unique_inodes'],2);self.assertEqual(s['components']['kani-home']['unique_inodes'],2);self.assertEqual(s['components']['kani-home']['symlinks'],1);self.assertEqual(s['unique_inodes'],5);self.assertEqual(s['total_allocated_bytes'],sum(p.lstat().st_blocks*512 for p in (root,a,b,f,b/'outside-link')))
    def test_no_hidden_component_overcount(self):
        with tempfile.TemporaryDirectory() as t:
            root=pathlib.Path(t);(root/'rustup'/'toolchains'/STABLE).mkdir(parents=True);(root/'rustup'/'toolchains'/BETA).mkdir();(root/'rustup'/'toolchains'/STABLE/'a').write_bytes(b's');(root/'rustup'/'toolchains'/BETA/'b').write_bytes(b'b');s=snapshot(root);self.assertEqual(s['components']['stable-rust']['unique_inodes'],2);self.assertEqual(s['components']['beta-rust']['unique_inodes'],2);self.assertEqual(s['total_allocated_bytes'],sum(x['allocated_bytes'] for x in s['components'].values()))
    def test_strict_original_resource_oom_boundary(self):
        r=object.__new__(FootprintRunner);r.start={'fs_used':0};r.baseline_oom={'oom':3,'oom_kill':2};base={'fs_free':MIN_FREE,'fs_used':MAX_FS_GROWTH,'mem_available':MIN_RAM,'cgroup_headroom':None,**r.baseline_oom};self.assertTrue(r.allowed(base))
        for k,v in [('fs_free',MIN_FREE-1),('fs_used',MAX_FS_GROWTH+1),('mem_available',MIN_RAM-1),('cgroup_headroom',MIN_RAM-1),('oom',4),('oom_kill',3)]:self.assertFalse(r.allowed({**base,k:v}))
if __name__=='__main__':unittest.main()
