import { ConsoleStdout, File, OpenFile, PreopenDirectory, WASI } from "@bjorn3/browser_wasi_shim";

const MODULE_URL = "web/bromine_web.wasm";
const LENGTH_BITS = 32n;
const LENGTH_MASK = 0xffffffffn;

interface HostExports {
  readonly memory: WebAssembly.Memory;
  bromine_alloc(length: number): number;
  bromine_free(pointer: number, length: number): void;
  bromine_call(pointer: number, length: number): bigint;
}

export type HostReply = { readonly messages: unknown[] } | { readonly error: string };

export class HostModule {
  private constructor(private readonly exports: HostExports) {}

  static async load(root: PreopenDirectory): Promise<HostModule> {
    const fds = [
      new OpenFile(new File([])),
      ConsoleStdout.lineBuffered((line) => {
        console.log(line);
      }),
      ConsoleStdout.lineBuffered((line) => {
        console.warn(line);
      }),
      root,
    ];
    const wasi = new WASI([], [], fds, { debug: false });
    const source = await WebAssembly.compileStreaming(fetch(new URL(MODULE_URL, document.baseURI)));
    const instance = await WebAssembly.instantiate(source, {
      wasi_snapshot_preview1: wasi.wasiImport,
    });
    wasi.initialize(instance as { exports: { memory: WebAssembly.Memory } });
    return new HostModule(instance.exports as unknown as HostExports);
  }

  call(request: unknown): HostReply {
    const exports = this.exports;
    const bytes = new TextEncoder().encode(JSON.stringify(request));
    const pointer = exports.bromine_alloc(bytes.length);
    new Uint8Array(exports.memory.buffer, pointer, bytes.length).set(bytes);
    const packed = exports.bromine_call(pointer, bytes.length);
    exports.bromine_free(pointer, bytes.length);
    const replyPointer = Number(packed >> LENGTH_BITS);
    const replyLength = Number(packed & LENGTH_MASK);
    const text = new TextDecoder().decode(
      new Uint8Array(exports.memory.buffer, replyPointer, replyLength).slice(),
    );
    exports.bromine_free(replyPointer, replyLength);
    return JSON.parse(text) as HostReply;
  }
}
