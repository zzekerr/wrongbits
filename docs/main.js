const $ = id => id === 'page' ? document.documentElement : id ? document.getElementById(id) : document
const pool = []
let wasm, timer = 0

const bytes = (p, n) => new Uint8Array(wasm.memory.buffer, p, n)
const str = (p, n) => new TextDecoder().decode(bytes(p, n))

function send(b) {
  if (typeof b === 'string') b = new TextEncoder().encode(b)
  const p = wasm.buf(b.length)
  bytes(p, b.length).set(b)
}

const js = {
  set: (a, n, b, k, c, v) => { $(str(a, n))[str(b, k)] = str(c, v) },
  get: (a, n, b, k) => {
    const v = $(str(a, n))[str(b, k)]
    return typeof v === 'number' ? v : +!!v
  },
  call: (a, n, b, k) => { $(str(a, n))[str(b, k)]?.() },
  draw: (a, n, p, w, h) => {
    const c = $(str(a, n))
    if (c.width !== w || c.height !== h) {
      c.width = w
      c.height = h
    }
    c.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(wasm.memory.buffer, p, w * h * 4), w), 0, 0)
  },
  post: (k, p, n) => pool[k].postMessage(bytes(p, n).slice()),
  link: (p, n) => history.replaceState(null, '', '#' + str(p, n)),
  file: (p, n) => {
    const a = document.createElement('a')
    a.href = URL.createObjectURL(new Blob([bytes(p, n)], { type: 'image/png' }))
    a.download = 'wrongbits.png'
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  },
  later: ms => {
    clearTimeout(timer)
    timer = setTimeout(wasm.save, ms)
  },
}

function listen() {
  const map = $('map'), input = $('formula')
  map.onpointerdown = e => {
    if (e.button) return
    input.blur()
    map.setPointerCapture(e.pointerId)
    wasm.down(e.pointerId, e.offsetX, e.offsetY)
  }
  map.onpointermove = e => wasm.drag(e.pointerId, e.offsetX, e.offsetY, e.pointerType === 'mouse')
  map.onpointerup = map.onpointercancel = e => wasm.up(e.pointerId, e.type === 'pointerup', e.pointerType === 'touch')
  map.onpointerleave = () => wasm.leave()
  map.oncontextmenu = e => {
    e.preventDefault()
    wasm.unpin()
  }
  map.addEventListener('wheel', e => {
    if (wasm.wheel(e.offsetX, e.offsetY, e.deltaY, e.deltaMode, e.ctrlKey)) e.preventDefault()
  }, { passive: false })

  input.oninput = () => {
    send(input.value)
    wasm.input()
  }
  input.onblur = document.onselectionchange = () => setTimeout(wasm.slide)
  input.onkeydown = e => {
    if (e.key === 'Enter' || e.key === 'Escape') input.blur()
    e.stopPropagation()
  }
  onkeydown = e => {
    if (e.ctrlKey || e.altKey || e.metaKey) return
    send(e.key)
    if (wasm.key(e.shiftKey, e.repeat, document.activeElement === document.body)) e.preventDefault()
  }
  $('keys').onclick = e => {
    if (!e.target.id || e.target.id === 'keys') return
    send(e.target.id)
    wasm.button()
    if (e.detail) e.target.blur()
  }
  onhashchange = () => {
    document.activeElement.blur()
    send(location.hash.slice(1))
    wasm.hash()
  }
  onresize = () => wasm.resize(devicePixelRatio)
  new ResizeObserver(onresize).observe($('app'))
}

function fail() {
  $('info').textContent = 'could not load'
}

async function start() {
  const n = Math.min(Math.max(navigator.hardwareConcurrency - 1 || 3, 1), 16)
  for (let i = 0; i < n; i++) {
    const k = pool[i] = new Worker('worker.js')
    k.onerror = fail
    k.onmessage = e => {
      if (!e.data) return wasm.ready(i)
      send(e.data)
      wasm.done(i)
    }
  }
  const mod = await WebAssembly.compileStreaming(fetch('wrongbits.wasm'))
  wasm = (await WebAssembly.instantiate(mod, { js })).exports
  for (const k of pool) k.postMessage(mod)
  send(location.hash.slice(1))
  wasm.start(n, devicePixelRatio)
  listen()
  for (let i = 0; i < 9; i++) setTimeout(() => wasm.thumb(i), 200)
}

start().catch(fail)
