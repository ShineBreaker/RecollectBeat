use super::*;
use jni::objects::{JClass, JMethodID};
use jni::JValue;

/// The registered `HitSfxPlayer` object (Kotlin singleton) and its resolved method id, or none
/// before install. Keeping the method id avoids a class and method lookup on every hit.
struct RegisteredHitPlayer {
    // A cached JMethodID stays valid only while its declaring class remains loaded.
    _class: Global<JClass<'static>>,
    player: Global<JObject<'static>>,
    play_hit: JMethodID,
}

static HIT_SFX_PLAYER: std::sync::Mutex<Option<RegisteredHitPlayer>> = std::sync::Mutex::new(None);

/// Upcall failures are expected to be impossible after registration; log the first
/// one only so a broken player cannot spam the log on every hit.
static HIT_POOL_UPCALL_FAILED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Decode the complete preset on the caller's IO thread, never on the render thread.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeInstallHitSfx<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    candidates: JString<'local>,
) -> JString<'local> {
    let outcome = env
        .with_env(|env| {
            let json = candidates.try_to_string(env)?;
            Ok::<_, jni::errors::Error>(crate::sfx_bank::install(&shell::sfx_bank(), &json))
        })
        .into_outcome();
    let reply = match outcome {
        Outcome::Ok(Ok(paths)) => serde_json::json!({
            "ok": true, "installed": paths.keys().collect::<Vec<_>>(), "paths": paths
        }),
        Outcome::Ok(Err(error)) => serde_json::json!({"ok": false, "error": error}),
        Outcome::Err(error) => serde_json::json!({"ok": false, "error": error.to_string()}),
        Outcome::Panic(_) => serde_json::json!({"ok": false, "error": "JNI operation panicked"}),
    };
    json_string(&mut env, &reply)
}

/// Registers the Kotlin `HitSfxPlayer` singleton the hit-sound thread calls back
/// into for one-shot judgement sounds (SoundPool low-latency path; see
/// `queue_hit_via_pool`). Registration also starts that thread.
#[unsafe(no_mangle)]
extern "system" fn Java_io_recollectbeat_player_RbPlayer_nativeSetHitSfxPlayer<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    player: JObject<'local>,
) {
    let outcome = env
        .with_env(|env| -> Result<RegisteredHitPlayer, jni::errors::Error> {
            let class = env.get_object_class(&player)?;
            let play_hit = env.get_method_id(
                &class,
                jni::jni_str!("playHit"),
                jni::jni_sig!("(Ljava/lang/String;F)Z"),
            )?;
            let class = env.new_global_ref(class)?;
            let player = env.new_global_ref(player)?;
            Ok(RegisteredHitPlayer {
                _class: class,
                player,
                play_hit,
            })
        })
        .into_outcome();
    match outcome {
        Outcome::Ok(player) => {
            if let Ok(mut slot) = HIT_SFX_PLAYER.lock() {
                *slot = Some(player);
                hit_queue();
            }
        }
        Outcome::Err(error) => log::error!("hit sfx player registration failed: {error}"),
        Outcome::Panic(_) => log::error!("hit sfx player registration panicked"),
    }
}

/// One queued tap sound. `fallback` is the mixer bank entry, played by the hit
/// thread when SoundPool has no loaded slot or the upcall fails, so a hit never
/// goes silent because the fast path missed it.
struct HitPlayJob {
    key: String,
    gain: f32,
    fallback: Option<(Arc<rbaudio::Mixer>, Arc<rbaudio::Pcm>)>,
}

static HIT_QUEUE: std::sync::OnceLock<std::sync::mpsc::SyncSender<HitPlayJob>> =
    std::sync::OnceLock::new();

/// The job sender, starting the hit-sound thread on first use. The thread owns
/// the JVM attachment and every SoundPool upcall: doing those synchronously on
/// the render thread (attach checks, method lookup, SoundPool's binder call)
/// stalls the frame exactly on hits, which reads as tap stutter.
fn hit_queue() -> &'static std::sync::mpsc::SyncSender<HitPlayJob> {
    HIT_QUEUE.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<HitPlayJob>(256);
        if let Err(error) = std::thread::Builder::new()
            .name("rb-hit-sfx".into())
            .spawn(move || hit_sfx_thread(rx))
        {
            log::warn!("hit sfx thread spawn failed ({error}); taps stay on the mixer");
        }
        tx
    })
}

