//! API 31 的帧预算通知只在渲染线程运行。设备没有 ADPF 服务时照常绘制。

use ndk_sys as ndk;
use std::ptr::{null_mut, NonNull};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering::Relaxed};

static PERIOD: AtomicU64 = AtomicU64::new(1_000_000_000 / 60);
static SIM_TID: AtomicI32 = AtomicI32::new(0);

pub(crate) fn register_sim() {
    // SAFETY: gettid 无参数，只读取调用线程的 ID。
    SIM_TID.store(unsafe { ndk::gettid() }, Relaxed);
}

extern "C" fn refresh(period: i64, _: *mut std::ffi::c_void) {
    if period > 0 {
        PERIOD.store(period as u64, Relaxed);
    }
}

pub(crate) struct DisplayBudget {
    choreographer: NonNull<ndk::AChoreographer>,
    session: Option<NonNull<ndk::APerformanceHintSession>>,
    target: i64,
}

impl DisplayBudget {
    pub(crate) fn new(choreographer: *mut ndk::AChoreographer) -> Option<Self> {
        let choreographer = NonNull::new(choreographer)?;
        // SAFETY: 创建和销毁都在拥有该 choreographer 的 looper 上，回调只写静态原子量。
        unsafe {
            ndk::AChoreographer_registerRefreshRateCallback(
                choreographer.as_ptr(),
                Some(refresh),
                null_mut(),
            );
        }
        Some(Self {
            choreographer,
            session: None,
            target: 0,
        })
    }

    pub(crate) fn period() -> u128 {
        u128::from(PERIOD.load(Relaxed))
    }

    pub(crate) fn report(&mut self, work_ns: u128, period: u128) {
        let target = period as i64;
        let sim = SIM_TID.load(Relaxed);
        if sim == 0 || work_ns == 0 {
            return;
        }
        // SAFETY: manager 由系统持有，线程 ID 数组只在同步创建时借用。
        // 会话只在本线程更新和释放，不支持提示的设备只尝试一次。
        unsafe {
            if self.target == 0 {
                self.target = target;
                let Some(manager) = NonNull::new(ndk::APerformanceHint_getManager()) else {
                    return;
                };
                let ids = [sim, ndk::gettid()];
                self.session = NonNull::new(ndk::APerformanceHint_createSession(
                    manager.as_ptr(),
                    ids.as_ptr(),
                    ids.len(),
                    target,
                ));
            }
            if let Some(session) = self.session {
                if self.target != target {
                    self.target = target;
                    ndk::APerformanceHint_updateTargetWorkDuration(session.as_ptr(), target);
                }
                if ndk::APerformanceHint_reportActualWorkDuration(session.as_ptr(), work_ns as i64)
                    != 0
                {
                    ndk::APerformanceHint_closeSession(session.as_ptr());
                    self.session = None;
                }
            }
        }
    }
}

impl Drop for DisplayBudget {
    fn drop(&mut self) {
        // SAFETY: 注销使用与注册完全相同的回调和数据，仍持有的会话由此处唯一释放。
        unsafe {
            ndk::AChoreographer_unregisterRefreshRateCallback(
                self.choreographer.as_ptr(),
                Some(refresh),
                null_mut(),
            );
            if let Some(session) = self.session.take() {
                ndk::APerformanceHint_closeSession(session.as_ptr());
            }
        }
    }
}
