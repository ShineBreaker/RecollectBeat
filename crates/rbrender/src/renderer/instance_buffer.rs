//! CPU staging data and GPU storage for one frame's instanced quads.

use std::mem::{align_of, size_of};
use std::ptr::NonNull;

use bytemuck::{Pod, Zeroable};
use half::f16;
use wgpu::util::StagingBelt;
use wgpu::WriteOnly;

use super::Instance;

/// Rotating upload targets hide the previous frame's GPU reads from this frame's
/// `bufferSubData`. Reusing one buffer made WebGL wait for the prior draw before
/// every dynamic instance upload. 64 slots cover roughly 33 ms at the 1920 Hz
/// stress target, so a busy compositor queue does not immediately wrap back to a
/// buffer that the GPU is still reading.
pub(super) const BUFFER_SLOTS: usize = 64;

/// Compact GPU-side view of an [`Instance`].
///
/// Animation ids and ticks stay CPU-only, the corner radius, rotation and perspective use half
/// floats, and flags share their word with the radius. Colours and UVs use normalized 16-bit
/// pairs, which are both faster and more precise than half floats for 0..1 values. Projection
/// mode and horizon-fade flags occupy a fourth radius_transform word, for 48 bytes per instance.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(super) struct GpuInstance {
    pub(super) placement: [f32; 4],
    pub(super) color_bounds: [u32; 4],
    pub(super) radius_transform: [u32; 4],
}

impl GpuInstance {
    pub(super) const IDENTITY: Self = Self {
        placement: [0.0, 0.0, 1.0, 1.0],
        color_bounds: [u32::MAX, u32::MAX, 0, u32::MAX],
        radius_transform: [0, 0x3c00_0000, 0, 0],
    };
}

/// Bit-exact `half::f16::from_f32` for the normal finite range used by instance fields.
///
/// wasm32 has no float16 hardware conversion and the crate fallback costs several
/// nanoseconds per call. Colours, rotations and radii are finite and nearly always
/// normal half values, so take an integer-only round-to-nearest-even path and keep
/// the crate for zero, subnormals, overflow and NaN.
#[cfg(any(target_arch = "wasm32", test))]
#[inline(always)]
fn f16_bits_fast(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16) & 0x8000;
    let abs = bits & 0x7fff_ffff;
    if abs == 0 {
        return sign as u16;
    }
    let exp = abs >> 23;
    if exp.wrapping_sub(113) <= 29 {
        let rem = abs & 0x1fff;
        let lsb = (abs >> 13) & 1;
        let round = u32::from(rem > 0x1000 || (rem == 0x1000 && lsb == 1));
        let half = ((abs - (112 << 23)) >> 13) + round;
        return (sign | half) as u16;
    }
    f16::from_f32(value).to_bits()
}

#[cfg(target_arch = "wasm32")]
#[inline(always)]
fn f16_bits(value: f32) -> u16 {
    f16_bits_fast(value)
}

#[cfg(not(target_arch = "wasm32"))]
#[inline(always)]
fn f16_bits(value: f32) -> u16 {
    f16::from_f32(value).to_bits()
}

impl From<&Instance> for GpuInstance {
    #[inline(always)]
    fn from(instance: &Instance) -> Self {
        debug_assert_eq!(instance.flags & !0xffff, 0);
        #[inline(always)]
        fn unorm(value: f32) -> u32 {
            if value == 0.0 {
                0
            } else if value == 1.0 {
                65535
            } else if value > 0.0 && value < 1.0 {
                (value * 65535.0 + 0.5) as u32
            } else {
                (value.clamp(0.0, 1.0) * 65535.0 + 0.5) as u32
            }
        }
        let pair = |a: f32, b: f32| u32::from(f16_bits(a)) | (u32::from(f16_bits(b)) << 16);
        let unorm_pair = |a: f32, b: f32| unorm(a) | (unorm(b) << 16);
        let radius = if instance.radius == 0.0 {
            0
        } else {
            u32::from(f16_bits(instance.radius))
        };
        let rotation = if instance.rotation_sin == 0.0 {
            if instance.rotation_cos == 1.0 {
                0x3c00_0000
            } else if instance.rotation_cos == -1.0 {
                0xbc00_0000
            } else {
                pair(instance.rotation_sin, instance.rotation_cos)
            }
        } else {
            pair(instance.rotation_sin, instance.rotation_cos)
        };
        let perspective = if instance.perspective == [0.0, 0.0] {
            0
        } else {
            pair(instance.perspective[0], instance.perspective[1])
        };
        Self {
            placement: [
                instance.center[0],
                instance.center[1],
                instance.half[0],
                instance.half[1],
            ],
            color_bounds: [
                unorm_pair(instance.color[0], instance.color[1]),
                unorm_pair(instance.color[2], instance.color[3]),
                unorm_pair(instance.uv_min[0], instance.uv_min[1]),
                unorm_pair(instance.uv_max[0], instance.uv_max[1]),
            ],
            radius_transform: [
                (radius << 16) | instance.flags,
                rotation,
                perspective,
                instance.proj_mode,
            ],
        }
    }
}

