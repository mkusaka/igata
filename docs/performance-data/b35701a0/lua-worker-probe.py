"""Compare default and explicit generator workers; phase samples are diagnostic only."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import time


def hash_tree(out):
    h = hashlib.sha256()
    rust = 0
    for p in sorted(out.rglob('*')):
        if p.is_file():
            data = p.read_bytes()
            rel = str(p.relative_to(out)).encode()
            h.update(len(rel).to_bytes(8, 'little'))
            h.update(rel)
            h.update(len(data).to_bytes(8, 'little'))
            h.update(data)
            if p.suffix == '.rs':
                rust += len(data)
    if not rust:
        raise RuntimeError('missing emitted Rust')
    return h.hexdigest(), rust


def command(compiler, wasm, out, jobs):
    args = [str(compiler), 'compile', str(wasm), '-o', str(out)]
    if jobs is not None:
        args.extend(['--jobs', str(jobs)])
    return args


def phase_probe(compiler, wasm, jobs):
    # This sampler is deliberately separate from timing. VmHWM/Threads are
    # observations while the Linux child is running, not allocation tracing.
    with tempfile.TemporaryDirectory(prefix='igata-worker-phase-') as t:
        out = Path(t)/'out'
        start = time.monotonic_ns()
        samples = []
        with subprocess.Popen(command(compiler, wasm, out, jobs), stdout=subprocess.DEVNULL) as proc:
            status_file = Path('/proc')/str(proc.pid)/'status'
            while proc.poll() is None:
                try:
                    fields = {}
                    for line in status_file.read_text().splitlines():
                        if ':' in line:
                            name, val = line.split(':',1)
                            fields[name] = val.strip()
                    if fields.get('Name') == compiler.name and all(k in fields for k in ('VmRSS','VmHWM','Threads')):
                        samples.append((time.monotonic_ns()-start,int(fields['VmRSS'].split()[0]),int(fields['VmHWM'].split()[0]),int(fields['Threads'])))
                except (FileNotFoundError,ProcessLookupError):
                    break
                time.sleep(0.0005)
            if proc.wait(): raise RuntimeError('diagnostic generation failed')
        if not samples: raise RuntimeError('no process samples')
        highest=max(s[2] for s in samples); first=next(s for s in samples if s[2]==highest)
        parallel=[s for s in samples if s[3]>1]; serial=[s for s in samples if s[3]==1]
        return dict(jobs='default' if jobs is None else jobs,samples=len(samples),max_hwm_kib=highest,first_observed_peak_ms=round(first[0]/1e6,3),threads_at_first_observed_peak=first[3],highest_sampled_rss_kib=max(s[1] for s in samples),highest_parallel_hwm_kib=max((s[2] for s in parallel),default=None),highest_single_thread_hwm_kib=max((s[2] for s in serial),default=None),max_threads=max(s[3] for s in samples))


def main():
    p=argparse.ArgumentParser();p.add_argument('--compiler',type=Path,required=True);p.add_argument('--wasm',type=Path,required=True);p.add_argument('--timer-source',type=Path,required=True);p.add_argument('--trials',type=int,default=5);p.add_argument('--candidates',nargs='+',type=int,default=[1,2,4]);p.add_argument('--sample-phase',action='store_true');a=p.parse_args()
    compiler=a.compiler.resolve(strict=True);wasm=a.wasm.resolve(strict=True)
    raw=wasm.read_bytes();input_sha=hashlib.sha256(raw).hexdigest();size=len(raw)
    if raw[:8]!=b'\x00asm\x01\0\0\0': raise RuntimeError('expected pinned binary wasm')
    if a.sample_phase:
        for jobs in [None,*a.candidates]:
            for trial in range(3):
                r=phase_probe(compiler,wasm,jobs);r.update(kind='diagnostic-proc-sample',trial=trial+1,input_wasm_sha256=input_sha);print(json.dumps(r,sort_keys=True),flush=True)
        return
    with tempfile.TemporaryDirectory(prefix='igata-worker-timer-') as t:
        timer=Path(t)/'timer';subprocess.run(['cc','-std=c11','-O2',str(a.timer_source.resolve()),'-o',str(timer)],check=True)
        expected=None
        for cand in a.candidates:
            for trial in range(a.trials):
                order=[None,cand] if trial%2==0 else [cand,None]
                for jobs in order:
                    with tempfile.TemporaryDirectory(prefix='igata-worker-run-') as run:
                        out=Path(run)/'out'
                        result=subprocess.run([str(timer),*command(compiler,wasm,out,jobs)],stdout=subprocess.PIPE,check=True,text=True)
                        ns,kib=map(int,result.stdout.split());digest,rust=hash_tree(out)
                        if expected is None: expected=digest
                        if digest!=expected: raise RuntimeError('worker-count output tree mismatch')
                        r=dict(kind='paired-worker-measurement',candidate=cand,trial=trial+1,order='default-first' if order[0] is None else 'candidate-first',jobs='default' if jobs is None else jobs,elapsed_ns=ns,peak_kib=kib,wasm_mb_per_s=round(size*1000/ns,6),peak_rss_per_wasm_byte=round(kib*1024/size,3),input_wasm_bytes=size,input_wasm_sha256=input_sha,generated_tree_sha256=digest,rust_bytes=rust)
                        print(json.dumps(r,sort_keys=True),flush=True)


if __name__=='__main__':main()
