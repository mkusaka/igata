import unittest
from guard import MIN_FREE,MIN_RAM,MAX_FS_GROWTH
from run import OomRunner
class Tests(unittest.TestCase):
    def test_unchanged_original_resource_and_oom(self):
        r=object.__new__(OomRunner);r.start={'fs_used':0};r.baseline_oom={'oom':0,'oom_kill':0};base={'fs_free':MIN_FREE,'fs_used':MAX_FS_GROWTH,'mem_available':MIN_RAM,'cgroup_headroom':None,'oom':0,'oom_kill':0};self.assertTrue(r.allowed(base))
        for k,v in [('fs_free',MIN_FREE-1),('fs_used',MAX_FS_GROWTH+1),('mem_available',MIN_RAM-1),('cgroup_headroom',MIN_RAM-1),('oom',1),('oom_kill',1)]:self.assertFalse(r.allowed({**base,k:v}))
if __name__=='__main__':unittest.main()