pub(super) fn pack_instances(instances: &[Instance], out: &mut Vec<GpuInstance>) {
    out.clear();
    out.extend(instances.iter().map(GpuInstance::from));
}

fn write_gpu_instances(instances: &[Instance], mut dst: WriteOnly<'_, [u8]>) {
    let expected_len = instances.len() * size_of::<GpuInstance>();
    assert_eq!(dst.len(), expected_len);
    if instances.is_empty() {
        return;
    }
    let gpu_ptr = dst.as_raw_element_ptr().cast::<GpuInstance>();
    assert_eq!(
        (gpu_ptr.as_ptr() as usize) % align_of::<GpuInstance>(),
        0,
        "staging mapping is not aligned for GpuInstance"
    );
    let gpu_slice = NonNull::slice_from_raw_parts(gpu_ptr, instances.len());
    // SAFETY: 已核对映射区的字节长度和对齐，独占映射在写入结束前有效，WriteOnly 只写不读。
    let gpu_dst = unsafe { WriteOnly::new(gpu_slice) };
    gpu_dst.write_iter(instances.iter().map(GpuInstance::from));
}

pub(super) struct InstanceBuffer {
    buffers: [wgpu::Buffer; BUFFER_SLOTS],
    slot: usize,
    capacity: usize,
    data: Vec<Instance>,
}

impl InstanceBuffer {
    pub(super) fn new(device: &wgpu::Device, capacity: usize) -> Self {
        Self {
            buffers: std::array::from_fn(|_| create_buffer(device, capacity)),
            slot: 0,
            capacity,
            data: Vec::with_capacity(capacity),
        }
    }

    pub(super) fn clear(&mut self) {
        self.data.clear();
    }

    pub(super) fn data_mut(&mut self) -> &mut Vec<Instance> {
        &mut self.data
    }

    pub(super) fn instances(&self) -> &[Instance] {
        &self.data
    }

    pub(super) fn len(&self) -> usize {
        self.data.len()
    }

    pub(super) fn capacity(&self) -> usize {
        self.capacity
    }

    pub(super) fn slot(&self) -> usize {
        self.slot
    }

    pub(super) fn advance_slot(&mut self) {
        self.slot = (self.slot + 1) % BUFFER_SLOTS;
    }

    /// Grow the storage buffer when a frame contains more instances than the current capacity.
    /// Returns whether a new GPU buffer was created, so caches that upload into its prefix can
    /// invalidate their upload state.
    pub(super) fn ensure_capacity(&mut self, device: &wgpu::Device) -> bool {
        if self.data.len() <= self.capacity {
            return false;
        }
        self.capacity = self.data.len().next_power_of_two();
        self.buffers = std::array::from_fn(|_| create_buffer(device, self.capacity));
        self.slot = 0;
        if self.data.capacity() < self.capacity {
            self.data.reserve(self.capacity - self.data.capacity());
        }
        true
    }

