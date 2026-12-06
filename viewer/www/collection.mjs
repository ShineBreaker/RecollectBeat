// Read/merge/write per chart side in one IndexedDB transaction, including across tabs.
let database;
function openRecords() {
  database ??= new Promise((resolve, reject) => {
    const request = indexedDB.open('recollectbeat-just-collection', 1);
    request.onupgradeneeded = () => request.result.createObjectStore('records');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  return database;
}

export async function collectionRecord(key, merge) {
  const db = await openRecords();
  return new Promise((resolve, reject) => {
    const tx = db.transaction('records', merge ? 'readwrite' : 'readonly');
    const store = tx.objectStore('records');
    const request = store.get(key);
    let value;
    let error;
    request.onsuccess = () => {
      value = request.result ?? '{}';
      if (merge) {
        try {
          value = merge(value);
          store.put(value, key);
        } catch (cause) {
          error = cause;
          tx.abort();
        }
      }
    };
    tx.oncomplete = () => resolve(value);
    tx.onabort = () => reject(error ?? tx.error);
  });
}
