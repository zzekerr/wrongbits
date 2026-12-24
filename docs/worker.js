let wasm

onmessage = async ({ data: m }) => {
  if (m instanceof WebAssembly.Module) {
    const js = Object.fromEntries(WebAssembly.Module.imports(m).map(i => [i.name, () => 0]))
    wasm = (await WebAssembly.instantiate(m, { js })).exports
    postMessage(0)
    return
  }
  const p = wasm.buf(m.length)
  new Uint8Array(wasm.memory.buffer, p, m.length).set(m)
  const n = wasm.work(), out = new Uint8Array(wasm.memory.buffer, wasm.out(), n).slice()
  postMessage(out, [out.buffer])
}
