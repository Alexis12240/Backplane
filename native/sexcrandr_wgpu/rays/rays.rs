//! What wgpu-core has for a graphics card's ray tracing cores and wgpu-native's C interface leaves out: one body of triangles that a shader
//! asks with `rayQuery`. Put into wgpu-native's sources by scripts/build-wgpu-rays.sh; declared in src/Rays.h.
use super::*;
use wgc::ray_tracing::{BlasBuildEntry, BlasGeometries, BlasTriangleGeometry, TlasInstance, TlasPackage};

pub struct BpRays {
    context: Arc<Context>,
    blas: id::BlasId,
    tlas: id::TlasId,
}

impl Drop for BpRays {
    fn drop(&mut self) {
        self.context.tlas_drop(self.tlas);
        self.context.blas_drop(self.blas);
    }
}

/// The limits a device needs for it: without them wgpu-core has them at zero.
pub(crate) fn limits(features: wgt::Features, limits: wgt::Limits) -> wgt::Limits {
    if features.contains(wgt::Features::EXPERIMENTAL_RAY_QUERY) {
        limits.using_minimum_supported_acceleration_structure_values()
    } else {
        limits
    }
}

/// `vertices` has 3 floats a corner (made with the usage bit 1 << 10, BLAS_INPUT): `solid` corners of triangles that stop every ray, then
/// `asked` corners of ones the shader is asked about. Neither is 0. Null, and why on stderr, when the card will not have it.
#[no_mangle]
pub unsafe extern "C" fn bpRaysCreate(
    device: native::WGPUDevice,
    vertices: native::WGPUBuffer,
    solid: u32,
    asked: u32,
) -> *mut BpRays {
    let device = device.as_ref().expect("invalid device");
    let buffer = vertices.as_ref().expect("invalid buffer").id;
    let context = &device.context;
    let size = |count, flags| wgt::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgt::VertexFormat::Float32x3,
        vertex_count: count,
        index_format: None,
        index_count: None,
        flags,
    };
    let sizes = [
        size(solid, wgt::AccelerationStructureGeometryFlags::OPAQUE),
        // One that tints a shadow must not do so twice.
        size(asked, wgt::AccelerationStructureGeometryFlags::NO_DUPLICATE_ANY_HIT_INVOCATION),
    ];
    let (blas, _, failed) = context.device_create_blas(
        device.id,
        &wgt::CreateBlasDescriptor {
            label: None,
            flags: wgt::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgt::AccelerationStructureUpdateMode::Build,
        },
        wgt::BlasGeometrySizeDescriptors::Triangles { descriptors: sizes.to_vec() },
        None,
    );
    if let Some(why) = failed {
        eprintln!("[rays] {why:?}");
        context.blas_drop(blas);
        return std::ptr::null_mut();
    }
    let (tlas, failed) = context.device_create_tlas(
        device.id,
        &wgt::CreateTlasDescriptor {
            label: None,
            max_instances: 1,
            flags: wgt::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgt::AccelerationStructureUpdateMode::Build,
        },
        None,
    );
    let rays = BpRays { context: context.clone(), blas, tlas };
    if let Some(why) = failed {
        eprintln!("[rays] {why:?}");
        return std::ptr::null_mut();
    }
    let (encoder, failed) =
        context.device_create_command_encoder(device.id, &wgt::CommandEncoderDescriptor { label: None }, None);
    if let Some(why) = failed {
        eprintln!("[rays] {why:?}");
        return std::ptr::null_mut();
    }
    let firsts = [0, solid];
    let geometries = sizes.iter().zip(firsts).map(|(size, first_vertex)| BlasTriangleGeometry {
        size,
        vertex_buffer: buffer,
        index_buffer: None,
        transform_buffer: None,
        first_vertex,
        vertex_stride: 12,
        first_index: None,
        transform_buffer_offset: None,
    });
    let still = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0f32];
    let built = context.command_encoder_build_acceleration_structures(
        encoder,
        std::iter::once(BlasBuildEntry { blas_id: blas, geometries: BlasGeometries::TriangleGeometries(Box::new(geometries)) }),
        std::iter::once(TlasPackage {
            tlas_id: tlas,
            instances: Box::new(std::iter::once(Some(TlasInstance { blas_id: blas, transform: &still, custom_data: 0, mask: 0xff }))),
            lowest_unmodified: 0,
        }),
    );
    if let Err(why) = built {
        eprintln!("[rays] {why:?}");
        context.command_encoder_drop(encoder);
        return std::ptr::null_mut();
    }
    let (commands, failed) = context.command_encoder_finish(encoder, &wgt::CommandBufferDescriptor { label: None }, None);
    if let Some((_, why)) = failed {
        eprintln!("[rays] {why:?}");
        return std::ptr::null_mut();
    }
    if let Err((_, why)) = context.queue_submit(device.queue.id, &[commands]) {
        eprintln!("[rays] {why:?}");
        return std::ptr::null_mut();
    }
    Box::into_raw(Box::new(rays))
}

