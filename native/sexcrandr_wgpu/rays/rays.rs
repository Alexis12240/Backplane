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
