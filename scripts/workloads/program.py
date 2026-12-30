import sys, math, json
assert sys.implementation.name == "cpython"
assert sys.version_info[:3] == (3, 15, 3)
assert math.factorial(25) == 15511210043330985984000000
assert sum(i*i for i in range(11)) == 385
range_sum = eval("sum(range(1000))", {"__builtins__": {"sum": sum, "range": range}})
assert range_sum == 499500
try:
    json.loads("not-json")
except json.JSONDecodeError as err:
    assert err.pos == 0
else:
    raise AssertionError("invalid JSON accepted")
class Counter:
    def __init__(self, n):
        self.n = n

    def __iter__(self):
        yield from range(self.n)
assert list(Counter(4)) == [0, 1, 2, 3]
print(json.dumps({
    "name": sys.implementation.name,
    "range_sum": range_sum,
    "values": [x**3 for x in Counter(5)],
}, sort_keys=True))
