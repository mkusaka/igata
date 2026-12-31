#!/usr/bin/env python3
"""Static schedule-count model of igata's current lower_batch.
This is not a timing or actual-process observation.
"""
import argparse
import hashlib
import json
from pathlib import Path

FIXTURES = {
    "mpy": ("f87a79764e62a074a93660cf11a4de2be58354c900e1846b35fb61e7e89ad7b4", 1043353),
    "qjs": ("49ed7bdb93ea742dc492f46469159c05e7f7db78a603ed29e9bcb7fab87aada2", 1025521),
    "graphviz": ("7cc5b0a5f176aeaa69760ed5dc3282ceda2b1b04229b22de77bb0a5eab45578e", 1064272),
    "sqlite3": ("179b9ead9276152427a51ff88a9e670fb35a13ff432713f9fdf0a4788ecdb3b5", 794463),
    "lua": ("9234df235b3a8dd74a28a3c0443dd18128037bed13e01bb6667736cb8e74ebf8", 496713),
}

def u32(data, pos):
    num = 0
    for bit in (0, 7, 14, 21, 28):
        x = data[pos]; pos += 1
        num |= (x & 127) << bit
        if not x & 128:
            if num > 0xffffffff:
                raise ValueError("u32 out of range")
            return num, pos
    raise ValueError("bad u32")

def body_sizes(data):
    if not data.startswith(b"\0asm\x01\0\0\0"):
        raise ValueError("not core Wasm version 1")
    pos = 8
    while pos < len(data):
        sid = data[pos]; pos += 1
        size, pos = u32(data, pos)
        end = pos + size
        if end > len(data):
            raise ValueError("section out of range")
        if sid == 10:
            count, pos = u32(data, pos)
            result = []
            for _ in range(count):
                length, pos = u32(data, pos)
                result.append(length)
                pos += length
                if pos > end:
                    raise ValueError("body out of range")
            if pos != end:
                raise ValueError("code section length mismatch")
            return result
        pos = end
    raise ValueError("missing code section")

def model(sizes, jobs, body_cap=None):
    if not 1 <= jobs <= 64:
        raise ValueError("invalid modeled job count")
    max_bodies = jobs * 32 if body_cap is None else body_cap
    budget = min(jobs, 8) * 256 * 1024
    count = serial = spawned = peak_workers = peak_bytes = peak_bodies = 0
    pos = 0
    batches = []
    while pos < len(sizes):
        start = pos
        encoded = 0
        while pos < len(sizes) and pos-start < max_bodies:
            if pos > start and encoded + sizes[pos] > budget:
                break
            encoded += sizes[pos]
            pos += 1
        assert pos > start
        workers = min(jobs, (encoded + 4095)//4096, pos-start)
        count += 1
        peak_workers = max(peak_workers, workers)
        peak_bytes = max(peak_bytes, encoded)
        peak_bodies = max(peak_bodies, pos-start)
        if workers < 2:
            serial += 1
        else:
            spawned += workers
        batches.append({"start":start, "end_exclusive":pos, "bytes":encoded,
                        "workers":workers, "modeled_spawn":workers if workers>=2 else 0})
    assert count == len(batches)
    return {"jobs":jobs, "body_cap":max_bodies, "encoded_budget":budget,
            "batches":count,"serial_batches":serial,"parallel_batches":count-serial,
            "spawn_count_prediction":spawned,"peak_workers":peak_workers,
            "peak_encoded_batch_bytes":peak_bytes, "peak_batch_bodies":peak_bodies,
            "batch_rows":batches}

def main():
    p=argparse.ArgumentParser()
    p.add_argument("directory",type=Path)
    p.add_argument("--available",type=int,default=9)
    a=p.parse_args()
    baseline=min(64,max(1,a.available))
    rows=[]
    for name,(digest,expected_sum) in FIXTURES.items():
        data=(a.directory/(name+".wasm")).read_bytes()
        if hashlib.sha256(data).hexdigest()!=digest:
            raise ValueError(f"fixture hash mismatch: {name}")
        sizes=body_sizes(data)
        if sum(sizes)!=expected_sum:
            raise ValueError(f"encoded body sum mismatch: {name}")
        adaptive=min(baseline,max(1,(sum(sizes)+131071)//131072))
        row={"workload":name,"input_sha256":digest,"body_count":len(sizes),
             "encoded_body_bytes":sum(sizes),"max_body_bytes":max(sizes),
             "baseline":model(sizes,baseline), "adaptive":model(sizes,adaptive)}
        # A proposed experiment isolates retained batch from concurrency.
        # This is only a modeled plan, not a policy or implementation.
        if name=="lua":
            row["hypothetical_5_workers_128_bodies"]=model(sizes,5,128)
        rows.append(row)
    print(json.dumps({"kind":"static source model, not measured process",
        "source":"lower_batch (b35701a0/e73cb8d), core bodies in input order",
        "available":a.available, "rows":rows},indent=2,sort_keys=True))

if __name__=="__main__":
    main()
