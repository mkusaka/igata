const inventory = [{ key: "A", count: 2 }, { key: "B", count: 5 }];
const decoded = JSON.parse(JSON.stringify(inventory));
const totals = new Map(decoded.map(({ key, count }) => [key, count * 6]));
function* values() { yield* totals.values(); }
let caught = false;
try { JSON.parse("{"); } catch (err) { caught = err instanceof SyntaxError; }
const sum = [...values()].reduce((acc, v) => acc + v, 0);
if (!caught || sum !== 42) throw new Error("bad result");
console.log("SpiderMonkey " + sum);