    pub(super) fn upload_dynamic(
        &mut self,
        staging: &mut StagingBelt,
        encoder: &mut wgpu::CommandEncoder,
        background_len: usize,
    ) {
        if self.data.len() <= background_len {
            return;
        }
        let offset = (background_len * size_of::<GpuInstance>()) as u64;
        let count = self.data.len() - background_len;
        let byte_len = count * size_of::<GpuInstance>();
        let Some(size) = wgpu::BufferSize::new(byte_len as u64) else {
            return;
        };
        let mut view = staging.write_buffer(encoder, &self.buffers[self.slot], offset, size);
        write_gpu_instances(&self.data[background_len..], view.slice(..));
    }

    pub(super) fn buffer(&self) -> &wgpu::Buffer {
        &self.buffers[self.slot]
    }
}

fn create_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("rbviewer instances"),
        size: (capacity * size_of::<GpuInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_f16_matches_the_crate_bit_for_bit() {
        let mantissas = [
            0, 1, 0x0fff, 0x1000, 0x1001, 0x1fff, 0x2000, 0x2a5a5a, 0x400000, 0x7fe000, 0x7fffff,
        ];
        for exponent in 0u32..=255 {
            for mantissa in mantissas {
                for sign in [0u32, 0x8000_0000] {
                    let bits = sign | (exponent << 23) | mantissa;
                    let value = f32::from_bits(bits);
                    assert_eq!(
                        f16_bits_fast(value),
                        f16::from_f32(value).to_bits(),
                        "bits {bits:#010x}"
                    );
                }
            }
        }
        let mut state = 0x1234_5678u32;
        for _ in 0..10_000 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let value = f32::from_bits(state);
            assert_eq!(f16_bits_fast(value), f16::from_f32(value).to_bits());
        }
    }

    #[test]
    fn gpu_instance_is_compact_and_preserves_hot_fields() {
        assert_eq!(size_of::<GpuInstance>(), 48);
        let instance = Instance {
            center: [12.0, -4.0],
            half: [8.0, 6.0],
            color: [1.0, 0.5, 0.25, 0.75],
            radius: 3.5,
            uv_min: [0.125, 0.25],
            uv_max: [0.5, 0.75],
            flags: 0x1234,
            rotation_sin: 0.6,
            rotation_cos: 0.8,
            perspective: [-0.2, 0.1],
            animation_id: 7,
            animation_tick: 9,
            proj_mode: crate::renderer::PROJ_UPRIGHT | crate::renderer::PROJ_NO_HORIZON_FADE,
        };
        let packed = GpuInstance::from(&instance);
        assert_eq!(packed.placement, [12.0, -4.0, 8.0, 6.0]);
        let unpack_unorm = |word: u32| {
            [
                f32::from(word as u16) / 65535.0,
                f32::from((word >> 16) as u16) / 65535.0,
            ]
        };
        let close = |actual: [f32; 2], expected: [f32; 2]| {
            actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() <= 1.0 / 65535.0)
        };
        assert!(close(unpack_unorm(packed.color_bounds[2]), [0.125, 0.25]));
        assert!(close(unpack_unorm(packed.color_bounds[3]), [0.5, 0.75]));
        assert!(close(unpack_unorm(packed.color_bounds[0]), [1.0, 0.5]));
        assert!(close(unpack_unorm(packed.color_bounds[1]), [0.25, 0.75]));
        assert_eq!(packed.radius_transform[0] & 0xffff, instance.flags);
        assert_eq!(
            f16::from_bits((packed.radius_transform[0] >> 16) as u16),
            f16::from_f32(instance.radius)
        );
        assert_eq!(
            packed.radius_transform[1..3]
                .iter()
                .map(|word| {
                    [
                        f16::from_bits(*word as u16),
                        f16::from_bits((*word >> 16) as u16),
                    ]
                })
                .collect::<Vec<_>>(),
            [
                [f16::from_f32(0.6), f16::from_f32(0.8)],
                [f16::from_f32(-0.2), f16::from_f32(0.1)],
            ]
        );
        assert_eq!(packed.radius_transform[3], instance.proj_mode);
    }

    #[test]
    fn gpu_instance_fast_paths_keep_exact_endpoints_and_identity() {
        let instance = Instance {
            center: [1.0, 2.0],
            half: [3.0, 4.0],
            color: [1.0, 1.0, 1.0, 0.5],
            radius: 0.0,
            uv_min: [0.0, 0.0],
            uv_max: [1.0, 1.0],
            flags: 7,
            rotation_sin: 0.0,
            rotation_cos: 1.0,
            perspective: [0.0, 0.0],
            animation_id: 0,
            animation_tick: 0,
            proj_mode: crate::renderer::PROJ_UPRIGHT_TEXT,
        };
        let packed = GpuInstance::from(&instance);
        assert_eq!(packed.color_bounds[0], u32::MAX);
        assert_eq!(
            packed.color_bounds[1],
            65535 | (((0.5f32 * 65535.0 + 0.5) as u32) << 16)
        );
        assert_eq!(packed.color_bounds[2], 0);
        assert_eq!(packed.color_bounds[3], u32::MAX);
        assert_eq!(
            packed.radius_transform,
            [7, 0x3c00_0000, 0, crate::renderer::PROJ_UPRIGHT_TEXT]
        );
    }

    #[test]
    fn direct_staging_write_matches_packed_instances() {
        let instances = [
            Instance {
                center: [12.0, -4.0],
                half: [8.0, 6.0],
                color: [1.0, 0.5, 0.25, 0.75],
                radius: 3.5,
                uv_min: [0.125, 0.25],
                uv_max: [0.5, 0.75],
                flags: 0x1234,
                rotation_sin: 0.6,
                rotation_cos: 0.8,
                perspective: [-0.2, 0.1],
                animation_id: 7,
                animation_tick: 9,
                proj_mode: crate::renderer::PROJ_UPRIGHT | crate::renderer::PROJ_NO_HORIZON_FADE,
            },
            Instance {
                center: [-1.0, 2.0],
                half: [3.0, 4.0],
                color: [0.0, 1.0, 0.5, 1.0],
                radius: 0.0,
                uv_min: [0.0, 0.0],
                uv_max: [1.0, 1.0],
                flags: 7,
                rotation_sin: 0.0,
                rotation_cos: 1.0,
                perspective: [0.0, 0.0],
                animation_id: 0,
                animation_tick: 0,
                proj_mode: crate::renderer::PROJ_UPRIGHT_TEXT,
            },
        ];
        let mut expected = Vec::new();
        pack_instances(&instances, &mut expected);
        let mut actual = vec![GpuInstance::IDENTITY; instances.len()];
        let bytes = bytemuck::cast_slice_mut::<_, u8>(&mut actual);
        write_gpu_instances(&instances, WriteOnly::from_mut(bytes));
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&actual),
            bytemuck::cast_slice::<_, u8>(&expected)
        );
    }

    #[test]
    fn proj_mode_packs_and_unpacks_without_losing_mode_or_flags() {
        for bits in [
            crate::renderer::PROJ_PLANAR,
            crate::renderer::PROJ_UPRIGHT,
            crate::renderer::PROJ_SCREEN_ORTHO,
            crate::renderer::PROJ_UPRIGHT_TEXT,
            crate::renderer::PROJ_UPRIGHT | crate::renderer::PROJ_NO_HORIZON_FADE,
            crate::renderer::PROJ_UPRIGHT_TEXT | crate::renderer::PROJ_NO_HORIZON_FADE,
            crate::renderer::PROJ_PLANAR | crate::renderer::PROJ_LANE_COVER_CLIP,
            crate::renderer::PROJ_UPRIGHT
                | crate::renderer::PROJ_NO_HORIZON_FADE
                | crate::renderer::PROJ_LANE_COVER_CLIP,
            crate::renderer::PROJ_PLANAR | crate::renderer::PROJ_RUNWAY_FADE,
        ] {
            let instance = Instance {
                proj_mode: bits,
                ..Instance::zeroed()
            };
            let packed = GpuInstance::from(&instance);
            assert_eq!(
                packed.radius_transform[3] & crate::renderer::PROJ_MODE_MASK,
                bits & crate::renderer::PROJ_MODE_MASK
            );
            assert_eq!(packed.radius_transform[3], bits);
            assert_eq!(packed.radius_transform[0], 0);
        }
        assert_eq!(GpuInstance::IDENTITY.radius_transform[3], 0);
    }
}
