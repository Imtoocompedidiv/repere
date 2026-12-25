// The visitor's documents, kept by the browser between visits.

export interface Document {
  title: string;
  text: string;
}

function store<T>(mode: IDBTransactionMode, act: (documents: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    const opening = indexedDB.open("repere", 1);
    opening.onupgradeneeded = () => opening.result.createObjectStore("documents", { keyPath: "title" });
    opening.onerror = () => reject(opening.error);
    opening.onsuccess = () => {
      const transaction = opening.result.transaction("documents", mode);
      const request = act(transaction.objectStore("documents"));
      transaction.oncomplete = () => {
        opening.result.close();
        resolve(request.result);
      };
      transaction.onerror = () => reject(transaction.error);
    };
  });
}

/** Without storage, as in some private windows, documents last as long as the page. */
export const kept = (): Promise<Document[]> => store("readonly", (s) => s.getAll() as IDBRequest<Document[]>).catch(() => []);
export const keep = (document: Document) => store("readwrite", (s) => s.put(document)).catch(() => {});
export const forget = (title: string) => store("readwrite", (s) => s.delete(title)).catch(() => {});

/** Nothing when the file is not text: a zero byte, or bytes that are not UTF-8 nor Windows-1252 prose. */
export async function readFile(file: File): Promise<Document | null> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (bytes.subarray(0, 4096).includes(0)) return null;
  let text: string;
  try {
    text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    text = new TextDecoder("windows-1252").decode(bytes);
  }
  const strange = text.match(/[\u0000-\u0008\u000e-\u001f]/g)?.length ?? 0;
  return strange * 100 > text.length ? null : { title: file.name, text };
}
