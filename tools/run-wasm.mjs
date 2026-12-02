import { readFileSync, readSync, writeSync } from "node:fs";

const args = process.argv.slice(3);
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
function input() {
  let c = byte();
  while (c === 32 || c === 9) c = byte();
  const neg = c === 45;
  if (neg || c === 43) c = byte();
  if (c < 48 || c > 57) fail(65, "expected integer");
  let n = 0n;
  const max = neg ? 1n << 63n : (1n << 63n) - 1n;
  do {
    n = n * 10n + BigInt(c - 48);
    if (n > max) fail(65, "integer out of range");
    c = byte();
  } while (c >= 48 && c <= 57);
  while (c === 32 || c === 9 || c === 13) c = byte();
  if (c !== 10 && c !== -1) fail(65, "expected end of line");
  return neg ? -n : n;
}
const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), { env: {
  write(p,n) { process.stdout.write(Buffer.from(instance.exports.memory.buffer,p,n)); },
  fleon_read_int: input,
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
}});
(instance.exports.fleon_main ?? instance.exports.main)();
