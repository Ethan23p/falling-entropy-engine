// Compiles WGSL files with Tint, the compiler browsers use. Native builds use naga, which accepts some
// code that browsers reject (e.g. mixing << and | without parentheses), so a green native build can
// still be a black screen on the web. Needs the `webgpu` npm package (Dawn for Node) on NODE_PATH.
// Usage: node tools/check-wgsl.cjs apps/sand/src/*.wgsl
const fs = require("fs");
const { create, globals } = require("webgpu");

(async () => {
  Object.assign(globalThis, globals);
  const adapter = await create(["backend=null"]).requestAdapter();
  const device = await adapter.requestDevice();
  let failed = 0;
  for (const file of process.argv.slice(2)) {
    const module = device.createShaderModule({ code: fs.readFileSync(file, "utf8") });
    const errors = (await module.getCompilationInfo()).messages.filter((m) => m.type === "error");
    for (const m of errors) console.log(`::error file=${file},line=${m.lineNum},col=${m.linePos}::${m.message}`);
    console.log(`${file}: ${errors.length ? "FAILED" : "ok"}`);
    failed += errors.length;
  }
  device.destroy();
  process.exit(failed ? 1 : 0);
})();
