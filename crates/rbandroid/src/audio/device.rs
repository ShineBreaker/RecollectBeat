//! 查询 Android `AudioManager` 的真实输出参数：原生采样率、硬件帧缓冲与可用输出设备。
//!
//! 这里只返回系统实际报告的值：查询失败或属性缺失就是 `None`（由调用方选择缺省值），
//! 不依据机型或经验填任何数字。可用输出设备列表也不等于本应用流的实时路由——流的真实
//! 路由（性能模式/共享模式/设备 id/burst）由 AAudio 流自身的 getter 报告。

use jni::objects::{JObject, JObjectArray, JString, JValue};
use jni::{jni_sig, jni_str, Env, JavaVM};

/// 属性缺失时的缺省原生采样率：48 kHz。
pub const DEFAULT_NATIVE_RATE: u32 = 48_000;

/// `AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE`（公共常量）。
const PROPERTY_OUTPUT_SAMPLE_RATE: &str = "android.media.property.OUTPUT_SAMPLE_RATE";
/// `AudioManager.PROPERTY_OUTPUT_FRAMES_PER_BUFFER`（公共常量）。
const PROPERTY_OUTPUT_FRAMES_PER_BUFFER: &str = "android.media.property.OUTPUT_FRAMES_PER_BUFFER";
/// `AudioManager.GET_DEVICES_OUTPUTS`（公共常量）。
const GET_DEVICES_OUTPUTS: i32 = 2;

/// 一次系统音频参数查询的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AndroidAudioInfo {
    /// `PROPERTY_OUTPUT_SAMPLE_RATE` 的真实值；系统未报告时为 `None`。
    pub native_rate: Option<u32>,
    /// `PROPERTY_OUTPUT_FRAMES_PER_BUFFER` 的真实值；系统未报告时为 `None`。
    pub frames_per_buffer: Option<u32>,
    /// 系统当前列出的输出设备类型编号（`AudioDeviceInfo.getType()` 原值，不做推测映射）。
    pub output_devices: Vec<u32>,
}

impl AndroidAudioInfo {
    /// 混音输出首选的采样率：系统真实值优先，缺省 48 kHz。
    pub fn preferred_rate(&self) -> u32 {
        self.native_rate
            .filter(|rate| *rate > 0)
            .unwrap_or(DEFAULT_NATIVE_RATE)
    }
}

/// 查询系统音频参数；任何失败（含 ndk-context 尚未初始化）都退化成空信息。
pub fn query() -> AndroidAudioInfo {
    std::panic::catch_unwind(query_inner).unwrap_or_default()
}

fn query_inner() -> AndroidAudioInfo {
    let context = ndk_context::android_context();
    // SAFETY: nativeInit 把 JVM 指针写入 ndk-context 并让 JVM 存活到进程结束。
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) };
    let raw_context = context.context() as jni::sys::jobject;
    match vm.attach_current_thread(|env| -> jni::errors::Result<AndroidAudioInfo> {
        // SAFETY: raw_context 是 nativeInit 保存的全局 Context 引用，调用期间保持有效。
        let context = unsafe { JObject::from_raw(env, raw_context) };
        let service = env.new_string("audio")?;
        let manager = env
            .call_method(
                &context,
                jni_str!("getSystemService"),
                jni_sig!("(Ljava/lang/String;)Ljava/lang/Object;"),
                &[(&service).into()],
            )?
            .l()?;
        if manager.is_null() {
            return Ok(AndroidAudioInfo::default());
        }
        let native_rate = query_property(env, &manager, PROPERTY_OUTPUT_SAMPLE_RATE)?;
        let frames_per_buffer = query_property(env, &manager, PROPERTY_OUTPUT_FRAMES_PER_BUFFER)?;
        let output_devices = query_output_devices(env, &manager).unwrap_or_default();
        Ok(AndroidAudioInfo {
            native_rate,
            frames_per_buffer,
            output_devices,
        })
    }) {
        Ok(info) => info,
        Err(error) => {
            log::debug!("audio device query failed: {error}");
            AndroidAudioInfo::default()
        }
    }
}

/// 读取一个 `AudioManager.getProperty` 字符串属性并解析为 `u32`。
fn query_property(
    env: &mut Env<'_>,
    manager: &JObject<'_>,
    name: &str,
) -> jni::errors::Result<Option<u32>> {
    let key = env.new_string(name)?;
    let value = env
        .call_method(
            manager,
            jni_str!("getProperty"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
            &[(&key).into()],
        )?
        .l()?;
    if value.is_null() {
        return Ok(None);
    }
    // SAFETY: getProperty 的签名声明返回 java.lang.String（或 null，上面已排除）。
    let text = unsafe { JString::from_raw(env, value.into_raw()) };
    let text = text.try_to_string(env)?;
    Ok(text.trim().parse::<u32>().ok().filter(|value| *value > 0))
}

/// 列出当前系统的输出设备类型编号（`GET_DEVICES_OUTPUTS`）。
fn query_output_devices<'local>(
    env: &mut Env<'local>,
    manager: &JObject<'local>,
) -> jni::errors::Result<Vec<u32>> {
    let array = env
        .call_method(
            manager,
            jni_str!("getDevices"),
            jni_sig!("(I)[Landroid/media/AudioDeviceInfo;"),
            &[JValue::Int(GET_DEVICES_OUTPUTS)],
        )?
        .l()?;
    if array.is_null() {
        return Ok(Vec::new());
    }
    // SAFETY: getDevices 的签名声明返回 AudioDeviceInfo 数组（或 null，上面已排除）。
    let array = unsafe { JObjectArray::<JObject<'local>>::from_raw(env, array.into_raw()) };
    let length = array.len(env)?;
    let mut devices = Vec::with_capacity(length);
    for index in 0..length {
        let device = array.get_element(env, index)?;
        if device.is_null() {
            continue;
        }
        let kind = env
            .call_method(&device, jni_str!("getType"), jni_sig!("()I"), &[])?
            .i()?;
        devices.push(u32::try_from(kind).unwrap_or(0));
    }
    Ok(devices)
}
