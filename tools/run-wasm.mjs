import { readFileSync } from "node:fs";

const { instance } = await WebAssembly.instantiate(readFileSync(process.argv[2]), {
  env: {
    write(address, length) {
      process.stdout.write(Buffer.from(instance.exports.memory.buffer, address, length));
    },
  },
});
instance.exports.main();
