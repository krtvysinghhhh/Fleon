import { readFileSync, readSync, writeSync } from "node:fs";

const args = process.argv.slice(3);
const allocations = new Map();
const free = [];
const failAfter = process.env.FLEON_ALLOC_FAIL_AFTER === undefined ? Infinity : Number(process.env.FLEON_ALLOC_FAIL_AFTER);
let allocationCount = 0, heap = 0;
const buffer = Buffer.alloc(4096);
let pos = 0, end = 0;
function byte() {
  if (pos === end) {
    end = readSync(0, buffer, 0, buffer.length, null);
    pos = 0;
    if (!end) return -1;
  }
  return buffer[pos++];
}
function fail(status, message) {
  writeSync(2, `fleon: ${message}\n`);
  process.exit(status);
}
function tryInput() {
  let c = byte();
  while (c === 32 || c === 9) c = byte();
  if (c === -1) return [0n, 1n];
  const neg = c === 45;
  if (neg || c === 43) c = byte();
  if (c < 48 || c > 57) {
    while (c !== 10 && c !== -1) c = byte();
    return [0n, 2n];
  }
  let n = 0n;
  const max = neg ? 1n << 63n : (1n << 63n) - 1n;
  let invalid = false;
  do {
    n = n * 10n + BigInt(c - 48);
    if (n > max) invalid = true;
    c = byte();
  } while (c >= 48 && c <= 57);
  while (c === 32 || c === 9 || c === 13) c = byte();
  if (c !== 10 && c !== -1) {
    invalid = true;
    while (c !== 10 && c !== -1) c = byte();
  }
  return invalid ? [0n, 2n] : [neg ? -n : n, 0n];
}
function input() {
  const [value, error] = tryInput();
  if (error) fail(65, "expected a signed 64-bit decimal integer on stdin");
  return value;
}
let instance;
const env = {
  write(p,n) { process.stdout.write(Buffer.from(instance.exports.memory.buffer,p,n)); },
  fleon_read_int: input,
  fleon_try_read_int(valuePointer, errorPointer) {
    const [value, error] = tryInput();
    const memory = new DataView(instance.exports.memory.buffer);
    memory.setBigInt64(valuePointer, value, true);
    memory.setBigInt64(errorPointer, error, true);
  },
  fleon_alloc(size) {
    size = Math.ceil((size >>> 0) / 8) * 8;
    if (!size || size >= 2 ** 32) return 0;
    if (allocationCount >= failAfter) return 0;
    const available = free.findIndex(block => block.size >= size);
    let pointer;
    if (available >= 0) {
      const block = free[available];
      pointer = block.pointer;
      if (block.size === size) free.splice(available, 1);
      else { block.pointer += size; block.size -= size; }
    } else {
      if (!heap) {
        const base = instance.exports.__heap_base;
        heap = Number(base instanceof WebAssembly.Global ? base.value : base);
      }
      pointer = Math.ceil(heap / 8) * 8;
      const next = pointer + size;
      if (next > 2 ** 32) return 0;
      const pages = Math.ceil((next - instance.exports.memory.buffer.byteLength) / 65536);
      if (pages > 0) {
        try { instance.exports.memory.grow(pages); } catch { return 0; }
      }
      heap = next;
    }
    ++allocationCount;
    allocations.set(pointer, size);
    return pointer;
  },
  fleon_realloc(pointer, oldSize, newSize) {
    pointer >>>= 0;
    oldSize = Math.ceil((oldSize >>> 0) / 8) * 8;
    newSize = Math.ceil((newSize >>> 0) / 8) * 8;
    if (!pointer) return env.fleon_alloc(newSize);
    if (allocations.get(pointer) !== oldSize) fail(70, "invalid allocation resize");
    const next = env.fleon_alloc(newSize);
    if (!next) return 0;
    new Uint8Array(instance.exports.memory.buffer).copyWithin(next, pointer, pointer + oldSize);
    env.fleon_free(pointer, oldSize);
    return next;
  },
  fleon_free(pointer, size) {
    pointer >>>= 0;
    if (!pointer) return;
    const actual = allocations.get(pointer);
    if (actual === undefined || actual !== Math.ceil((size >>> 0) / 8) * 8) fail(70, "invalid or duplicate allocation release");
    allocations.delete(pointer);
    free.push({pointer, size: actual});
  },
  fleon_assert_no_leaks() {},
  fleon_argc: () => BigInt(args.length),
  fleon_arg_int(index) {
    const s = args[Number(index)];
    if (s === undefined || !/^[+-]?[0-9]+$/.test(s)) fail(65, "invalid integer argument");
    const n = BigInt(s);
    if (BigInt.asIntN(64,n) !== n) fail(65, "integer out of range");
    return n;
  },
  fleon_print_int(n) { writeSync(1, n.toString() + "\n"); },
  fleon_print_text(p,n) {
    writeSync(1,Buffer.from(instance.exports.memory.buffer,p,n));
    writeSync(1,"\n");
  },
  fleon_fault() { fail(66,"integer arithmetic fault"); },
  fleon_depth_fault() { fail(1,"call depth exceeded"); },
};
({ instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), { env }));
(instance.exports.fleon_main ?? instance.exports.main)();
if (allocations.size) fail(70, "owned allocation leaked");
