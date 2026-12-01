//! The render thread and the command channel that reaches it from JNI.
//!
//! The thread runs an `ALooper` so both wake-ups arrive as fd events on one poll: the
//! choreographer's vsync dispatch and the shell's wake pipe. Commands themselves travel over a
//! channel; the pipe only breaks the poll.

use std::fs::File;
use std::io::{pipe, Read, Write};
use std::mem::ManuallyDrop;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use log::{error, info, warn};
use ndk::looper::{FdEvent, ThreadLooper};
use ndk::native_window::NativeWindow;
use ndk_sys::{AChoreographer, AChoreographer_getInstance, AChoreographer_postFrameCallback64};
use rbrender::Renderer;

/// Control message from the Java thread to the render thread.
pub enum Command {
    /// Present to this window from now on; `None` releases the current one (surface destroyed).
    SetSurface(Option<NativeWindow>),
}

/// Handle the JNI bridge uses to reach the render thread.
struct Shell {
    tx: Sender<Command>,
    /// Write end of the wake pipe; the render looper drains the read end.
    wake: File,
}

static SHELL: OnceLock<Shell> = OnceLock::new();
/// Set from the choreographer callback (same thread, inside the poll); the loop renders on it.
static FRAME_DUE: AtomicBool = AtomicBool::new(false);

/// Starts the render thread once per process. Later calls are no-ops.
pub fn init() {
    if SHELL.get().is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let (wake_read, wake_write) = pipe().expect("wake pipe");
    thread::Builder::new()
        .name("rb-render".into())
        .spawn(move || run(rx, wake_read.into()))
        .expect("spawn render thread");
    let _ = SHELL.set(Shell {
        tx,
        wake: File::from(OwnedFd::from(wake_write)),
    });
}

/// Queues a command and wakes the render thread. Returns `false` if it could not be delivered.
pub fn send(command: Command) -> bool {
    let Some(shell) = SHELL.get() else {
        warn!("nativeInit was not called; command dropped");
        return false;
    };
    if shell.tx.send(command).is_err() {
        error!("render thread is gone; command dropped");
        return false;
    }
    let mut byte = [0u8; 1];
    // `&File` implements `Write`; the shell is shared, so the fd is never borrowed mutably.
    (&shell.wake).write_all(&mut byte).is_ok()
}

extern "C" fn frame_callback(_frame_time_nanos: i64, _data: *mut core::ffi::c_void) {
    FRAME_DUE.store(true, Ordering::SeqCst);
}

/// What the render thread currently presents to. Dropped before the window reference is released.
struct Presenter {
    renderer: Renderer,
    window: NativeWindow,
    width: u32,
    height: u32,
    /// A choreographer callback is outstanding; none is posted until it fires.
    posted: bool,
}

impl Presenter {
    fn new(window: NativeWindow) -> Result<Presenter, String> {
        let width = window.width().max(1) as u32;
        let height = window.height().max(1) as u32;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        // An `ANativeWindow` carries no display handle, and `ndk::NativeWindow` only implements
        // `HasWindowHandle`; wgpu-core refuses a surface that has no display handle from either
        // the instance or the target, so the Android empty marker is supplied explicitly. SAFETY:
        // the raw window handle must outlive the surface — `Presenter` keeps `window` alive and
        // drops `renderer` first. The surface is claimed for `'static` because the presenter, not
        // a borrow, owns the window.
        let target = wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle: Some(wgpu::rwh::RawDisplayHandle::Android(
                wgpu::rwh::AndroidDisplayHandle::new(),
            )),
            raw_window_handle: wgpu::rwh::RawWindowHandle::AndroidNdk(
                wgpu::rwh::AndroidNdkWindowHandle::new(window.ptr().cast()),
            ),
        };
        let surface = unsafe { instance.create_surface_unsafe(target) }
            .map_err(|e| format!("surface: {e}"))?;
        let renderer =
            Renderer::new(&instance, surface, width, height).map_err(|e| e.to_string())?;
        info!(
            "presenter ready: {} on {}x{}",
            renderer.backend(),
            width,
            height
        );
        Ok(Presenter {
            renderer,
            window,
            width,
            height,
            posted: false,
        })
    }

    fn post_frame(&mut self, choreographer: *mut AChoreographer) {
        if self.posted {
            return;
        }
        // SAFETY: `choreographer` is the process-lifetime instance obtained on this thread; the
        // callback only flips a static flag and reads no pointer state.
        unsafe {
            AChoreographer_postFrameCallback64(
                choreographer,
                Some(frame_callback),
                std::ptr::null_mut(),
            )
        };
        self.posted = true;
    }

    fn render(&mut self) {
        let width = self.window.width().max(1) as u32;
        let height = self.window.height().max(1) as u32;
        if (width, height) != (self.width, self.height) {
            self.renderer.resize(width, height);
            self.width = width;
            self.height = height;
        }
        // No scene yet (milestone A0): the playfield background proves surface, pipeline and
        // scissor end to end.
        self.renderer.render(None, true);
    }
}

fn run(rx: Receiver<Command>, wake_read: OwnedFd) {
    let looper = ThreadLooper::prepare();
    looper
        .add_fd_with_callback(wake_read.as_fd(), FdEvent::INPUT, |fd, _| {
            // The pipe is blocking, so read once per event; leftovers re-trigger this callback.
            // `File::from_raw_fd` on a borrowed fd must not close it, hence the `ManuallyDrop`.
            let mut reader = ManuallyDrop::new(unsafe { File::from_raw_fd(fd.as_raw_fd()) });
            let mut sink = [0u8; 16];
            let _ = reader.read(&mut sink);
            true
        })
        .expect("register wake pipe with the render looper");

    // SAFETY: called on a thread that owns a looper; the instance lives for the process.
    let choreographer = unsafe { AChoreographer_getInstance() };
    if choreographer.is_null() {
        // Unreachable on minSdk 31 (API 24+); surfaced rather than unwrapped.
        error!("AChoreorer_getInstance returned null; frames will not be paced");
    }

    let mut presenter: Option<Presenter> = None;
    loop {
        match presenter.as_mut() {
            Some(current) => {
                if !choreographer.is_null() {
                    current.post_frame(choreographer);
                }
                // vsync normally wakes us; the timeout is a watchdog for displays going away.
                let _ = looper.poll_once_timeout(Duration::from_millis(250));
            }
            // Nothing to present: sleep until the shell sends a command.
            None => {
                let _ = looper.poll_once();
            }
        }

        loop {
            match rx.try_recv() {
                Ok(Command::SetSurface(Some(window))) => {
                    presenter = match Presenter::new(window) {
                        Ok(current) => Some(current),
                        Err(message) => {
                            error!("presenter failed: {message}");
                            None
                        }
                    };
                }
                Ok(Command::SetSurface(None)) => {
                    if presenter.take().is_some() {
                        info!("surface released");
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    info!("shell dropped; render thread exits");
                    return;
                }
            }
        }

        if FRAME_DUE.swap(false, Ordering::SeqCst) {
            if let Some(current) = presenter.as_mut() {
                current.posted = false;
                current.render();
            }
        }
    }
}
