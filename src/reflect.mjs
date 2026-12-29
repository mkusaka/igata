// Pass a precompiled module so the embedder retains control over code loading.
// Function selection is explicit. No string compilation or implicit fetches.
export async function bind(module, imports = {}, { suspend = [], promising = [] } = {}) {
  if (!(module instanceof WebAssembly.Module)) throw new TypeError("expected a compiled WebAssembly.Module");
  if ((suspend.length || promising.length) &&
      (!WebAssembly.Suspending || !WebAssembly.promising)) {
    throw new TypeError("JavaScript Promise Integration unavailable");
  }
  const linked = Object.create(null);
  for (const entry of descriptor.imports) {
    const { module: ns, name, kind } = entry;
    if (!Object.hasOwn(imports, ns) || !Object.hasOwn(imports[ns], name)) {
      throw new TypeError(`missing import ${ns}.${name}`);
    }
    const space = linked[ns] ??= Object.create(null);
    const value = imports[ns][name];
    space[name] = kind === "function" && suspend.some(([m, n]) => ns === m && name === n)
      ? new WebAssembly.Suspending(value) : value;
  }
  const instance = await WebAssembly.instantiate(module, linked);
  const api = Object.assign(Object.create(null), instance.exports);
  for (const name of promising) {
    if (typeof api[name] !== "function") throw new TypeError(`unknown export ${name}`);
    api[name] = WebAssembly.promising(api[name]);
  }
  return { instance, exports: api };
}