fn hit_sfx_thread(rx: std::sync::mpsc::Receiver<HitPlayJob>) {
    let Some(vm) = JAVA_VM.get() else {
        return;
    };
    // One permanent attachment for the thread's life; the callback ends only
    // when every sender is gone (processshutdown), which never happens here.
    let _ = vm.attach_current_thread(|env| -> Result<(), jni::errors::Error> {
        raise_hit_thread_priority(env);
        while let Ok(job) = rx.recv() {
            play_hit_job(env, &job);
        }
        Ok(())
    });
}

/// Ask Android for the urgent-audio scheduling class on the hit-sound thread.
///
/// The thread only wakes to make one JNI call and one `SoundPool.play`; running it at the
/// default priority lets a busy render thread delay that wakeup by several milliseconds.
fn raise_hit_thread_priority(env: &mut jni::Env) {
    // android.os.Process.THREAD_PRIORITY_URGENT_AUDIO, falling back to
    // THREAD_PRIORITY_AUDIO on devices that refuse the top class for app-owned threads.
    for priority in [-19, -16] {
        let result = env.with_local_frame(8, |env| -> Result<(), jni::errors::Error> {
            if let Err(error) = env.call_static_method(
                jni::jni_str!("android/os/Process"),
                jni::jni_str!("setThreadPriority"),
                jni::jni_sig!("(I)V"),
                &[JValue::Int(priority)],
            ) {
                if env.exception_check() {
                    env.exception_clear();
                }
                return Err(error);
            }
            Ok(())
        });
        match result {
            Ok(()) => return,
            Err(error) => log::debug!("hit sfx thread priority {priority} refused: {error}"),
        }
    }
}

fn play_hit_job(env: &mut jni::Env, job: &HitPlayJob) {
    let sounded = hit_sfx_player_sounded(env, job);
    if !sounded {
        if let Some((mixer, pcm)) = &job.fallback {
            mixer.trigger_gain(Arc::clone(pcm), job.gain);
        }
    }
}

fn hit_sfx_player_sounded(env: &mut jni::Env, job: &HitPlayJob) -> bool {
    let Ok(slot) = HIT_SFX_PLAYER.lock() else {
        return false;
    };
    let Some(player) = slot.as_ref() else {
        return false;
    };
    env.with_local_frame(16, |env| -> Result<bool, jni::errors::Error> {
        let result = (|| -> Result<bool, jni::errors::Error> {
            let key_string = env.new_string(&job.key)?;
            let args = [
                JValue::Object(&key_string).as_jni(),
                JValue::Float(job.gain).as_jni(),
            ];
            // SAFETY: `play_hit` was resolved from the registered player's class at install
            // time, and `args` matches the `(Ljava/lang/String;F)Z` signature it was fetched
            // with.
            let value = unsafe {
                env.call_method_unchecked(
                    &player.player,
                    player.play_hit,
                    jni::signature::JavaType::Primitive(jni::signature::Primitive::Boolean),
                    &args,
                )?
            };
            value.z()
        })();
        match result {
            Ok(sounded) => Ok(sounded),
            Err(error) => {
                if env.exception_check() {
                    env.exception_clear();
                }
                if !HIT_POOL_UPCALL_FAILED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    log::warn!("hit sfx SoundPool upcall failed ({error}); mixing taps instead");
                }
                Ok(false)
            }
        }
    })
    .unwrap_or(false)
}

/// Queues one tap sound for the hit-sound thread without blocking the caller.
/// Returns false when the queue is unavailable or full — the caller then plays
/// through the mixer bank directly so a hit never goes silently missing.
pub(crate) fn queue_hit_via_pool(
    key: &str,
    gain: f32,
    fallback: Option<(Arc<rbaudio::Mixer>, Arc<rbaudio::Pcm>)>,
) -> bool {
    let Some(queue) = HIT_QUEUE.get() else {
        return false;
    };
    queue
        .try_send(HitPlayJob {
            key: key.to_owned(),
            gain,
            fallback,
        })
        .is_ok()
}
