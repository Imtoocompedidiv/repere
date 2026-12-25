// The engine compiled from Rust, and how to pass text to it.

interface Exports {
  memory: WebAssembly.Memory;
  room(size: number): number;
  open_index(at: number, size: number): void;
  give(from: number, at: number, size: number): void;
  bring?(at: number, size: number): void;
  ask(at: number, size: number): number;
  answer_at(): number;
}

export class Engine {
  #exports: Exports;

  private constructor(exports: Exports) {
    this.#exports = exports;
  }

  static async load(source: Response | Promise<Response>): Promise<Engine> {
    const { instance } = await WebAssembly.instantiateStreaming(source, {});
    return new Engine(instance.exports as unknown as Exports);
  }

  #write(bytes: Uint8Array): [at: number, size: number] {
    const at = this.#exports.room(bytes.length);
    new Uint8Array(this.#exports.memory.buffer).set(bytes, at);
    return [at, bytes.length];
  }

  open(root: Uint8Array): void {
    this.#exports.open_index(...this.#write(root));
  }

  give(from: number, bytes: Uint8Array): void {
    this.#exports.give(from, ...this.#write(bytes));
  }

  bring(documents: string): void {
    this.#exports.bring?.(...this.#write(new TextEncoder().encode(documents)));
  }

  ask(question: string): { done: unknown } | { need: [from: number, to: number][] } {
    const size = this.#exports.ask(...this.#write(new TextEncoder().encode(question)));
    const answer = new Uint8Array(this.#exports.memory.buffer, this.#exports.answer_at(), size);
    return JSON.parse(new TextDecoder().decode(answer));
  }
}