#[no_mangle]
pub unsafe extern "C" fn bpRaysRelease(rays: *mut BpRays) {
    if !rays.is_null() {
        drop(Box::from_raw(rays));
    }
}

/// wgpuDeviceCreateBindGroupLayout with one more entry, for a compute shader's `acceleration_structure`.
#[no_mangle]
pub unsafe extern "C" fn bpRaysBindGroupLayout(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUBindGroupLayoutDescriptor>,
    binding: u32,
) -> native::WGPUBindGroupLayout {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");
    let mut entries = make_slice(descriptor.entries, descriptor.entryCount)
        .iter()
        .map(|entry| conv::map_bind_group_layout_entry(entry, None))
        .collect::<Vec<_>>();
    entries.push(wgt::BindGroupLayoutEntry {
        binding,
        visibility: wgt::ShaderStages::COMPUTE,
        ty: wgt::BindingType::AccelerationStructure { vertex_return: false },
        count: None,
    });
    let desc = wgc::binding_model::BindGroupLayoutDescriptor {
        label: string_view_into_label(descriptor.label),
        entries: Cow::Borrowed(&entries),
    };
    let (id, failed) = device.context.device_create_bind_group_layout(device.id, &desc, None);
    if let Some(cause) = failed {
        handle_error(&device.error_sink, cause, desc.label, "bpRaysBindGroupLayout");
    }
    Arc::into_raw(Arc::new(WGPUBindGroupLayoutImpl { context: device.context.clone(), id }))
}

/// wgpuDeviceCreateBindGroup with `rays` as one more entry.
#[no_mangle]
pub unsafe extern "C" fn bpRaysBindGroup(
    device: native::WGPUDevice,
    descriptor: Option<&native::WGPUBindGroupDescriptor>,
    binding: u32,
    rays: *const BpRays,
) -> native::WGPUBindGroup {
    let device = device.as_ref().expect("invalid device");
    let descriptor = descriptor.expect("invalid descriptor");
    let mut entries = make_slice(descriptor.entries, descriptor.entryCount)
        .iter()
        .map(|entry| conv::map_bind_group_entry(entry, None))
        .collect::<Vec<_>>();
    entries.push(wgc::binding_model::BindGroupEntry {
        binding,
        resource: wgc::binding_model::BindingResource::AccelerationStructure(rays.as_ref().expect("invalid rays").tlas),
    });
    let desc = wgc::binding_model::BindGroupDescriptor {
        label: string_view_into_label(descriptor.label),
        layout: descriptor.layout.as_ref().expect("invalid bind group layout").id,
        entries: Cow::Borrowed(&entries),
    };
    let (id, failed) = device.context.device_create_bind_group(device.id, &desc, None);
    if let Some(cause) = failed {
        handle_error(&device.error_sink, cause, desc.label, "bpRaysBindGroup");
    }
    Arc::into_raw(Arc::new(WGPUBindGroupImpl { context: device.context.clone(), id }))
}

/// A buffer of the card's own memory that another library on the same card can have too, as `bpSharedCreate` gives it.
#[cfg(any(windows, target_os = "linux"))]
mod shared {
    use super::*;
    use ash::vk;

    #[cfg(windows)]
    const KIND: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
    #[cfg(not(windows))]
    const KIND: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

