#!/usr/bin/env python3
"""Exact time-budget reservation for the same giant build cap."""
import math
WHOLE_INTERNAL=149*60
GIANT_BUILD=120*60
GIANT_EXECUTE=600
REPORT=180
def need(ok,reason):
    if not ok:raise ValueError(reason)
def finite(x):return type(x) in (int,float) and math.isfinite(x)
def remaining(start,now):
    need(finite(start) and finite(now) and now>=start,'clock_monotonic')
    return WHOLE_INTERNAL-(now-start)
def admit(avail,name,budget):
    need(finite(avail) and 0<avail<=WHOLE_INTERNAL and finite(budget) and budget>0,'budget_shape')
    if name=='official-build':need(budget==GIANT_BUILD,'unchanged_giant_build_cap')
    reserve=(GIANT_EXECUTE+REPORT) if name=='official-build' else REPORT
    need(avail>=budget+reserve,'remaining_budget_refused')
    return {'remaining_seconds_floor':int(avail),'required_seconds':budget+reserve,
            'build_budget_seconds':budget,'execute_reserve_seconds':GIANT_EXECUTE if name=='official-build' else 0,
            'report_reserve_seconds':REPORT}
def execute_admit(avail):
    need(finite(avail) and GIANT_EXECUTE+REPORT<=avail<=WHOLE_INTERNAL,'remaining_execute_budget_refused')
