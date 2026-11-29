const DATABASE = "bromine";
const STORE = "handles";
const PROJECT_KEY = "project";
const VERSION = 1;

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(DATABASE, VERSION);
    request.onupgradeneeded = () => {
      request.result.createObjectStore(STORE);
    };
    request.onsuccess = () => {
      resolve(request.result);
    };
    request.onerror = () => {
      reject(request.error ?? new Error("cannot open storage"));
    };
  });
}

async function run<T>(
  mode: IDBTransactionMode,
  action: (store: IDBObjectStore) => IDBRequest<T>,
): Promise<T> {
  const database = await open();
  try {
    return await new Promise<T>((resolve, reject) => {
      const request = action(database.transaction(STORE, mode).objectStore(STORE));
      request.onsuccess = () => {
        resolve(request.result);
      };
      request.onerror = () => {
        reject(request.error ?? new Error("storage request failed"));
      };
    });
  } finally {
    database.close();
  }
}

export async function rememberedProject(): Promise<FileSystemDirectoryHandle | undefined> {
  try {
    const value: unknown = await run("readonly", (store) => store.get(PROJECT_KEY));
    return value instanceof FileSystemDirectoryHandle ? value : undefined;
  } catch {
    return undefined;
  }
}

export async function rememberProject(handle: FileSystemDirectoryHandle): Promise<void> {
  try {
    await run("readwrite", (store) => store.put(handle, PROJECT_KEY));
  } catch {
    return;
  }
}
