//! 控制端持有全部快照，回调只借用原子指针。写者不等待活跃读者，旧快照延迟到空闲时回收。

use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub(crate) struct Published<T> {
    current: AtomicPtr<T>,
    readers: AtomicUsize,
    // 仅控制端访问。最后一项是当前快照（若有），前面是等待回收的快照。
    owned: Mutex<Vec<Arc<T>>>,
}

impl<T> Published<T> {
    pub(crate) fn new() -> Self {
        Self {
            current: AtomicPtr::new(ptr::null_mut()),
            readers: AtomicUsize::new(0),
            owned: Mutex::new(Vec::new()),
        }
    }

    pub(crate) fn publish(&self, next: Option<Arc<T>>) {
        let mut owned = self.owned.lock().unwrap_or_else(|e| e.into_inner());
        let pointer = if let Some(snapshot) = next {
            let pointer = Arc::as_ptr(&snapshot).cast_mut();
            owned.push(snapshot);
            pointer
        } else {
            ptr::null_mut()
        };
        self.current.store(pointer, Ordering::SeqCst);
        self.recycle(&mut owned);
    }

    pub(crate) fn reclaim(&self) {
        let mut owned = self.owned.lock().unwrap_or_else(|e| e.into_inner());
        self.recycle(&mut owned);
    }

    fn recycle(&self, owned: &mut Vec<Arc<T>>) {
        // 在写端锁内检查，不能让另一个写者在检查与释放之间退役更多快照。
        if self.readers.load(Ordering::SeqCst) == 0 {
            let keep = usize::from(!self.current.load(Ordering::Relaxed).is_null());
            owned.drain(..owned.len() - keep);
        }
    }

    pub(crate) fn borrow(&self) -> Borrow<'_, T> {
        self.readers.fetch_add(1, Ordering::SeqCst);
        Borrow {
            owner: self,
            pointer: self.current.load(Ordering::SeqCst),
        }
    }
}

pub(crate) struct Borrow<'a, T> {
    owner: &'a Published<T>,
    pointer: *const T,
}

impl<T> Borrow<'_, T> {
    pub(crate) fn get(&self) -> Option<&T> {
        // SAFETY: 读旧指针前已增加计数；替换指针后才检查读者。全序保证借用结束前
        // 旧指针对应的 Arc 一定仍在 owned 内。返回的引用不能活过守卫。
        unsafe { self.pointer.as_ref() }
    }
}

impl<T> Drop for Borrow<'_, T> {
    fn drop(&mut self) {
        self.owner.readers.fetch_sub(1, Ordering::SeqCst);
    }
}
