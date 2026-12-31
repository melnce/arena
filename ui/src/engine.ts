/** The engine, loaded once: the page and all of its workers run on the same one. */
import init from "../pkg/arena_wasm.js";
import engineUrl from "../pkg/arena_wasm_bg.wasm?url";

let engine: WebAssembly.Module | null = null;

export async function loadEngine(): Promise<void> {
  engine = await WebAssembly.compileStreaming(fetch(engineUrl));
  await init({ module_or_path: engine });
}

/** For a worker, see `newWorker` in bot-client.ts. */
export function loadedEngine(): WebAssembly.Module {
  if (!engine) throw new Error("the engine has not been loaded");
  return engine;
}