    unsafe fn make(
        device: &hal::vulkan::Device,
        size: u64,
        card: *mut u8,
    ) -> Result<(hal::vulkan::Buffer, isize), String> {
        let raw = device.raw_device();
        let instance = device.shared_instance().raw_instance();
        let said = |what: &str, why: vk::Result| format!("{what}: {why}");
        #[cfg(windows)]
        let needed = ash::khr::external_memory_win32::NAME;
        #[cfg(not(windows))]
        let needed = ash::khr::external_memory_fd::NAME;
        if !device.enabled_device_extensions().contains(&needed) {
            return Err("the driver does not share memory".into());
        }
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        instance.get_physical_device_properties2(device.raw_physical_device(), &mut all);
        std::ptr::copy_nonoverlapping(id.device_uuid.as_ptr(), card, 16);

        let mut outside = vk::ExternalMemoryBufferCreateInfo::default().handle_types(KIND);
        let usage = vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST;
        let info = vk::BufferCreateInfo::default().size(size).usage(usage).push_next(&mut outside);
        let buffer = raw.create_buffer(&info, None).map_err(|e| said("buffer", e))?;
        let wants = raw.get_buffer_memory_requirements(buffer);
        let kinds = instance.get_physical_device_memory_properties(device.raw_physical_device());
        let kind = (0..kinds.memory_type_count).find(|&i| {
            wants.memory_type_bits & (1 << i) != 0
                && kinds.memory_types[i as usize].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        });
        let Some(kind) = kind else {
            raw.destroy_buffer(buffer, None);
            return Err("no memory of the card's own".into());
        };
        let mut given = vk::ExportMemoryAllocateInfo::default().handle_types(KIND);
        let info = vk::MemoryAllocateInfo::default().allocation_size(wants.size).memory_type_index(kind).push_next(&mut given);
        let memory = match raw.allocate_memory(&info, None) {
            Ok(memory) => memory,
            Err(e) => {
                raw.destroy_buffer(buffer, None);
                return Err(said("memory", e));
            }
        };
        #[cfg(windows)]
        let handle = ash::khr::external_memory_win32::Device::new(instance, raw)
            .get_memory_win32_handle(&vk::MemoryGetWin32HandleInfoKHR::default().memory(memory).handle_type(KIND))
            .map(|h| h as isize);
        #[cfg(not(windows))]
        let handle = ash::khr::external_memory_fd::Device::new(instance, raw)
            .get_memory_fd(&vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(KIND))
            .map(|h| h as isize);
        match raw.bind_buffer_memory(buffer, memory, 0).and(handle) {
            Ok(handle) => Ok((hal::vulkan::Buffer::from_raw_managed(buffer, memory, 0, size), handle)),
            Err(e) => {
                raw.destroy_buffer(buffer, None);
                raw.free_memory(memory, None);
                Err(said("handle", e))
            }
        }
    }

    pub(super) unsafe fn create(device: native::WGPUDevice, size: u64, handle: *mut isize, card: *mut u8) -> native::WGPUBuffer {
        let device = device.as_ref().expect("invalid device");
        let context = &device.context;
        let made = match context.device_as_hal::<hal::vulkan::Api>(device.id) {
            Some(raw) => make(&raw, size, card),
            None => Err("not through Vulkan".into()),
        };
        let (buffer, out) = match made {
            Ok(made) => made,
            Err(why) => {
                eprintln!("[shared] {why}");
                return std::ptr::null();
            }
        };
        let desc = wgt::BufferDescriptor {
            label: None,
            size,
            usage: wgt::BufferUsages::COPY_SRC | wgt::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        };
        let (id, failed) = context.create_buffer_from_hal::<hal::vulkan::Api>(buffer, device.id, &desc, None);
        if let Some(why) = failed {
            eprintln!("[shared] {why:?}");
            context.buffer_drop(id);
            #[cfg(windows)]
            drop(<std::os::windows::io::OwnedHandle as std::os::windows::io::FromRawHandle>::from_raw_handle(out as _));
            #[cfg(not(windows))]
            drop(<std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(out as i32));
            return std::ptr::null();
        }
        *handle = out;
        Arc::into_raw(Arc::new(WGPUBufferImpl {
            context: context.clone(),
            id,
            error_sink: device.error_sink.clone(),
            data: BufferData { usage: native::WGPUBufferUsage_CopySrc | native::WGPUBufferUsage_CopyDst, size },
        }))
    }
}

/// `size` bytes for copies, with a handle to them for another library (an NT handle, which stays the caller's to close, or a file descriptor)
/// and the card's 16 byte UUID. Null, and why on stderr, where there is no such thing.
#[no_mangle]
pub unsafe extern "C" fn bpSharedCreate(device: native::WGPUDevice, size: u64, handle: *mut isize, card: *mut u8) -> native::WGPUBuffer {
    #[cfg(any(windows, target_os = "linux"))]
    return shared::create(device, size, handle, card);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (device, size, handle, card);
        std::ptr::null()
    }
}
